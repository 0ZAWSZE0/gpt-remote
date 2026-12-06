import 'package:flutter_svg/flutter_svg.dart';
import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../theme/app_theme.dart';

typedef ServiceOperationRequest = Future<void> Function(
  ServiceId serviceId,
  OperationAction action, {
  String? confirmation,
});
typedef StackOperationRequest = Future<void> Function(OperationAction action);
typedef StackOperationChoiceRequest = Future<void> Function(StackChoice choice);

enum ServiceStatusTone { red, yellow, green, gray }

final class ServiceStatusPresentation {
  const ServiceStatusPresentation(this.tone, this.label);

  final ServiceStatusTone tone;
  final String label;

  factory ServiceStatusPresentation.forObservation(ServiceObservation service) {
    if (service.lifecycleState == LifecycleState.failed ||
        service.lifecycleState == LifecycleState.stopTimedOut ||
        service.healthState == HealthState.unhealthy) {
      return const ServiceStatusPresentation(ServiceStatusTone.red, '异常');
    }
    final noInstance = service.instanceKind == null;
    if (service.lifecycleState == LifecycleState.stopped ||
        (service.lifecycleState == LifecycleState.unknown && noInstance)) {
      return const ServiceStatusPresentation(ServiceStatusTone.gray, '已停止');
    }
    if (service.serviceId == ServiceId.hostAgent &&
        service.gatewayConnectivity == GatewayConnectivity.unknown) {
      return const ServiceStatusPresentation(ServiceStatusTone.yellow, '待连接');
    }
    if (service.serviceId == ServiceId.hostAgent &&
        service.gatewayConnectivity == GatewayConnectivity.disconnected) {
      return const ServiceStatusPresentation(ServiceStatusTone.red, '未连接');
    }
    if (service.instanceKind == InstanceKind.unmanaged ||
        service.lifecycleState == LifecycleState.starting ||
        service.lifecycleState == LifecycleState.stopping ||
        service.lifecycleState == LifecycleState.unknown ||
        service.healthState == HealthState.unknown ||
        (service.gatewayConnectivity != null &&
            service.gatewayConnectivity != GatewayConnectivity.connected)) {
      return const ServiceStatusPresentation(ServiceStatusTone.yellow, '需关注');
    }
    return const ServiceStatusPresentation(ServiceStatusTone.green, '正常');
  }

  Color color(BuildContext context) {
    final statusColors = FTheme.of(context).statusColors;
    return switch (tone) {
      ServiceStatusTone.red => statusColors.stopped,
      ServiceStatusTone.yellow => statusColors.degraded,
      ServiceStatusTone.green => statusColors.running,
      ServiceStatusTone.gray => statusColors.unknown,
    };
  }
}

enum ServicePresentation {
  healthy,
  unhealthy,
  stopped,
  unmanaged,
  unknown;

  factory ServicePresentation.forObservation(ServiceObservation service) {
    if (service.lifecycleState == LifecycleState.stopped &&
        service.desiredState == DesiredState.stopped) {
      return ServicePresentation.stopped;
    }
    if (service.instanceKind == InstanceKind.unmanaged) {
      return ServicePresentation.unmanaged;
    }
    if (service.lifecycleState == LifecycleState.failed ||
        service.healthState == HealthState.unhealthy) {
      return ServicePresentation.unhealthy;
    }
    if (service.healthState == HealthState.unknown) {
      return ServicePresentation.unknown;
    }
    return ServicePresentation.healthy;
  }

  String get label => switch (this) {
    ServicePresentation.healthy => '健康',
    ServicePresentation.unhealthy => '不健康',
    ServicePresentation.stopped => '已停止',
    ServicePresentation.unmanaged => '外部实例',
    ServicePresentation.unknown => '状态未知',
  };

  IconData get icon => switch (this) {
    ServicePresentation.healthy => FLucideIcons.circleCheck,
    ServicePresentation.unhealthy => FLucideIcons.circleAlert,
    ServicePresentation.stopped => FLucideIcons.circleStop,
    ServicePresentation.unmanaged => FLucideIcons.unlink,
    ServicePresentation.unknown => FLucideIcons.circleQuestionMark,
  };

