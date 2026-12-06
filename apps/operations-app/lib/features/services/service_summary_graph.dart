import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart'
    hide ServiceOperationRequest;

import '../../theme/app_radii.dart';
import 'service_control_actions.dart';
import 'service_presentation.dart';

final class ServiceSummaryChain extends StatelessWidget {
  const ServiceSummaryChain({
    super.key,
    required this.services,
    required this.onOperation,
    required this.onOpenService,
  });

  final List<ServiceObservation> services;
  final ServiceOperationRequest onOperation;
  final ValueChanged<ServiceId> onOpenService;

  @override
  Widget build(BuildContext context) {
    return LayoutBuilder(
      builder: (context, constraints) {
        final horizontal = constraints.maxWidth >= 720;
        if (horizontal) {
          return IntrinsicHeight(
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                for (var index = 0; index < services.length; index++) ...[
                  if (index > 0)
                    ServiceDependencyArrow(
                      key: Key(
                        'service-dependency-arrow-'
                        '${services[index - 1].serviceId.wireValue}-'
                        '${services[index].serviceId.wireValue}',
                      ),
                      direction: Axis.horizontal,
                      description:
                          '${serviceName(services[index - 1].serviceId)} → '
                          '${serviceName(services[index].serviceId)}',
                    ),
                  Expanded(
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(minHeight: 140),
                      child: ServiceSummaryCard(
                        service: services[index],
                        onOperation: onOperation,
                        onOpen: () => onOpenService(services[index].serviceId),
                      ),
                    ),
                  ),
                ],
              ],
            ),
          );
        }
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            for (var index = 0; index < services.length; index++) ...[
              if (index > 0)
                ServiceDependencyArrow(
                  key: Key(
                    'service-dependency-arrow-'
                    '${services[index - 1].serviceId.wireValue}-'
                    '${services[index].serviceId.wireValue}',
                  ),
                  direction: Axis.vertical,
                  description:
                      '${serviceName(services[index - 1].serviceId)} → '
                      '${serviceName(services[index].serviceId)}',
                ),
              ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 140),
                child: ServiceSummaryCard(
                  service: services[index],
                  onOperation: onOperation,
                  onOpen: () => onOpenService(services[index].serviceId),
                ),
              ),
            ],
          ],
        );
      },
    );
  }
}

final class ServiceDependencyArrow extends StatelessWidget {
  const ServiceDependencyArrow({
    super.key,
    required this.direction,
    required this.description,
  });

  final Axis direction;
  final String description;

