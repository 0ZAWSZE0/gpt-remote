import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

typedef SaveGatewayConfiguration = Future<void> Function(
  GatewayConfiguration configuration,
);
typedef SaveHostAgentConfiguration = Future<void> Function(
  HostAgentConfiguration configuration,
);
typedef SaveGlobalSettings = Future<void> Function(GlobalSettings settings);
typedef RollbackConfiguration = Future<void> Function(ServiceId serviceId);
typedef RunNetworkReadinessCheck = Future<void> Function();

final class ConfigurationWorkspace extends StatelessWidget {
  const ConfigurationWorkspace({
    super.key,
    required this.gatewayConfiguration,
    required this.hostAgentConfiguration,
    required this.globalSettings,
    required this.networkReadiness,
    required this.checkingNetwork,
    required this.networkError,
    required this.saving,
    required this.error,
    required this.onSaveGateway,
    required this.onSaveHostAgent,
    required this.onSaveGlobalSettings,
    required this.onRunNetworkReadiness,
    required this.onRollback,
    this.focusedServiceId,
    this.showGlobalSettings = true,
  });

  final ServiceConfigurationState? gatewayConfiguration;
  final ServiceConfigurationState? hostAgentConfiguration;
  final GlobalSettingsState? globalSettings;
  final NetworkReadinessState? networkReadiness;
  final bool checkingNetwork;
  final String? networkError;
  final bool saving;
  final String? error;
  final SaveGatewayConfiguration onSaveGateway;
  final SaveHostAgentConfiguration onSaveHostAgent;
  final SaveGlobalSettings onSaveGlobalSettings;
  final RunNetworkReadinessCheck onRunNetworkReadiness;
  final RollbackConfiguration onRollback;
  final ServiceId? focusedServiceId;
  final bool showGlobalSettings;

  @override
  Widget build(BuildContext context) {
    final showGateway =
        focusedServiceId == null || focusedServiceId == ServiceId.gateway;
    final showHostAgent =
        focusedServiceId == null || focusedServiceId == ServiceId.hostAgent;
    final showNetwork =
        focusedServiceId == null || focusedServiceId == ServiceId.gateway;
    final scope = switch (focusedServiceId) {
      ServiceId.gateway => 'Gateway',
      ServiceId.hostAgent => 'Host Agent',
      ServiceId.codexAppServer || null => null,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        Text(
          scope == null ? '配置与回滚' : '配置与回滚 · $scope',
          style: Theme.of(context).textTheme.headlineSmall,
        ),
        const SizedBox(height: 6),
        Text(
          '只允许固定字段。保存会创建 Pending Configuration；重新启动后才整体应用并更新 Last Known Good。',
          style: Theme.of(context).textTheme.bodyMedium
              ?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
        ),
        if (error case final message?) ...<Widget>[
          const SizedBox(height: 14),
          _ConfigurationError(message: message),
        ],
        const SizedBox(height: 16),
        if (showGateway) ...<Widget>[
          if (gatewayConfiguration case final configuration?)
            _GatewayConfigurationEditor(
              configuration: configuration,
              saving: saving,
              onSave: onSaveGateway,
              onRollback: onRollback,
            )
          else
            const _ConfigurationLoading(label: 'Gateway 配置加载中…'),
          const SizedBox(height: 14),
        ],
        if (showHostAgent) ...<Widget>[
          if (hostAgentConfiguration case final configuration?)
            _HostAgentConfigurationEditor(
              configuration: configuration,
              saving: saving,
              onSave: onSaveHostAgent,
              onRollback: onRollback,
            )
          else
            const _ConfigurationLoading(label: 'Host Agent 配置加载中…'),
          const SizedBox(height: 14),
        ],
        if (showGlobalSettings) ...<Widget>[
          if (globalSettings case final state?)
            _GlobalSettingsEditor(
              state: state,
              saving: saving,
              onSave: onSaveGlobalSettings,
            )
          else
            const _ConfigurationLoading(label: '全局设置加载中…'),
          const SizedBox(height: 14),
        ],
        if (showNetwork)
          NetworkReadinessPanel(
            state: networkReadiness,
            checking: checkingNetwork,
            error: networkError,
            lanAddress: globalSettings?.settings.lanAddress,
            onCheck: onRunNetworkReadiness,
          ),
      ],
    );
  }
}

