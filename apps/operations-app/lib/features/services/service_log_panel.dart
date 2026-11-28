import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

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
  });

  final ServiceId serviceId;
  final ServiceLogsLoader loadLogs;
  final Stream<LogExcerpt> events;
  final LogExporter? exportLogs;
  final bool initiallyExpanded;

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
  String? _error;
  int _request = 0;
  int _retentionDays = 7;
  int _retentionBytes = 2 * 1024 * 1024;
  int? _nextCursor;

  @override
  void dispose() {
    unawaited(_subscription?.cancel());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return ExpansionTile(
      key: Key('service-logs-${widget.serviceId.wireValue}'),
      tilePadding: const EdgeInsets.symmetric(horizontal: 4),
      childrenPadding: const EdgeInsets.fromLTRB(4, 0, 4, 12),
      initiallyExpanded: widget.initiallyExpanded,
      leading: Icon(Icons.receipt_long_outlined, color: scheme.primary),
      title: const Text('日志摘录'),
      subtitle: Text(
        '实时脱敏输出 · ${_formatRetention(_retentionBytes)} / '
        '$_retentionDays 天保留上限',
      ),
      onExpansionChanged: (expanded) {
        if (expanded) {
          unawaited(_subscription?.cancel());
          _subscription = widget.events.listen(_onStreamEvent);
          if (!_loaded && !_loading) unawaited(_reload());
        } else {
          unawaited(_subscription?.cancel());
          _subscription = null;
        }
      },
      children: <Widget>[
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
        if (_error != null)
          _LogError(message: _error!, onRetry: () => unawaited(_reload())),
        if (_loading && !_loaded)
          const Padding(
            padding: EdgeInsets.all(20),
            child: Center(child: CircularProgressIndicator()),
          )
        else if (_loaded && _items.isEmpty)
          const Padding(padding: EdgeInsets.all(16), child: Text('还没有保留的日志摘录。'))
        else
          ..._items.map(
            (item) => ListTile(
              key: Key('log-excerpt-${item.sequence}'),
              dense: true,
              leading: Icon(
                item.stream == LogStream.stderr
                    ? Icons.error_outline
                    : Icons.terminal,
                color: item.gap ? scheme.error : scheme.onSurfaceVariant,
              ),
              title: SelectableText(
                item.text,
                style: const TextStyle(fontFamily: 'monospace'),
              ),
              subtitle: Text(
                '${item.occurredAt} · ${item.stream.wireValue} · '
                'seq ${item.sequence} · ${item.sourceGeneration}'
                '${item.gap ? ' · GAP ${item.gapReason?.wireValue ?? ''}' : ''}'
                '${item.truncated ? ' · truncated' : ''}',
              ),
            ),
          ),
        if (_loaded)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Wrap(
              spacing: 8,
              runSpacing: 8,
              children: <Widget>[
                OutlinedButton.icon(
                  key: const Key('logs-copy'),
                  onPressed: _items.isEmpty ? null : _copy,
                  icon: const Icon(Icons.copy_all_outlined),
                  label: const Text('复制可见日志'),
                ),
                OutlinedButton.icon(
                  key: const Key('logs-export'),
                  onPressed: _items.isEmpty ? null : _export,
                  icon: const Icon(Icons.save_alt_outlined),
                  label: const Text('导出脱敏日志'),
                ),
                if (_nextCursor != null)
                  FilledButton.tonalIcon(
                    key: const Key('logs-load-more'),
                    onPressed: _loading ? null : () => unawaited(_loadMore()),
                    icon: _loading
                        ? const SizedBox.square(
                            dimension: 16,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : const Icon(Icons.expand_more),
                    label: const Text('加载更多'),
                  ),
              ],
            ),
          ),
      ],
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
    setState(() {
      _loading = true;
      _error = null;
    });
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
      setState(() => _error = error.toString());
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
      setState(() => _error = error.toString());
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
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text('已导出脱敏日志：${path.trim()}')));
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
      return await showDialog<String>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('导出脱敏日志'),
          content: TextField(
            key: const Key('log-export-path'),
            controller: controller,
            decoration: const InputDecoration(
              labelText: '文件路径',
              helperText: '文件仅包含当前可见、已脱敏的 Log Excerpts。',
            ),
          ),
          actions: <Widget>[
            TextButton(
              onPressed: () => Navigator.of(context).pop(),
              child: const Text('取消'),
            ),
            FilledButton(
              key: const Key('log-export-confirm'),
              onPressed: () => Navigator.of(context).pop(controller.text),
              child: const Text('导出'),
            ),
          ],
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
    final scheme = Theme.of(context).colorScheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 8),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.tertiaryContainer,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Text(message, style: TextStyle(color: scheme.onTertiaryContainer)),
    );
  }
}

final class _LogError extends StatelessWidget {
  const _LogError({required this.message, required this.onRetry});

  final String message;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 8),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.errorContainer,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Row(
        children: <Widget>[
          Expanded(
            child: Text(
              message,
              style: TextStyle(color: scheme.onErrorContainer),
            ),
          ),
          TextButton(onPressed: onRetry, child: const Text('重试')),
        ],
      ),
    );
  }
}