  @override
  Widget build(BuildContext context) {
    final horizontal = direction == Axis.horizontal;
    final color = FTheme.of(context).colors.primary;
    return Semantics(
      label: '依赖关系：$description',
      child: FTooltip(
        tipBuilder: (context, _) => Text(description),
        child: SizedBox(
          width: horizontal ? 36 : null,
          height: horizontal ? null : 32,
          child: Center(
            child: CustomPaint(
              size: horizontal ? const Size(22, 14) : const Size(14, 20),
              painter: _ServiceDependencyArrowPainter(
                direction: direction,
                color: color,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

final class _ServiceDependencyArrowPainter extends CustomPainter {
  const _ServiceDependencyArrowPainter({
    required this.direction,
    required this.color,
  });

  final Axis direction;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..color = color
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round
      ..style = PaintingStyle.stroke;

    if (direction == Axis.horizontal) {
      final midY = size.height / 2;
      final endX = size.width - 2;
      canvas.drawLine(Offset(2, midY), Offset(endX, midY), paint);
      final head = Path()
        ..moveTo(endX - 5, midY - 4.5)
        ..lineTo(endX, midY)
        ..lineTo(endX - 5, midY + 4.5);
      canvas.drawPath(head, paint);
    } else {
      final midX = size.width / 2;
      final endY = size.height - 2;
      canvas.drawLine(Offset(midX, 2), Offset(midX, endY), paint);
      final head = Path()
        ..moveTo(midX - 4.5, endY - 5)
        ..lineTo(midX, endY)
        ..lineTo(midX + 4.5, endY - 5);
      canvas.drawPath(head, paint);
    }
  }

  @override
  bool shouldRepaint(covariant _ServiceDependencyArrowPainter oldDelegate) =>
      oldDelegate.direction != direction || oldDelegate.color != color;
}

final class ServiceSummaryCard extends StatelessWidget {
  const ServiceSummaryCard({
    super.key,
    required this.service,
    required this.onOperation,
    required this.onOpen,
  });

  final ServiceObservation service;
  final ServiceOperationRequest onOperation;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final presentation = ServiceStatusPresentation.forObservation(service);
    final serviceWire = service.serviceId.wireValue;
    final statusColor = presentation.color(context);
    final hint = serviceCardHint(service);
    final semantics = <String>[
      serviceName(service.serviceId),
      '状态：${presentation.label}',
      '生命周期：${service.lifecycleState.wireValue}',
      '健康：${service.healthState.wireValue}',
      '期望：${service.desiredState.wireValue}',
      if (service.gatewayConnectivity != null)
        '网关连接：${service.gatewayConnectivity!.wireValue}',
      if (service.failureCategory != null)
        '失败分类：${service.failureCategory!.wireValue}',
      if (service.instanceKind != null) '实例：${service.instanceKind!.wireValue}',
    ].join('，');
    return Semantics(
      container: true,
      explicitChildNodes: true,
      button: true,
      label: semantics,
      child: FTappable(
        key: Key('service-summary-card-$serviceWire'),
        behavior: HitTestBehavior.opaque,
        onPress: onOpen,
        child: FCard(
          child: Padding(
            padding: const EdgeInsets.all(12),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    Container(
                      key: Key('service-icon-$serviceWire'),
                      width: 34,
                      height: 34,
                      alignment: Alignment.center,
                      decoration: BoxDecoration(
                        color: statusColor.withValues(alpha: 0.12),
                        borderRadius: AppRadii.borderRadius,
                      ),
                      child: buildServiceIcon(
                        service.serviceId,
                        size: 20,
                        color: statusColor,
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(
                        serviceName(service.serviceId),
                        style: theme.typography.body.md.copyWith(
                          color: theme.colors.foreground,
                          fontWeight: FontWeight.w700,
                        ),
                      ),
                    ),
                    ServiceStatusPoint(
                      serviceId: service.serviceId,
                      presentation: presentation,
                    ),
                  ],
                ),
                if (hint != null) ...<Widget>[
                  const SizedBox(height: 6),
                  Text(
                    hint,
                    style: theme.typography.body.xs.copyWith(
                      color: statusColor,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ],
                const SizedBox(height: 8),
                FDivider(
                  style: .delta(
                    padding: .value(EdgeInsets.symmetric(vertical: 8)),
                  ),
                ),
                if (service.serviceId == ServiceId.codexAppServer)
                  AppServerControlActions(
                    service: service,
                    onOperation: onOperation,
                    compact: true,
                  )
                else
                  RootControlActions(
                    service: service,
                    onOperation: onOperation,
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

final class ServiceStatusPoint extends StatelessWidget {
  const ServiceStatusPoint({
    super.key,
    required this.serviceId,
    required this.presentation,
  });

  final ServiceId serviceId;
  final ServiceStatusPresentation presentation;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final color = presentation.color(context);
    return FTooltip(
      tipBuilder: (context, _) => Text(presentation.label),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: <Widget>[
          SizedBox(
            key: Key('service-status-point-${serviceId.wireValue}'),
            width: 14,
            height: 14,
            child: CustomPaint(
              painter: ServiceStatusPointPainter(
                color: color,
                ringColor: color.withValues(alpha: 0.28),
              ),
            ),
          ),
          const SizedBox(width: 5),
          Text(
            presentation.label,
            style: theme.typography.body.sm.copyWith(
              color: color,
              fontWeight: FontWeight.w700,
            ),
          ),
        ],
      ),
    );
  }
}

final class ServiceStatusPointPainter extends CustomPainter {
  const ServiceStatusPointPainter({
    required this.color,
    required this.ringColor,
  });

  final Color color;
  final Color ringColor;

  @override
  void paint(Canvas canvas, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final outerRadius = size.shortestSide / 2;
    final innerRadius = outerRadius * 0.56;
    canvas.drawCircle(center, outerRadius, Paint()..color = ringColor);
    canvas.drawCircle(center, innerRadius, Paint()..color = color);
  }

  @override
  bool shouldRepaint(covariant ServiceStatusPointPainter oldDelegate) =>
      oldDelegate.color != color || oldDelegate.ringColor != ringColor;
}

final class ServiceInfoPill extends StatelessWidget {
  const ServiceInfoPill({super.key, required this.label, required this.value});

  final String label;
  final String value;

  @override
  Widget build(BuildContext context) {
    return FBadge(
      variant: FBadgeVariant.secondary,
      child: Text('$label $value'),
    );
  }
}
