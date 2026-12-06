import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:forui/forui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../notifications/app_notifications.dart';
import '../../theme/app_theme.dart';

typedef ServiceEventsLoader = Future<ServiceEventPage> Function({
  required ServiceId serviceId,
  required int after,
  required int limit,
  EventSeverity? severity,
  FailureCategory? failureCategory,
  ServiceEventKind? kind,
  String? operationId,
});

typedef AuditEntriesLoader = Future<AuditEntryPage> Function({
  required ServiceId serviceId,
  required int after,
  required int limit,
  AuditSeverity? severity,
  AuditOutcome? outcome,
  OperationAction? action,
  String? operationId,
});

enum ServiceEventAuditTab { events, audit }

final class ServiceEventAuditPanel extends StatefulWidget {
  const ServiceEventAuditPanel({
    super.key,
    required this.serviceId,
    this.loadEvents,
    this.loadAudit,
    this.initiallyExpanded = false,
    this.initialTab = ServiceEventAuditTab.events,
    this.showTabSelector = true,
    this.embedded = false,
  });

  final ServiceId serviceId;
  final ServiceEventsLoader? loadEvents;
  final AuditEntriesLoader? loadAudit;
  final bool initiallyExpanded;
  final ServiceEventAuditTab initialTab;
  final bool showTabSelector;
  final bool embedded;

  @override
  State<ServiceEventAuditPanel> createState() => _ServiceEventAuditPanelState();
}

final class _ServiceEventAuditPanelState extends State<ServiceEventAuditPanel> {
  static const int _pageSize = 20;

  ServiceEventAuditTab _tab = ServiceEventAuditTab.events;
  bool _expanded = false;

