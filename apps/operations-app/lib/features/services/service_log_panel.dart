import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart' show SelectableText;
import 'package:operations_protocol/operations_protocol.dart';

import '../../notifications/app_notifications.dart';
import '../../theme/app_theme.dart';

typedef ServiceLogsLoader = Future<LogPage> Function({
  required ServiceId serviceId,
  required int after,
  required int limit,
  required int maxBytes,
});

typedef LogExporter = Future<void> Function(
  ServiceId serviceId,
  List<LogExcerpt> excerpts,
);

final class ServiceLogPanel extends StatefulWidget {
  const ServiceLogPanel({
    super.key,
    required this.serviceId,
    required this.loadLogs,
    required this.events,
    this.exportLogs,
    this.initiallyExpanded = false,
    this.embedded = false,
  });

  final ServiceId serviceId;
  final ServiceLogsLoader loadLogs;
  final Stream<LogExcerpt> events;
  final LogExporter? exportLogs;
  final bool initiallyExpanded;
  final bool embedded;

  @override
  State<ServiceLogPanel> createState() => _ServiceLogPanelState();
}

final class _ServiceLogPanelState extends State<ServiceLogPanel> {
  static const int _pageSize = 200;
  static const int _maxBytes = 65536;
  static const int _maxRows = 2000;
  static const int _maxMemoryBytes = 512 * 1024;

  final List<LogExcerpt> _items = <LogExcerpt>[];
  StreamSubscription<LogExcerpt>? _subscription;
  bool _loading = false;
  bool _loaded = false;
  bool _gap = false;
  bool _expanded = false;
  int _request = 0;
  int _retentionDays = 7;
  int _retentionBytes = 2 * 1024 * 1024;
  int? _nextCursor;