final class _GatewayConfigurationEditor extends StatefulWidget {
  const _GatewayConfigurationEditor({
    required this.configuration,
    required this.saving,
    required this.onSave,
    required this.onRollback,
  });

  final ServiceConfigurationState configuration;
  final bool saving;
  final SaveGatewayConfiguration onSave;
  final RollbackConfiguration onRollback;

  @override
  State<_GatewayConfigurationEditor> createState() =>
      _GatewayConfigurationEditorState();
}

final class _GatewayConfigurationEditorState
    extends State<_GatewayConfigurationEditor> {
  final _formKey = GlobalKey<FormState>();
  final _port = TextEditingController();
  final _dataDirectory = TextEditingController();
  int? _loadedRevision;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant _GatewayConfigurationEditor oldWidget) {
    super.didUpdateWidget(oldWidget);
    final revision =
        widget.configuration.pending?.revisionId ??
        widget.configuration.active?.revisionId;
    if (_loadedRevision != revision) {
      _load();
    }
  }

  void _load() {
    final configuration =
        widget.configuration.pending?.gateway ??
        widget.configuration.active?.gateway;
    _loadedRevision =
        widget.configuration.pending?.revisionId ??
        widget.configuration.active?.revisionId;
    _port.text = configuration?.port.toString() ?? '';
    _dataDirectory.text = configuration?.dataDirectory ?? '';
  }

  @override
  void dispose() {
    _port.dispose();
    _dataDirectory.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return _ConfigurationCard(
      icon: Icons.dns_outlined,
      title: 'Gateway',
      serviceId: ServiceId.gateway,
      configuration: widget.configuration,
      saving: widget.saving,
      onRollback: widget.onRollback,
      formKey: _formKey,
      onSave: _save,
      fields: <Widget>[
        TextFormField(
          key: const Key('gateway-port'),
          controller: _port,
          keyboardType: TextInputType.number,
          decoration: const InputDecoration(
            labelText: '端口',
            helperText: '1-65535，仅允许固定 Gateway 端口',
            border: OutlineInputBorder(),
          ),
          validator: (value) {
            final port = int.tryParse(value ?? '');
            if (port == null || port < 1 || port > 65535) {
              return '端口必须是 1 到 65535。';
            }
            return null;
          },
        ),
        const SizedBox(height: 12),
        TextFormField(
          key: const Key('gateway-data-directory'),
          controller: _dataDirectory,
          decoration: const InputDecoration(
            labelText: '数据目录',
            helperText: '必须是绝对路径；不能使用相对路径或 ..',
            border: OutlineInputBorder(),
          ),
          validator: (value) {
            final path = value?.trim() ?? '';
            if (path.isEmpty) return '数据目录不能为空。';
            if (!_looksAbsoluteWindowsPath(path)) {
              return '数据目录必须是绝对路径。';
            }
            if (path.split(RegExp(r'[\\/]+')).contains('..')) {
              return '数据目录不能包含 ..。';
            }
            return null;
          },
        ),
      ],
    );
  }

  Future<void> _save() async {
    if (!_formKey.currentState!.validate()) return;
    final configuration =
        widget.configuration.pending ?? widget.configuration.active;
    final gateway = configuration?.gateway;
    if (gateway == null) return;
    await widget.onSave(
      GatewayConfiguration(
        port: int.parse(_port.text),
        dataDirectory: _dataDirectory.text.trim(),
      ),
    );
  }
}

final class _HostAgentConfigurationEditor extends StatefulWidget {
  const _HostAgentConfigurationEditor({
    required this.configuration,
    required this.saving,
    required this.onSave,
    required this.onRollback,
  });

  final ServiceConfigurationState configuration;
  final bool saving;
  final SaveHostAgentConfiguration onSave;
  final RollbackConfiguration onRollback;

  @override
  State<_HostAgentConfigurationEditor> createState() =>
      _HostAgentConfigurationEditorState();
}

