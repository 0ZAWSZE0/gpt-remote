import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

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

enum _EventAuditTab { events, audit }

final class ServiceEventAuditPanel extends StatefulWidget {
  const ServiceEventAuditPanel({
    super.key,
    required this.serviceId,
    this.loadEvents,
    this.loadAudit,
    this.initiallyExpanded = false,
  });

  final ServiceId serviceId;
  final ServiceEventsLoader? loadEvents;
  final AuditEntriesLoader? loadAudit;
  final bool initiallyExpanded;

  @override
  State<ServiceEventAuditPanel> createState() => _ServiceEventAuditPanelState();
}

final class _ServiceEventAuditPanelState extends State<ServiceEventAuditPanel> {
  static const int _pageSize = 20;

  _EventAuditTab _tab = _EventAuditTab.events;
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
  String? _error;
  int _request = 0;

  bool get _available => widget.loadEvents != null || widget.loadAudit != null;

  @override
  Widget build(BuildContext context) {
    if (!_available) return const SizedBox.shrink();
    final scheme = Theme.of(context).colorScheme;
    return ExpansionTile(
      key: Key('service-event-audit-${widget.serviceId.wireValue}'),
      tilePadding: const EdgeInsets.symmetric(horizontal: 4),
      childrenPadding: const EdgeInsets.fromLTRB(4, 0, 4, 12),
      initiallyExpanded: widget.initiallyExpanded,
      leading: Icon(Icons.manage_search_outlined, color: scheme.primary),
      title: const Text('事件与审计证据'),
      subtitle: const Text('持久记录、过滤与分页；内容在写入前已脱敏'),
      onExpansionChanged: (expanded) {
        if (expanded && !_loaded && !_loading) {
          unawaited(_reload());
        }
      },
      children: <Widget>[
        SegmentedButton<_EventAuditTab>(
          key: const Key('event-audit-tab-selector'),
          segments: const <ButtonSegment<_EventAuditTab>>[
            ButtonSegment<_EventAuditTab>(
              value: _EventAuditTab.events,
              icon: Icon(Icons.timeline),
              label: Text('Service Events'),
            ),
            ButtonSegment<_EventAuditTab>(
              value: _EventAuditTab.audit,
              icon: Icon(Icons.policy_outlined),
              label: Text('审计'),
            ),
          ],
          selected: <_EventAuditTab>{_tab},
          onSelectionChanged: (selection) {
            setState(() {
              _tab = selection.single;
              _clearCurrent();
            });
            unawaited(_reload());
          },
        ),
        const SizedBox(height: 12),
        _filters(context),
        const SizedBox(height: 10),
        if (_replayGap) const _GapNotice(),
        if (_error != null)
          _EventAuditError(
            message: _error!,
            onRetry: () => unawaited(_reload()),
          ),
        if (_loading && !_loaded)
          const Padding(
            padding: EdgeInsets.all(20),
            child: Center(child: CircularProgressIndicator()),
          )
        else if (_loaded && _currentCount == 0)
          const Padding(
            padding: EdgeInsets.all(16),
            child: Text('当前过滤条件下没有持久记录。'),
          )
        else
          ..._items(context),
        if (_loaded)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Wrap(
              spacing: 8,
              children: <Widget>[
                OutlinedButton.icon(
                  key: const Key('event-audit-refresh'),
                  onPressed: _loading ? null : () => unawaited(_reload()),
                  icon: const Icon(Icons.refresh),
                  label: const Text('刷新'),
                ),
                if (_nextCursor != null)
                  FilledButton.tonalIcon(
                    key: const Key('event-audit-load-more'),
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

  int get _currentCount =>
      _tab == _EventAuditTab.events ? _events.length : _audit.length;

  Widget _filters(BuildContext context) {
    if (_tab == _EventAuditTab.events) {
      return Wrap(
        spacing: 12,
        runSpacing: 8,
        children: <Widget>[
          DropdownButton<EventSeverity?>(
            key: const Key('event-severity-filter'),
            value: _eventSeverity,
            hint: const Text('全部级别'),
            items: <DropdownMenuItem<EventSeverity?>>[
              const DropdownMenuItem<EventSeverity?>(
                value: null,
                child: Text('全部级别'),
              ),
              for (final severity in EventSeverity.values)
                DropdownMenuItem<EventSeverity?>(
                  value: severity,
                  child: Text(severity.wireValue),
                ),
            ],
            onChanged: _loading
                ? null
                : (value) {
                    setState(() => _eventSeverity = value);
                    unawaited(_reload());
                  },
          ),
          DropdownButton<FailureCategory?>(
            key: const Key('event-failure-filter'),
            value: _failureCategory,
            hint: const Text('全部失败分类'),
            items: <DropdownMenuItem<FailureCategory?>>[
              const DropdownMenuItem<FailureCategory?>(
                value: null,
                child: Text('全部失败分类'),
              ),
              for (final category in FailureCategory.values)
                DropdownMenuItem<FailureCategory?>(
                  value: category,
                  child: Text(category.wireValue),
                ),
            ],
            onChanged: _loading
                ? null
                : (value) {
                    setState(() => _failureCategory = value);
                    unawaited(_reload());
                  },
          ),
        ],
      );
    }
    return Wrap(
      spacing: 12,
      runSpacing: 8,
      children: <Widget>[
        DropdownButton<AuditOutcome?>(
          key: const Key('audit-outcome-filter'),
          value: _auditOutcome,
          hint: const Text('全部结果'),
          items: <DropdownMenuItem<AuditOutcome?>>[
            const DropdownMenuItem<AuditOutcome?>(
              value: null,
              child: Text('全部结果'),
            ),
            for (final outcome in AuditOutcome.values)
              DropdownMenuItem<AuditOutcome?>(
                value: outcome,
                child: Text(outcome.wireValue),
              ),
          ],
          onChanged: _loading
              ? null
              : (value) {
                  setState(() => _auditOutcome = value);
                  unawaited(_reload());
                },
        ),
        DropdownButton<OperationAction?>(
          key: const Key('audit-action-filter'),
          value: _auditAction,
          hint: const Text('全部操作'),
          items: <DropdownMenuItem<OperationAction?>>[
            const DropdownMenuItem<OperationAction?>(
              value: null,
              child: Text('全部操作'),
            ),
            for (final action in OperationAction.values)
              DropdownMenuItem<OperationAction?>(
                value: action,
                child: Text(action.wireValue),
              ),
          ],
          onChanged: _loading
              ? null
              : (value) {
                  setState(() => _auditAction = value);
                  unawaited(_reload());
                },
        ),
      ],
    );
  }

  List<Widget> _items(BuildContext context) {
    if (_tab == _EventAuditTab.events) {
      return _events
          .map(
            (event) => ListTile(
              key: Key('service-event-${event.eventId}'),
              dense: true,
              leading: _severityIcon(context, event.severity),
              title: Text(event.message),
              subtitle: Text(_eventSubtitle(event)),
            ),
          )
          .toList(growable: false);
    }
    return _audit
        .map(
          (entry) => ListTile(
            key: Key('audit-entry-${entry.sequence}'),
            dense: true,
            leading: Icon(
              entry.outcome == AuditOutcome.succeeded
                  ? Icons.verified_outlined
                  : Icons.report_gmailerrorred,
              color: entry.outcome == AuditOutcome.succeeded
                  ? const Color(0xFF16784A)
                  : Theme.of(context).colorScheme.error,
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
    final (icon, color) = switch (severity) {
      EventSeverity.info => (Icons.info_outline, const Color(0xFF35618E)),
      EventSeverity.warning => (Icons.warning_amber, const Color(0xFF9A6700)),
      EventSeverity.error => (
        Icons.error_outline,
        Theme.of(context).colorScheme.error,
      ),
    };
    return Icon(icon, color: color);
  }

  void _clearCurrent() {
    _events.clear();
    _audit.clear();
    _nextCursor = null;
    _loaded = false;
    _error = null;
    _replayGap = false;
  }

  Future<void> _reload() async {
    final request = ++_request;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      if (_tab == _EventAuditTab.events) {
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
      if (_tab == _EventAuditTab.events) {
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
      setState(() => _error = error.toString());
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
    final scheme = Theme.of(context).colorScheme;
    return Container(
      key: const Key('event-audit-replay-gap'),
      margin: const EdgeInsets.only(bottom: 8),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.tertiaryContainer,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Text(
        '部分持久证据已按保留策略清理，当前列表不是完整回放。',
        style: TextStyle(color: scheme.onTertiaryContainer),
      ),
    );
  }
}

final class _EventAuditError extends StatelessWidget {
  const _EventAuditError({required this.message, required this.onRetry});

  final String message;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      key: const Key('event-audit-error'),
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