  @override
  void initState() {
    super.initState();
    _expanded = widget.initiallyExpanded;
    if (widget.embedded || _expanded) {
      _subscription = widget.events.listen(_onStreamEvent);
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && !_loaded && !_loading) unawaited(_reload());
      });
    }
  }

  @override
  void dispose() {
    unawaited(_subscription?.cancel());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final statusColors = theme.statusColors;
    final children = <Widget>[
      if (_gap)
        const _LogNotice(
          key: Key('service-log-gap'),
          message: '日志回放存在缺口；较早内容已按保留策略或容量上限清理。',
        ),
      if (_items.any((item) => item.truncated || item.hadInvalidUtf8))
        const _LogNotice(
          key: Key('service-log-truncated'),
          message: '部分日志行发生截断或包含无效 UTF-8，已使用有损替换文本。',
        ),

      if (_loading && !_loaded)
        const Padding(
          padding: EdgeInsets.all(20),
          child: Center(child: FCircularProgress()),
        )
      else if (_loaded && _items.isEmpty)
        Padding(
          padding: const EdgeInsets.all(16),
          child: Text(
            '还没有保留的日志摘录。',
            style: theme.typography.body.sm.copyWith(
              color: colors.mutedForeground,
            ),
          ),
        )
      else if (_items.isNotEmpty)
        FItemGroup(
          divider: FItemDivider.full,
          children: _items
              .map(
                (item) => FItem(
                  key: Key('log-excerpt-${item.sequence}'),
                  prefix: Icon(
                    item.stream == LogStream.stderr
                        ? FLucideIcons.circleAlert
                        : FLucideIcons.terminal,
                    size: 16,
                    color: item.gap
                        ? statusColors.stopped
                        : colors.mutedForeground,
                  ),
                  title: SelectableText(
                    item.text,
                    style: theme.typography.body.sm.copyWith(
                      fontFamily: 'monospace',
                    ),
                  ),
                  subtitle: Text(
                    '${item.occurredAt} · ${item.stream.wireValue} · '
                    'seq ${item.sequence} · ${item.sourceGeneration}'
                    '${item.gap ? ' · GAP ${item.gapReason?.wireValue ?? ''}' : ''}'
                    '${item.truncated ? ' · truncated' : ''}',
                  ),
                ),
              )
              .toList(growable: false),
        ),
      if (_loaded)
        Padding(
          padding: const EdgeInsets.only(top: 10),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            children: <Widget>[
              FButton(
                key: const Key('logs-copy'),
                variant: FButtonVariant.outline,
                size: FButtonSizeVariant.sm,
                mainAxisSize: MainAxisSize.min,
                onPress: _items.isEmpty ? null : _copy,
                prefix: const Icon(FLucideIcons.copy, size: 15),
                child: const Text('复制可见日志'),
              ),
              FButton(
                key: const Key('logs-export'),
                variant: FButtonVariant.outline,
                size: FButtonSizeVariant.sm,
                mainAxisSize: MainAxisSize.min,
                onPress: _items.isEmpty ? null : _export,
                prefix: const Icon(FLucideIcons.download, size: 15),
                child: const Text('导出脱敏日志'),
              ),
              if (_nextCursor != null)
                FButton(
                  key: const Key('logs-load-more'),
                  variant: FButtonVariant.secondary,
                  size: FButtonSizeVariant.sm,
                  mainAxisSize: MainAxisSize.min,
                  onPress: _loading ? null : () => unawaited(_loadMore()),
                  prefix: _loading
                      ? const FCircularProgress(
                          size: FCircularProgressSizeVariant.xs,
                        )
                      : const Icon(FLucideIcons.chevronDown, size: 15),
                  child: const Text('加载更多'),
                ),
            ],
          ),
        ),
    ];
    final content = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    );
    if (widget.embedded) {
      return Padding(
        key: Key('service-logs-${widget.serviceId.wireValue}'),
        padding: const EdgeInsets.only(top: 4),
        child: content,
      );
    }
    return FCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          FItem(
            key: Key('service-logs-${widget.serviceId.wireValue}'),
            semanticsExpanded: _expanded,
            prefix: Icon(
              FLucideIcons.scrollText,
              size: 18,
              color: colors.primary,
            ),
            title: const Text('日志摘录'),
            subtitle: Text(
              '实时脱敏输出 · ${_formatRetention(_retentionBytes)} / '
              '$_retentionDays 天保留上限',
            ),
            suffix: Icon(
              _expanded ? FLucideIcons.chevronUp : FLucideIcons.chevronDown,
              size: 16,
              color: colors.mutedForeground,
            ),
            onPress: () {
              final nextExpanded = !_expanded;
              setState(() => _expanded = nextExpanded);
              if (nextExpanded) {
                unawaited(_subscription?.cancel());
                _subscription = widget.events.listen(_onStreamEvent);
                if (!_loaded && !_loading) unawaited(_reload());
              } else {
                unawaited(_subscription?.cancel());
                _subscription = null;
              }
            },
          ),
          if (_expanded) ...<Widget>[
            const FDivider(),
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 12, 16, 16),
              child: content,
            ),
          ],
        ],
      ),
    );
  }

  void _onStreamEvent(LogExcerpt excerpt) {
    if (!mounted || excerpt.serviceId != widget.serviceId) return;
    setState(() {
      _merge(<LogExcerpt>[excerpt]);
      if (excerpt.gap) _gap = true;
    });
  }

  Future<void> _reload() async {
    final request = ++_request;
    setState(() => _loading = true);
    try {
      final page = await widget.loadLogs(
        serviceId: widget.serviceId,
        after: 0,
        limit: _pageSize,
        maxBytes: _maxBytes,
      );
      if (!mounted || request != _request) return;
      setState(() {
        _merge(page.items);
        _gap = _gap || page.gap;
        _retentionDays = page.retentionDays;
        _retentionBytes = page.retentionBytes;
        _nextCursor = page.hasMore && page.items.isNotEmpty
            ? page.items.last.sequence
            : null;
        _loaded = true;
      });
    } on Object catch (error) {
      if (!mounted || request != _request) return;
      AppNotificationScope.maybeOf(context)?.show(
        message: '日志加载失败 · $error',
        tone: AppNotificationTone.error,
        action: AppNotificationAction(
          label: '重试',
          onPressed: () => unawaited(_reload()),
        ),
      );
    } finally {
      if (mounted && request == _request) {
        setState(() => _loading = false);
      }
    }
  }

  Future<void> _loadMore() async {
    final cursor = _nextCursor;
    if (cursor == null) return;
    final request = ++_request;
    setState(() => _loading = true);
    try {
      final page = await widget.loadLogs(
        serviceId: widget.serviceId,
        after: cursor,
        limit: _pageSize,
        maxBytes: _maxBytes,
      );
      if (!mounted || request != _request) return;
      setState(() {
        _merge(page.items);
        _gap = _gap || page.gap;
        _retentionDays = page.retentionDays;
        _retentionBytes = page.retentionBytes;
        _nextCursor = page.hasMore && page.items.isNotEmpty
            ? page.items.last.sequence
            : null;
        _loaded = true;
      });
    } on Object catch (error) {
      if (!mounted || request != _request) return;
      AppNotificationScope.maybeOf(context)?.show(
        message: '日志加载失败 · $error',
        tone: AppNotificationTone.error,
        action: AppNotificationAction(
          label: '重试',
          onPressed: () => unawaited(_reload()),
        ),
      );
    } finally {
      if (mounted && request == _request) {
        setState(() => _loading = false);
      }
    }
  }

  void _merge(List<LogExcerpt> incoming) {
    for (final excerpt in incoming) {
      if (_items.any((item) => item.sequence == excerpt.sequence)) continue;
      _items.add(excerpt);
    }
    _items.sort((left, right) => left.sequence.compareTo(right.sequence));
    _trim();
  }

  void _trim() {
    var bytes = _items.fold<int>(
      0,
      (total, item) => total + utf8.encode(item.text).length,
    );
    while (_items.length > _maxRows || bytes > _maxMemoryBytes) {
      final removed = _items.removeAt(0);
      bytes -= utf8.encode(removed.text).length;
    }
  }

  String _formatRetention(int bytes) {
    const int mebibyte = 1024 * 1024;
    const int kibibyte = 1024;
    if (bytes >= mebibyte && bytes % mebibyte == 0) {
      return '${bytes ~/ mebibyte} MiB';
    }
    if (bytes >= kibibyte && bytes % kibibyte == 0) {
      return '${bytes ~/ kibibyte} KiB';
    }
    return '$bytes B';
  }

  Future<void> _copy() async {
    await Clipboard.setData(ClipboardData(text: _exportText()));
    if (mounted) {
      AppNotificationScope.maybeOf(context)
          ?.show(message: '可见日志已复制。', tone: AppNotificationTone.success);
    }
  }

  Future<void> _export() async {
    final exporter = widget.exportLogs;
    if (exporter != null) {
      await exporter(widget.serviceId, List<LogExcerpt>.unmodifiable(_items));
      return;
    }
    final path = await _chooseExportPath();
    if (path == null || path.trim().isEmpty) return;
    await File(path.trim()).writeAsString(_exportText());
    if (mounted) {
      final message = '已导出脱敏日志：${path.trim()}';
      AppNotificationScope.maybeOf(context)
          ?.show(message: message, tone: AppNotificationTone.success);
    }
  }

  String _exportText() {
    final header = <String>[
      '# GPT Remote ${widget.serviceId.wireValue} log excerpts',
      '# exported at ${DateTime.now().toIso8601String()}',
      '# excerpt count: ${_items.length}',
      if (_gap) '# replay gap: true',
      '',
    ];
    return <String>[
      ...header,
      for (final item in _items)
        '[${item.occurredAt}] [${item.stream.wireValue}] '
            '[seq ${item.sequence}]'
            '${item.truncated ? ' [truncated]' : ''}'
            '${item.gap ? ' [gap:${item.gapReason?.wireValue ?? 'unknown'}]' : ''}\n'
            '${item.text}',
    ].join('\n');
  }

  Future<String?> _chooseExportPath() async {
    final controller = TextEditingController(
      text: Platform.environment['USERPROFILE'] == null
          ? 'gpt-remote-${widget.serviceId.wireValue}-logs.txt'
          : '${Platform.environment['USERPROFILE']}\\Desktop\\'
                'gpt-remote-${widget.serviceId.wireValue}-logs.txt',
    );
    try {
      return await showFDialog<String>(
        context: context,
        builder: (context, style, animation) => FDialog(
          animation: animation,
          builder: (context, style) {
            final theme = FTheme.of(context);
            return Padding(
              padding: const EdgeInsets.all(20),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  Text('导出脱敏日志', style: theme.typography.display.lg),
                  const SizedBox(height: 12),
                  FTextField(
                    key: const Key('log-export-path'),
                    control: FTextFieldControl.managed(controller: controller),
                    label: const Text('文件路径'),
                    description: const Text('文件仅包含当前可见、已脱敏的 Log Excerpts。'),
                  ),
                  const SizedBox(height: 16),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.end,
                    children: <Widget>[
                      FButton(
                        variant: FButtonVariant.outline,
                        mainAxisSize: MainAxisSize.min,
                        onPress: () => Navigator.of(context).pop(),
                        child: const Text('取消'),
                      ),
                      const SizedBox(width: 8),
                      FButton(
                        key: const Key('log-export-confirm'),
                        mainAxisSize: MainAxisSize.min,
                        onPress: () =>
                            Navigator.of(context).pop(controller.text),
                        child: const Text('导出'),
                      ),
                    ],
                  ),
                ],
              ),
            );
          },
        ),
      );
    } finally {
      controller.dispose();
    }
  }
}

final class _LogNotice extends StatelessWidget {
  const _LogNotice({super.key, required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final statusColors = FTheme.of(context).statusColors;
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: FAlert(
        icon: Icon(FLucideIcons.triangleAlert, color: statusColors.degraded),
        title: Text(message),
      ),
    );
  }
}