final class _HostAgentConfigurationEditorState
    extends State<_HostAgentConfigurationEditor> {
  final _formKey = GlobalKey<FormState>();
  final _displayName = TextEditingController();
  final _codexPath = TextEditingController();
  int? _loadedRevision;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant _HostAgentConfigurationEditor oldWidget) {
    super.didUpdateWidget(oldWidget);
    final revision =
        widget.configuration.pending?.revisionId ??
        widget.configuration.active?.revisionId;
    if (_loadedRevision != revision) {
      _load();
    }
  }

  void _load() {
    final configuration =
        widget.configuration.pending?.hostAgent ??
        widget.configuration.active?.hostAgent;
    _loadedRevision =
        widget.configuration.pending?.revisionId ??
        widget.configuration.active?.revisionId;
    _displayName.text = configuration?.displayName ?? '';
    _codexPath.text = configuration?.codexCliPath ?? '';
  }

  @override
  void dispose() {
    _displayName.dispose();
    _codexPath.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return _ConfigurationCard(
      icon: Icons.smart_toy_outlined,
      title: 'Host Agent',
      serviceId: ServiceId.hostAgent,
      configuration: widget.configuration,
      saving: widget.saving,
      onRollback: widget.onRollback,
      formKey: _formKey,
      onSave: _save,
      fields: <Widget>[
        TextFormField(
          key: const Key('host-agent-display-name'),
          controller: _displayName,
          maxLength: 64,
          decoration: const InputDecoration(
            labelText: '显示名称',
            helperText: '用于 Host Agent 在 Gateway 中展示的名称',
            border: OutlineInputBorder(),
          ),
          validator: (value) {
            final name = value?.trim() ?? '';
            if (name.isEmpty) return '显示名称不能为空。';
            if (name != value) return '显示名称不能包含首尾空格。';
            if (name.runes.any((rune) => rune < 32)) {
              return '显示名称不能包含控制字符。';
            }
            return null;
          },
        ),
        const SizedBox(height: 8),
        TextFormField(
          key: const Key('host-agent-codex-path'),
          controller: _codexPath,
          decoration: const InputDecoration(
            labelText: 'Codex CLI 路径',
            helperText: '必须是绝对文件路径；Codex app-server 继承此值',
            border: OutlineInputBorder(),
          ),
          validator: (value) {
            final path = value?.trim() ?? '';
            if (path.isEmpty) return 'Codex CLI 路径不能为空。';
            if (!_looksAbsoluteWindowsPath(path)) {
              return 'Codex CLI 路径必须是绝对路径。';
            }
            if (path.split(RegExp(r'[\\/]+')).contains('..')) {
              return 'Codex CLI 路径不能包含 ..。';
            }
            return null;
          },
        ),
      ],
    );
  }

  Future<void> _save() async {
    if (!_formKey.currentState!.validate()) return;
    await widget.onSave(
      HostAgentConfiguration(
        displayName: _displayName.text.trim(),
        codexCliPath: _codexPath.text.trim(),
      ),
    );
  }
}

final class _GlobalSettingsEditor extends StatefulWidget {
  const _GlobalSettingsEditor({
    required this.state,
    required this.saving,
    required this.onSave,
  });

  final GlobalSettingsState state;
  final bool saving;
  final SaveGlobalSettings onSave;

  @override
  State<_GlobalSettingsEditor> createState() => _GlobalSettingsEditorState();
}

final class _GlobalSettingsEditorState extends State<_GlobalSettingsEditor> {
  final _formKey = GlobalKey<FormState>();
  final _healthInterval = TextEditingController();
  final _logRetention = TextEditingController();
  final _lanAddress = TextEditingController();
  bool _supervisorLoginStart = true;
  bool _operationsAppLoginStart = false;
  int? _loadedRevision;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void didUpdateWidget(covariant _GlobalSettingsEditor oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (_loadedRevision != widget.state.revision) _load();
  }

  void _load() {
    final settings = widget.state.settings;
    _loadedRevision = widget.state.revision;
    _healthInterval.text = settings.healthIntervalSeconds.toString();
    _logRetention.text = settings.logRetentionDays.toString();
    _lanAddress.text = settings.lanAddress ?? '';
    _supervisorLoginStart = settings.supervisorLoginStart;
    _operationsAppLoginStart = settings.operationsAppLoginStart;
  }