  @override
  void initState() {
    super.initState();
    _tab = widget.initialTab;
    _expanded = widget.initiallyExpanded;
    if (widget.embedded || _expanded) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && !_loaded && !_loading) unawaited(_reload());
      });
    }
  }

  EventSeverity? _eventSeverity;
  FailureCategory? _failureCategory;
  AuditOutcome? _auditOutcome;
  OperationAction? _auditAction;
  final List<ServiceEvent> _events = <ServiceEvent>[];
  final List<AuditEntry> _audit = <AuditEntry>[];
  int? _nextCursor;
  bool _loading = false;
  bool _loaded = false;
  bool _replayGap = false;
  int _request = 0;

  bool get _available => widget.loadEvents != null || widget.loadAudit != null;

  @override
  Widget build(BuildContext context) {
    if (!_available) return const SizedBox.shrink();
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final children = <Widget>[
      if (widget.showTabSelector) ...<Widget>[
        FTabs(
          key: const Key('event-audit-tab-selector'),
          control: FTabControl.lifted(
            index: _tab == ServiceEventAuditTab.events ? 0 : 1,
            onChange: (index) {
              final next = index == 0
                  ? ServiceEventAuditTab.events
                  : ServiceEventAuditTab.audit;
              if (next == _tab) return;
              setState(() {
                _tab = next;
                _clearCurrent();
              });
              unawaited(_reload());
            },
          ),
          children: const <FTabEntry>[
            FTabEntry(
              label: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Icon(FLucideIcons.activity, size: 15),
                  SizedBox(width: 6),
                  Text('Service Events'),
                ],
              ),
              child: SizedBox.shrink(),
            ),
            FTabEntry(
              label: Row(
                mainAxisSize: MainAxisSize.min,
                children: <Widget>[
                  Icon(FLucideIcons.shieldCheck, size: 15),
                  SizedBox(width: 6),
                  Text('审计'),
                ],
              ),
              child: SizedBox.shrink(),
            ),
          ],
        ),
        const SizedBox(height: 12),
      ],
      _filters(context),
      const SizedBox(height: 10),
      if (_replayGap) const _GapNotice(),

      if (_loading && !_loaded)
        const Padding(
          padding: EdgeInsets.all(20),
          child: Center(child: FCircularProgress()),
        )
      else if (_loaded && _currentCount == 0)
        Padding(
          padding: const EdgeInsets.all(16),
          child: Text(
            '当前过滤条件下没有持久记录。',
            style: theme.typography.body.sm.copyWith(
              color: colors.mutedForeground,
            ),
          ),
        )
      else if (_currentCount > 0)
        FItemGroup(divider: FItemDivider.full, children: _items(context)),
      if (_loaded)
        Padding(
          padding: const EdgeInsets.only(top: 10),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            children: <Widget>[
              FButton(
                key: const Key('event-audit-refresh'),
                variant: FButtonVariant.outline,
                size: FButtonSizeVariant.sm,
                mainAxisSize: MainAxisSize.min,
                onPress: _loading ? null : () => unawaited(_reload()),
                prefix: const Icon(FLucideIcons.refreshCw, size: 15),
                child: const Text('刷新'),
              ),
              if (_nextCursor != null)
                FButton(
                  key: const Key('event-audit-load-more'),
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
        key: Key('service-event-audit-${widget.serviceId.wireValue}'),
        padding: const EdgeInsets.only(top: 4),
        child: content,
      );
    }
    return FCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: <Widget>[
          FItem(
            key: Key('service-event-audit-${widget.serviceId.wireValue}'),
            semanticsExpanded: _expanded,
            prefix: Icon(FLucideIcons.search, size: 18, color: colors.primary),
            title: const Text('事件与审计证据'),
            subtitle: const Text('持久记录、过滤与分页；内容在写入前已脱敏'),
            suffix: Icon(
              _expanded ? FLucideIcons.chevronUp : FLucideIcons.chevronDown,
              size: 16,
              color: colors.mutedForeground,
            ),
            onPress: () {
              final nextExpanded = !_expanded;
              setState(() => _expanded = nextExpanded);
              if (nextExpanded && !_loaded && !_loading) {
                unawaited(_reload());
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

  int get _currentCount =>
      _tab == ServiceEventAuditTab.events ? _events.length : _audit.length;

  Widget _filters(BuildContext context) {
    if (_tab == ServiceEventAuditTab.events) {
      return Wrap(
        spacing: 12,
        runSpacing: 8,
        children: <Widget>[
          SizedBox(
            width: 190,
            child: FSelect<EventSeverity?>.rich(
              key: const Key('event-severity-filter'),
              size: FTextFieldSizeVariant.sm,
              control: FSelectControl<EventSeverity?>.lifted(
                value: _eventSeverity,
                onChange: (value) {
                  setState(() => _eventSeverity = value);
                  unawaited(_reload());
                },
              ),
              enabled: !_loading,
              hint: '全部级别',
              format: (value) => value?.wireValue ?? '全部级别',
              children: <FSelectItemMixin>[
                FSelectItem<EventSeverity?>(
                  title: const Text('全部级别'),
                  value: null,
                ),
                for (final severity in EventSeverity.values)
                  FSelectItem<EventSeverity?>(
                    title: Text(severity.wireValue),
                    value: severity,
                  ),
              ],
            ),
          ),
          SizedBox(
            width: 220,
            child: FSelect<FailureCategory?>.rich(
              key: const Key('event-failure-filter'),
              size: FTextFieldSizeVariant.sm,
              control: FSelectControl<FailureCategory?>.lifted(
                value: _failureCategory,
                onChange: (value) {
                  setState(() => _failureCategory = value);
                  unawaited(_reload());
                },
              ),
              enabled: !_loading,
              hint: '全部失败分类',
              format: (value) => value?.wireValue ?? '全部失败分类',
              children: <FSelectItemMixin>[
                FSelectItem<FailureCategory?>(
                  title: const Text('全部失败分类'),
                  value: null,
                ),
                for (final category in FailureCategory.values)
                  FSelectItem<FailureCategory?>(
                    title: Text(category.wireValue),
                    value: category,
                  ),
              ],
            ),
          ),
        ],
      );
    }
    return Wrap(
      spacing: 12,
      runSpacing: 8,
      children: <Widget>[
        SizedBox(
          width: 190,
          child: FSelect<AuditOutcome?>.rich(
            key: const Key('audit-outcome-filter'),
            size: FTextFieldSizeVariant.sm,
            control: FSelectControl<AuditOutcome?>.lifted(
              value: _auditOutcome,
              onChange: (value) {
                setState(() => _auditOutcome = value);
                unawaited(_reload());
              },
            ),
            enabled: !_loading,
            hint: '全部结果',
            format: (value) => value?.wireValue ?? '全部结果',
            children: <FSelectItemMixin>[
              FSelectItem<AuditOutcome?>(
                title: const Text('全部结果'),
                value: null,
              ),
              for (final outcome in AuditOutcome.values)
                FSelectItem<AuditOutcome?>(
                  title: Text(outcome.wireValue),
                  value: outcome,
                ),
            ],
          ),
        ),
        SizedBox(
          width: 210,
          child: FSelect<OperationAction?>.rich(
            key: const Key('audit-action-filter'),
            size: FTextFieldSizeVariant.sm,
            control: FSelectControl<OperationAction?>.lifted(
              value: _auditAction,
              onChange: (value) {
                setState(() => _auditAction = value);
                unawaited(_reload());
              },
            ),
            enabled: !_loading,
            hint: '全部操作',
            format: (value) => value?.wireValue ?? '全部操作',
            children: <FSelectItemMixin>[
              FSelectItem<OperationAction?>(
                title: const Text('全部操作'),
                value: null,
              ),
              for (final action in OperationAction.values)
                FSelectItem<OperationAction?>(
                  title: Text(action.wireValue),
                  value: action,
                ),
            ],
          ),
        ),
      ],
    );
  }

  List<FItemMixin> _items(BuildContext context) {
    final statusColors = FTheme.of(context).statusColors;
    if (_tab == ServiceEventAuditTab.events) {
      return _events
          .map(
            (event) => FItem(
              key: Key('service-event-${event.eventId}'),
              prefix: _severityIcon(context, event.severity),
              title: Text(event.message),
              subtitle: Text(_eventSubtitle(event)),
            ),
          )
          .toList(growable: false);
    }
    return _audit
        .map(
          (entry) => FItem(
            key: Key('audit-entry-${entry.sequence}'),
            prefix: Icon(
              entry.outcome == AuditOutcome.succeeded
                  ? FLucideIcons.shieldCheck
                  : FLucideIcons.shieldAlert,
              size: 16,
              color: entry.outcome == AuditOutcome.succeeded
                  ? statusColors.running
                  : statusColors.stopped,
            ),
            title: Text(entry.message),
            subtitle: Text(_auditSubtitle(entry)),
          ),
        )
        .toList(growable: false);
  }

  String _eventSubtitle(ServiceEvent event) {
    final failure = event.failureCategory == null
        ? ''
        : ' · ${event.failureCategory!.wireValue}';
    final operation = event.operationId == null
        ? ''
        : ' · op ${event.operationId}';
    return '${event.occurredAt} · ${event.kind.wireValue} · '
        '${event.severity.wireValue} · seq ${event.eventId}$failure$operation';
  }

  String _auditSubtitle(AuditEntry entry) {
    return '${entry.occurredAt} · ${entry.action.wireValue} · '
        '${entry.outcome.wireValue} · ${entry.severity.wireValue} · '
        'seq ${entry.sequence} · op ${entry.operationId}';
  }

  Widget _severityIcon(BuildContext context, EventSeverity severity) {
    final statusColors = FTheme.of(context).statusColors;
    final (icon, color) = switch (severity) {
      EventSeverity.info => (FLucideIcons.info, statusColors.info),
      EventSeverity.warning => (
        FLucideIcons.triangleAlert,
        statusColors.degraded,
      ),
      EventSeverity.error => (FLucideIcons.circleAlert, statusColors.stopped),
    };
    return Icon(icon, size: 16, color: color);
  }

  void _clearCurrent() {
    _events.clear();
    _audit.clear();
    _nextCursor = null;
    _loaded = false;
    _replayGap = false;
  }

  Future<void> _reload() async {
    final request = ++_request;
    setState(() => _loading = true);
    try {
      if (_tab == ServiceEventAuditTab.events) {
        final page = await widget.loadEvents!(
          serviceId: widget.serviceId,
          after: 0,
          limit: _pageSize,
          severity: _eventSeverity,
          failureCategory: _failureCategory,
        );
        if (!mounted || request != _request) return;
        setState(() {
          _events
            ..clear()
            ..addAll(page.items);
          _nextCursor = page.nextCursor;
          _replayGap = page.replayGap;
          _loaded = true;
        });
      } else {
        final page = await widget.loadAudit!(
          serviceId: widget.serviceId,
          after: 0,
          limit: _pageSize,
          outcome: _auditOutcome,
          action: _auditAction,
        );
        if (!mounted || request != _request) return;
        setState(() {
          _audit
            ..clear()
            ..addAll(page.items);
          _nextCursor = page.nextCursor;
          _replayGap = page.replayGap;
          _loaded = true;
        });
      }
    } on Object catch (error) {
      if (!mounted || request != _request) return;
      AppNotificationScope.maybeOf(context)?.show(
        message: '事件与审计加载失败 · $error',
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
      if (_tab == ServiceEventAuditTab.events) {
        final page = await widget.loadEvents!(
          serviceId: widget.serviceId,
          after: cursor,
          limit: _pageSize,
          severity: _eventSeverity,
          failureCategory: _failureCategory,
        );
        if (!mounted || request != _request) return;
        setState(() {
          _events.addAll(page.items);
          _nextCursor = page.nextCursor;
          _replayGap = _replayGap || page.replayGap;
        });
      } else {
        final page = await widget.loadAudit!(
          serviceId: widget.serviceId,
          after: cursor,
          limit: _pageSize,
          outcome: _auditOutcome,
          action: _auditAction,
        );
        if (!mounted || request != _request) return;
        setState(() {
          _audit.addAll(page.items);
          _nextCursor = page.nextCursor;
          _replayGap = _replayGap || page.replayGap;
        });
      }
    } on Object catch (error) {
      if (!mounted || request != _request) return;
      AppNotificationScope.maybeOf(context)?.show(
        message: '更多事件与审计加载失败 · $error',
        tone: AppNotificationTone.error,
        action: AppNotificationAction(
          label: '重试',
          onPressed: () => unawaited(_loadMore()),
        ),
      );
    } finally {
      if (mounted && request == _request) {
        setState(() => _loading = false);
      }
    }
  }
}

final class _GapNotice extends StatelessWidget {
  const _GapNotice();

  @override
  Widget build(BuildContext context) {
    final statusColors = FTheme.of(context).statusColors;
    return Padding(
      padding: const EdgeInsets.only(bottom: 10),
      child: FAlert(
        key: const Key('event-audit-replay-gap'),
        icon: Icon(FLucideIcons.triangleAlert, color: statusColors.degraded),
        title: const Text('部分持久证据已按保留策略清理，当前列表不是完整回放。'),
      ),
    );
  }
}