  Color color(BuildContext context) {
    final statusColors = FTheme.of(context).statusColors;
    return switch (this) {
      ServicePresentation.healthy => statusColors.running,
      ServicePresentation.unhealthy => statusColors.stopped,
      ServicePresentation.stopped => statusColors.unknown,
      ServicePresentation.unmanaged => statusColors.degraded,
      ServicePresentation.unknown => statusColors.degraded,
    };
  }
}

Color connectivityColor(FThemeData theme, GatewayConnectivity connectivity) {
  final statusColors = theme.statusColors;
  return switch (connectivity) {
    GatewayConnectivity.connected => statusColors.running,
    GatewayConnectivity.disconnected => statusColors.stopped,
    GatewayConnectivity.unknown => statusColors.degraded,
  };
}

String serviceName(ServiceId serviceId) => switch (serviceId) {
  ServiceId.gateway => '网关',
  ServiceId.hostAgent => '本机助手',
  ServiceId.codexAppServer => 'Codex 引擎',
};

IconData serviceIcon(ServiceId serviceId) => switch (serviceId) {
  ServiceId.gateway => FLucideIcons.router,
  ServiceId.hostAgent => FLucideIcons.monitor,
  ServiceId.codexAppServer => FLucideIcons.cpu,
};

Widget buildServiceIcon(
  ServiceId serviceId, {
  required double size,
  required Color color,
}) {
  return switch (serviceId) {
    ServiceId.codexAppServer => SvgPicture.asset(
      'assets/icons/chatgpt.svg',
      width: size,
      height: size,
      colorFilter: ColorFilter.mode(color, BlendMode.srcIn),
    ),
    ServiceId.gateway || ServiceId.hostAgent => Icon(
      serviceIcon(serviceId),
      size: size,
      color: color,
    ),
  };
}

String? serviceCardHint(ServiceObservation service) {
  if (service.currentOperationId != null) return '操作进行中';
  if (service.instanceKind == InstanceKind.unmanaged) return '检测到外部进程';
  if (service.lifecycleState == LifecycleState.stopTimedOut) return '停止超时';
  if (service.lifecycleState == LifecycleState.failed ||
      service.healthState == HealthState.unhealthy ||
      service.failureCategory != null) {
    return '服务异常，请查看日志';
  }
  if (service.serviceId == ServiceId.hostAgent &&
      service.gatewayConnectivity == GatewayConnectivity.unknown) {
    return '等待与网关配对';
  }
  if (service.gatewayConnectivity == GatewayConnectivity.disconnected) {
    return '与网关连接中断';
  }
  return switch (service.lifecycleState) {
    LifecycleState.starting => '正在启动',
    LifecycleState.stopping => '正在停止',
    LifecycleState.stopped => '服务已停止',
    LifecycleState.unknown => '正在确认状态',
    _ => null,
  };
}

String serviceDescription(ServiceId serviceId) => switch (serviceId) {
  ServiceId.gateway => '让浏览器和远程设备连接到本机。',
  ServiceId.hostAgent => '连接网关，并管理 Codex 引擎。',
  ServiceId.codexAppServer => '实际运行 Codex 任务。',
};

int gatewayPort(ServiceConfigurationState? configuration) {
  for (final revision in <ConfigurationRevision?>[
    configuration?.active,
    configuration?.applied,
    configuration?.pending,
    configuration?.lastKnownGood,
  ]) {
    final gateway = revision?.gateway;
    if (gateway != null) return gateway.port;
  }
  return 8787;
}

int compareServices(ServiceObservation left, ServiceObservation right) {
  int rank(ServiceId id) => switch (id) {
    ServiceId.gateway => 0,
    ServiceId.hostAgent => 1,
    ServiceId.codexAppServer => 2,
  };
  return rank(left.serviceId).compareTo(rank(right.serviceId));
}

ServiceId defaultLogServiceId(List<ServiceObservation> services) {
  for (final service in services) {
    final presentation = ServiceStatusPresentation.forObservation(service);
    if (presentation.tone == ServiceStatusTone.red ||
        presentation.tone == ServiceStatusTone.yellow) {
      return service.serviceId;
    }
  }
  return services.any((service) => service.serviceId == ServiceId.gateway)
      ? ServiceId.gateway
      : services.firstOrNull?.serviceId ?? ServiceId.gateway;
}