  @override
  void dispose() {
    _healthInterval.dispose();
    _logRetention.dispose();
    _lanAddress.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Card(
      elevation: 0,
      color: Theme.of(context).colorScheme.surfaceContainerLow,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(18),
        side: BorderSide(color: Theme.of(context).colorScheme.outlineVariant),
      ),
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Form(
          key: _formKey,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  const Icon(Icons.tune),
                  const SizedBox(width: 10),
                  Text('全局运行设置', style: Theme.of(context).textTheme.titleLarge),
                  const Spacer(),
                  Chip(label: Text('revision ${widget.state.revision}')),
                ],
              ),
              const SizedBox(height: 8),
              Text(
                '这些是热设置，不属于服务配置的 Pending / Last Known Good 指针。启动项只切换当前用户登录触发器；凭据不会保存，Network Readiness 只读。',
                style: Theme.of(context).textTheme.bodySmall?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
              ),
              const SizedBox(height: 16),
              Wrap(
                spacing: 12,
                runSpacing: 12,
                children: <Widget>[
                  SizedBox(
                    width: 220,
                    child: TextFormField(
                      key: const Key('health-interval-seconds'),
                      controller: _healthInterval,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: '健康探测间隔（秒）',
                        border: OutlineInputBorder(),
                      ),
                      validator: (value) {
                        final interval = int.tryParse(value ?? '');
                        if (interval == null || interval < 5 || interval > 60) {
                          return '健康间隔必须是 5 到 60 秒。';
                        }
                        return null;
                      },
                    ),
                  ),
                  SizedBox(
                    width: 220,
                    child: TextFormField(
                      key: const Key('log-retention-days'),
                      controller: _logRetention,
                      keyboardType: TextInputType.number,
                      decoration: const InputDecoration(
                        labelText: '日志保留（天）',
                        border: OutlineInputBorder(),
                      ),
                      validator: (value) {
                        final days = int.tryParse(value ?? '');
                        if (days == null || days < 1 || days > 7) {
                          return '日志保留必须是 1 到 7 天。';
                        }
                        return null;
                      },
                    ),
                  ),
                  SizedBox(
                    width: 260,
                    child: TextFormField(
                      key: const Key('lan-address'),
                      controller: _lanAddress,
                      decoration: const InputDecoration(
                        labelText: 'RFC1918 LAN 地址（可留空）',
                        helperText: '例如 192.168.1.20；不接受公网地址',
                        border: OutlineInputBorder(),
                      ),
                      validator: _validateLanAddress,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              CheckboxListTile(
                key: const Key('supervisor-login-start'),
                value: _supervisorLoginStart,
                onChanged: (value) {
                  setState(() => _supervisorLoginStart = value ?? false);
                },
                contentPadding: EdgeInsets.zero,
                title: const Text('Supervisor 登录后自动启动'),
                subtitle: const Text('切换固定当前用户任务的登录触发器；不会保存 Windows 密码。'),
              ),
              CheckboxListTile(
                key: const Key('operations-app-login-start'),
                value: _operationsAppLoginStart,
                onChanged: (value) {
                  setState(() => _operationsAppLoginStart = value ?? false);
                },
                contentPadding: EdgeInsets.zero,
                title: const Text('Operations App 登录后启动（可选）'),
                subtitle: const Text('默认关闭；启用时同样只切换登录触发器。'),
              ),
              const SizedBox(height: 8),
              _SettingsEffects(effects: widget.state.effects),
              const SizedBox(height: 10),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton.icon(
                  key: const Key('save-global-settings'),
                  onPressed: widget.saving ? null : _save,
                  icon: const Icon(Icons.save_outlined),
                  label: const Text('保存全局设置'),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Future<void> _save() async {
    if (!_formKey.currentState!.validate()) return;
    final lanAddress = _lanAddress.text.trim();
    await widget.onSave(
      GlobalSettings(
        healthIntervalSeconds: int.parse(_healthInterval.text),
        logRetentionDays: int.parse(_logRetention.text),
        lanAddress: lanAddress.isEmpty ? null : lanAddress,
        supervisorLoginStart: _supervisorLoginStart,
        operationsAppLoginStart: _operationsAppLoginStart,
      ),
    );
  }
}

String? _validateLanAddress(String? value) {
  final text = value?.trim() ?? '';
  if (text.isEmpty) return null;
  final address = InternetAddress.tryParse(text);
  if (address == null || address.type != InternetAddressType.IPv4) {
    return 'LAN 地址必须是 RFC1918 私有 IPv4 地址。';
  }
  final bytes = address.rawAddress;
  final isPrivate =
      bytes[0] == 10 ||
      (bytes[0] == 172 && bytes[1] >= 16 && bytes[1] <= 31) ||
      (bytes[0] == 192 && bytes[1] == 168);
  return isPrivate ? null : 'LAN 地址必须是 RFC1918 私有 IPv4 地址。';
}

final class _SettingsEffects extends StatelessWidget {
  const _SettingsEffects({required this.effects});

  final GlobalSettingsEffects effects;

  @override
  Widget build(BuildContext context) {
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(14),
      ),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text('设置效果', style: Theme.of(context).textTheme.titleSmall),
            const SizedBox(height: 10),
            Wrap(
              spacing: 10,
              runSpacing: 10,
              children: <Widget>[
                _EffectBadge(
                  label: '健康间隔',
                  status: effects.healthInterval.status,
                  detail: effects.healthInterval.message,
                ),
                _EffectBadge(
                  label: '日志保留',
                  status: effects.logRetention.status,
                  detail: effects.logRetention.message,
                ),
                _EffectBadge(
                  label: 'Supervisor 启动',
                  status: effects.supervisorLoginStart.status,
                  detail:
                      '请求 ${effects.supervisorLoginStart.requested ? '启用' : '禁用'}'
                      '；观察 ${effects.supervisorLoginStart.observed == null
                          ? '未知'
                          : effects.supervisorLoginStart.observed!
                          ? '启用'
                          : '禁用'}。'
                      '${effects.supervisorLoginStart.message}',
                ),
                _EffectBadge(
                  label: 'App 启动',
                  status: effects.operationsAppLoginStart.status,
                  detail:
                      '请求 ${effects.operationsAppLoginStart.requested ? '启用' : '禁用'}'
                      '；观察 ${effects.operationsAppLoginStart.observed == null
                          ? '未知'
                          : effects.operationsAppLoginStart.observed!
                          ? '启用'
                          : '禁用'}。'
                      '${effects.operationsAppLoginStart.message}',
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

final class _EffectBadge extends StatelessWidget {
  const _EffectBadge({
    required this.label,
    required this.status,
    required this.detail,
  });

  final String label;
  final SettingEffectStatus status;
  final String detail;

  @override
  Widget build(BuildContext context) {
    final color = switch (status) {
      SettingEffectStatus.applied => Colors.green.shade700,
      SettingEffectStatus.failed => Theme.of(context).colorScheme.error,
      SettingEffectStatus.unsupported => Theme.of(context).colorScheme.tertiary,
    };
    final icon = switch (status) {
      SettingEffectStatus.applied => Icons.check_circle_outline,
      SettingEffectStatus.failed => Icons.error_outline,
      SettingEffectStatus.unsupported => Icons.info_outline,
    };
    final labelText = switch (status) {
      SettingEffectStatus.applied => '已应用',
      SettingEffectStatus.failed => '失败',
      SettingEffectStatus.unsupported => '未生效',
    };
    return SizedBox(
      width: 250,
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: <Widget>[
          Icon(icon, size: 18, color: color),
          const SizedBox(width: 7),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Text(
                  '$label · $labelText',
                  style: Theme.of(context).textTheme.labelLarge
                      ?.copyWith(color: color, fontWeight: FontWeight.w700),
                ),
                const SizedBox(height: 2),
                Text(detail, style: Theme.of(context).textTheme.bodySmall),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

final class NetworkReadinessPanel extends StatelessWidget {
  const NetworkReadinessPanel({
    super.key,
    required this.state,
    required this.checking,
    required this.error,
    required this.lanAddress,
    required this.onCheck,
  });

  final NetworkReadinessState? state;
  final bool checking;
  final String? error;
  final String? lanAddress;
  final RunNetworkReadinessCheck onCheck;

  @override
  Widget build(BuildContext context) {
    final report = state?.result;
    final addressConfigured = lanAddress != null && lanAddress!.isNotEmpty;
    return Card(
      elevation: 0,
      color: Theme.of(context).colorScheme.surfaceContainerLow,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(18),
        side: BorderSide(color: Theme.of(context).colorScheme.outlineVariant),
      ),
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                const Icon(Icons.lan_outlined),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        'Network Readiness（只读）',
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                      const SizedBox(height: 3),
                      Text(
                        '使用已保存的明确 LAN 地址执行现有预检；不猜测网卡，不修改防火墙，不自动提权。',
                        style: Theme.of(context).textTheme.bodySmall?.copyWith(
                          color: Theme.of(context).colorScheme.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 12),
                FilledButton.tonalIcon(
                  key: const Key('run-network-readiness'),
                  onPressed: addressConfigured && !checking ? onCheck : null,
                  icon: checking
                      ? const SizedBox.square(
                          dimension: 16,
                          child: CircularProgressIndicator(strokeWidth: 2),
                        )
                      : const Icon(Icons.play_arrow_outlined),
                  label: Text(checking ? '检查中…' : '运行检查'),
                ),
              ],
            ),
            if (!addressConfigured) ...<Widget>[
              const SizedBox(height: 12),
              Text(
                '先在全局设置中填写并保存一个明确的 RFC1918 LAN 地址。',
                style: TextStyle(color: Theme.of(context).colorScheme.tertiary),
              ),
            ],
            if (error case final message?) ...<Widget>[
              const SizedBox(height: 12),
              _ConfigurationError(message: message),
            ],
            if (state?.stale == true) ...<Widget>[
              const SizedBox(height: 12),
              Text(
                '输入已变化：当前 LAN 地址或 Gateway 端口与最近结果不同。请重新运行检查。',
                style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: Theme.of(context).colorScheme.tertiary,
                  fontWeight: FontWeight.w600,
                ),
              ),
            ],
            if (report == null) ...<Widget>[
              const SizedBox(height: 12),
              Text(
                '尚无 Network Readiness 结果。',
                style: Theme.of(context).textTheme.bodyMedium?.copyWith(
                  color: Theme.of(context).colorScheme.onSurfaceVariant,
                ),
              ),
            ] else ...<Widget>[
              const SizedBox(height: 14),
              _NetworkOverallBanner(report: report),
              const SizedBox(height: 12),
              for (final check in report.checks) ...<Widget>[
                _NetworkCheckTile(check: check),
                const SizedBox(height: 8),
              ],
            ],
          ],
        ),
      ),
    );
  }
}

final class _NetworkOverallBanner extends StatelessWidget {
  const _NetworkOverallBanner({required this.report});

  final NetworkReadinessReport report;

  @override
  Widget build(BuildContext context) {
    final label = switch (report.overall) {
      NetworkReadinessOverall.pass => 'PASS',
      NetworkReadinessOverall.partial => 'PARTIAL EVIDENCE',
      NetworkReadinessOverall.insufficientPrivileges =>
        'INSUFFICIENT_PRIVILEGES',
      NetworkReadinessOverall.fail => 'FAIL',
    };
    final color = _networkOverallColor(context, report.overall);
    final icon = switch (report.overall) {
      NetworkReadinessOverall.pass => Icons.verified_outlined,
      NetworkReadinessOverall.partial => Icons.incomplete_circle_outlined,
      NetworkReadinessOverall.insufficientPrivileges =>
        Icons.admin_panel_settings_outlined,
      NetworkReadinessOverall.fail => Icons.cancel_outlined,
    };
    return DecoratedBox(
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.10),
        border: Border.all(color: color),
        borderRadius: BorderRadius.circular(14),
      ),
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Row(
          children: <Widget>[
            Icon(icon, color: color),
            const SizedBox(width: 10),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: <Widget>[
                  Text(
                    label,
                    style: Theme.of(context).textTheme.titleMedium
                        ?.copyWith(color: color, fontWeight: FontWeight.w800),
                  ),
                  const SizedBox(height: 3),
                  Text(
                    '检查时间 ${report.checkedAt} · 权限 '
                    '${report.privilege == NetworkReadinessPrivilege.elevated ? 'elevated' : 'standard'}',
                    style: Theme.of(context).textTheme.bodySmall,
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

final class _NetworkCheckTile extends StatelessWidget {
  const _NetworkCheckTile({required this.check});

  final NetworkReadinessCheck check;

  @override
  Widget build(BuildContext context) {
    final color = _networkCheckColor(context, check.status);
    final label = switch (check.status) {
      NetworkReadinessCheckStatus.pass => 'PASS',
      NetworkReadinessCheckStatus.partial => 'PARTIAL',
      NetworkReadinessCheckStatus.insufficientPrivileges =>
        'INSUFFICIENT_PRIVILEGES',
      NetworkReadinessCheckStatus.fail => 'FAIL',
    };
    return DecoratedBox(
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.surface,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: Theme.of(context).colorScheme.outlineVariant),
      ),
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Container(
                  width: 9,
                  height: 9,
                  margin: const EdgeInsets.only(top: 5),
                  decoration: BoxDecoration(
                    color: color,
                    shape: BoxShape.circle,
                  ),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    '${check.id} · $label',
                    style: Theme.of(context).textTheme.labelLarge
                        ?.copyWith(color: color, fontWeight: FontWeight.w700),
                  ),
                ),
                if (check.failureCategory case final category?)
                  Text(
                    category.wireValue,
                    style: Theme.of(context).textTheme.labelSmall
                        ?.copyWith(color: color),
                  ),
              ],
            ),
            const SizedBox(height: 5),
            Text(check.summary),
            for (final action in check.nextActions) ...<Widget>[
              const SizedBox(height: 8),
              Text(
                'Next: ${action.text}',
                style: Theme.of(context).textTheme.bodySmall
                    ?.copyWith(fontWeight: FontWeight.w600),
              ),
              if (action.command case final command?) ...<Widget>[
                const SizedBox(height: 4),
                SelectableText(
                  command,
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(fontFamily: 'NotoSansSC'),
                ),
              ],
              if (action.requiresElevation)
                Text(
                  '需要手动在管理员 PowerShell 中执行；应用不会自动提权。',
                  style: Theme.of(context).textTheme.bodySmall
                      ?.copyWith(color: Theme.of(context).colorScheme.tertiary),
                ),
            ],
          ],
        ),
      ),
    );
  }
}

Color _networkOverallColor(
  BuildContext context,
  NetworkReadinessOverall overall,
) {
  return switch (overall) {
    NetworkReadinessOverall.pass => Colors.green.shade700,
    NetworkReadinessOverall.partial => Colors.orange.shade800,
    NetworkReadinessOverall.insufficientPrivileges => Colors.orange.shade900,
    NetworkReadinessOverall.fail => Theme.of(context).colorScheme.error,
  };
}

Color _networkCheckColor(
  BuildContext context,
  NetworkReadinessCheckStatus status,
) {
  return switch (status) {
    NetworkReadinessCheckStatus.pass => Colors.green.shade700,
    NetworkReadinessCheckStatus.partial => Colors.orange.shade800,
    NetworkReadinessCheckStatus.insufficientPrivileges =>
      Colors.orange.shade900,
    NetworkReadinessCheckStatus.fail => Theme.of(context).colorScheme.error,
  };
}

final class _ConfigurationCard extends StatelessWidget {
  const _ConfigurationCard({
    required this.icon,
    required this.title,
    required this.serviceId,
    required this.configuration,
    required this.saving,
    required this.onRollback,
    required this.formKey,
    required this.onSave,
    required this.fields,
  });

  final IconData icon;
  final String title;
  final ServiceId serviceId;
  final ServiceConfigurationState configuration;
  final bool saving;
  final RollbackConfiguration onRollback;
  final GlobalKey<FormState> formKey;
  final Future<void> Function() onSave;
  final List<Widget> fields;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final wire = serviceId.wireValue;
    return Card(
      elevation: 0,
      color: scheme.surfaceContainerLow,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(18),
        side: BorderSide(color: scheme.outlineVariant),
      ),
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Form(
          key: formKey,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  Icon(icon),
                  const SizedBox(width: 10),
                  Text(title, style: Theme.of(context).textTheme.titleLarge),
                  const Spacer(),
                  if (configuration.restartRequired)
                    Chip(
                      key: Key('restart-required-$wire'),
                      avatar: const Icon(Icons.restart_alt, size: 16),
                      label: const Text('重启后生效'),
                    ),
                ],
              ),
              const SizedBox(height: 14),
              Wrap(
                spacing: 10,
                runSpacing: 10,
                children: <Widget>[
                  _RevisionBadge(
                    key: Key('configuration-applied-$wire'),
                    label: '已应用',
                    revision: configuration.applied,
                    color: scheme.primary,
                  ),
                  _RevisionBadge(
                    key: Key('configuration-pending-$wire'),
                    label: 'Pending',
                    revision: configuration.pending,
                    color: scheme.tertiary,
                  ),
                  _RevisionBadge(
                    key: Key('configuration-lkg-$wire'),
                    label: 'Last Known Good',
                    revision: configuration.lastKnownGood,
                    color: scheme.secondary,
                  ),
                ],
              ),
              if (configuration.failedAttempt case final attempt?) ...<Widget>[
                const SizedBox(height: 12),
                Container(
                  key: Key('configuration-failed-attempt-$wire'),
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: scheme.errorContainer.withValues(alpha: 0.65),
                    borderRadius: BorderRadius.circular(12),
                  ),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Icon(Icons.error_outline, color: scheme.onErrorContainer),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: <Widget>[
                            Text(
                              attempt.status ==
                                      ConfigurationAttemptStatus.failed
                                  ? '失败尝试 revision ${attempt.revisionId}'
                                  : '最近尝试 revision ${attempt.revisionId}：${attempt.status.wireValue}',
                              style: TextStyle(
                                color: scheme.onErrorContainer,
                                fontWeight: FontWeight.w600,
                              ),
                            ),
                            const SizedBox(height: 3),
                            Text(
                              attempt.failureCategory?.wireValue ??
                                  attempt.message,
                              style: TextStyle(color: scheme.onErrorContainer),
                            ),
                          ],
                        ),
                      ),
                      if (configuration.rollbackAvailable)
                        OutlinedButton.icon(
                          key: Key('rollback-$wire'),
                          onPressed: saving
                              ? null
                              : () => _confirmRollback(context),
                          icon: const Icon(Icons.undo),
                          label: const Text('回滚并重启'),
                        ),
                    ],
                  ),
                ),
              ],
              const SizedBox(height: 16),
              ...fields,
              const SizedBox(height: 14),
              Align(
                alignment: Alignment.centerRight,
                child: FilledButton.icon(
                  key: Key('save-$wire-configuration'),
                  onPressed: saving ? null : onSave,
                  icon: const Icon(Icons.save_outlined),
                  label: const Text('保存为 Pending Configuration'),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Future<void> _confirmRollback(BuildContext context) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('回滚并重启 $title？'),
        content: const Text(
          '将使用 Last Known Good Configuration 重新启动。失败的健康尝试不会自动回滚；此操作需要你明确确认。',
        ),
        actions: <Widget>[
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('取消'),
          ),
          FilledButton(
            key: const Key('confirm-configuration-rollback'),
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('确认回滚并重启'),
          ),
        ],
      ),
    );
    if (confirmed == true && context.mounted) {
      await onRollback(serviceId);
    }
  }
}

final class _RevisionBadge extends StatelessWidget {
  const _RevisionBadge({
    super.key,
    required this.label,
    required this.revision,
    required this.color,
  });

  final String label;
  final ConfigurationRevision? revision;
  final Color color;

  @override
  Widget build(BuildContext context) {
    final gateway = revision?.gateway;
    final hostAgent = revision?.hostAgent;
    final detail = gateway != null
        ? 'r${revision!.revisionId} · ${gateway.port}'
        : hostAgent != null
        ? 'r${revision!.revisionId} · ${hostAgent.displayName}'
        : '无';
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
      decoration: BoxDecoration(
        color: color.withValues(alpha: 0.1),
        border: Border.all(color: color.withValues(alpha: 0.35)),
        borderRadius: BorderRadius.circular(12),
      ),
      child: Text('$label：$detail'),
    );
  }
}

final class _ConfigurationError extends StatelessWidget {
  const _ConfigurationError({required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      key: const Key('configuration-error'),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: scheme.errorContainer,
        borderRadius: BorderRadius.circular(12),
      ),
      child: Text(message, style: TextStyle(color: scheme.onErrorContainer)),
    );
  }
}

final class _ConfigurationLoading extends StatelessWidget {
  const _ConfigurationLoading({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    return Card(
      elevation: 0,
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Row(
          children: <Widget>[
            const SizedBox(
              width: 18,
              height: 18,
              child: CircularProgressIndicator(strokeWidth: 2),
            ),
            const SizedBox(width: 12),
            Text(label),
          ],
        ),
      ),
    );
  }
}

bool _looksAbsoluteWindowsPath(String path) {
  if (RegExp(r'^[A-Za-z]:[\\/]').hasMatch(path)) return true;
  return path.startsWith(r'\\');
}
