import 'dart:io';
import 'dart:math';

import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:operations_protocol/operations_protocol.dart';

import '../../theme/app_theme.dart';

typedef SaveGatewayConfiguration = Future<void> Function(
  GatewayConfiguration configuration,
);
typedef SaveHostAgentConfiguration = Future<void> Function(
  HostAgentConfiguration configuration,
);
typedef SaveGlobalSettings = Future<void> Function(GlobalSettings settings);
typedef SaveGatewayPassword = Future<void> Function({
  required String newPassword,
});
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
    required this.saving,
    required this.onSaveGateway,
    required this.onSaveHostAgent,
    required this.onSaveGlobalSettings,
    required this.onRunNetworkReadiness,
    required this.onRollback,
    this.focusedServiceId,
    this.showServiceConfiguration = true,
    this.showGlobalSettings = true,
    this.showNetworkReadiness = true,
    this.showHeader = true,
  });

  final ServiceConfigurationState? gatewayConfiguration;
  final ServiceConfigurationState? hostAgentConfiguration;
  final GlobalSettingsState? globalSettings;
  final NetworkReadinessState? networkReadiness;
  final bool checkingNetwork;
  final bool saving;
  final SaveGatewayConfiguration onSaveGateway;
  final SaveHostAgentConfiguration onSaveHostAgent;
  final SaveGlobalSettings onSaveGlobalSettings;
  final RunNetworkReadinessCheck onRunNetworkReadiness;
  final RollbackConfiguration onRollback;
  final ServiceId? focusedServiceId;
  final bool showServiceConfiguration;
  final bool showGlobalSettings;
  final bool showNetworkReadiness;
  final bool showHeader;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final showGateway =
        showServiceConfiguration &&
        (focusedServiceId == null || focusedServiceId == ServiceId.gateway);
    final showHostAgent =
        showServiceConfiguration &&
        (focusedServiceId == null || focusedServiceId == ServiceId.hostAgent);
    final showNetwork =
        showNetworkReadiness &&
        (focusedServiceId == null || focusedServiceId == ServiceId.gateway);
    final scope = switch (focusedServiceId) {
      ServiceId.gateway => '网关',
      ServiceId.hostAgent => '本机助手',
      ServiceId.codexAppServer || null => null,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        if (showHeader) ...<Widget>[
          Text(
            scope == null ? '配置与回滚' : '配置与回滚 · $scope',
            style: theme.typography.display.sm.copyWith(
              color: theme.colors.foreground,
              fontWeight: FontWeight.w600,
            ),
          ),
          const SizedBox(height: 6),
          Text(
            '只允许固定字段。保存会创建 Pending Configuration；重新启动后才整体应用并更新 Last Known Good。',
            style: theme.typography.body.md.copyWith(
              color: theme.colors.mutedForeground,
            ),
          ),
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
            const _ConfigurationLoading(label: '网关配置加载中…'),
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
            const _ConfigurationLoading(label: '本机助手配置加载中…'),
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
      icon: FLucideIcons.server,
      title: '网关',
      serviceId: ServiceId.gateway,
      configuration: widget.configuration,
      saving: widget.saving,
      onRollback: widget.onRollback,
      formKey: _formKey,
      onSave: _save,
      fields: <Widget>[
        FTextFormField(
          key: const Key('gateway-port'),
          control: FTextFieldControl.managed(controller: _port),
          keyboardType: TextInputType.number,
          label: const Text('端口'),
          description: const Text('1-65535，仅允许固定网关端口'),
          validator: (value) {
            final port = int.tryParse(value ?? '');
            if (port == null || port < 1 || port > 65535) {
              return '端口必须是 1 到 65535。';
            }
            return null;
          },
        ),
        const SizedBox(height: 12),
        FTextFormField(
          key: const Key('gateway-data-directory'),
          control: FTextFieldControl.managed(controller: _dataDirectory),
          label: const Text('数据目录'),
          description: const Text('必须是绝对路径；不能使用相对路径或 ..'),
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
      icon: FLucideIcons.bot,
      title: '本机助手',
      serviceId: ServiceId.hostAgent,
      configuration: widget.configuration,
      saving: widget.saving,
      onRollback: widget.onRollback,
      formKey: _formKey,
      onSave: _save,
      fields: <Widget>[
        FTextFormField(
          key: const Key('host-agent-display-name'),
          control: FTextFieldControl.managed(controller: _displayName),
          maxLength: 64,
          label: const Text('显示名称'),
          description: const Text('用于本机助手在网关中展示的名称'),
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
        const SizedBox(height: 12),
        FTextFormField(
          key: const Key('host-agent-codex-path'),
          control: FTextFieldControl.managed(controller: _codexPath),
          label: const Text('Codex CLI 路径'),
          description: const Text('必须是绝对文件路径；Codex 引擎继承此值'),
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
    final theme = FTheme.of(context);
    final colors = theme.colors;
    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Form(
          key: _formKey,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  Icon(
                    FLucideIcons.slidersHorizontal,
                    size: 20,
                    color: colors.foreground,
                  ),
                  const SizedBox(width: 10),
                  Text(
                    '全局运行设置',
                    style: theme.typography.display.sm.copyWith(
                      color: colors.foreground,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  const Spacer(),
                  FBadge(
                    variant: FBadgeVariant.secondary,
                    child: Text('revision ${widget.state.revision}'),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              Text(
                '这些是热设置，不属于服务配置的 Pending / Last Known Good 指针。启动项只切换当前用户登录触发器；凭据不会保存，Network Readiness 只读。',
                style: theme.typography.body.sm.copyWith(
                  color: colors.mutedForeground,
                ),
              ),
              const SizedBox(height: 16),
              Wrap(
                spacing: 12,
                runSpacing: 12,
                children: <Widget>[
                  SizedBox(
                    width: 220,
                    child: FTextFormField(
                      key: const Key('health-interval-seconds'),
                      control: FTextFieldControl.managed(
                        controller: _healthInterval,
                      ),
                      keyboardType: TextInputType.number,
                      label: const Text('健康探测间隔（秒）'),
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
                    child: FTextFormField(
                      key: const Key('log-retention-days'),
                      control: FTextFieldControl.managed(
                        controller: _logRetention,
                      ),
                      keyboardType: TextInputType.number,
                      label: const Text('日志保留（天）'),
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
                    child: FTextFormField(
                      key: const Key('lan-address'),
                      control: FTextFieldControl.managed(
                        controller: _lanAddress,
                      ),
                      label: const Text('RFC1918 LAN 地址（可留空）'),
                      description: const Text('例如 192.168.1.20；不接受公网地址'),
                      validator: _validateLanAddress,
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 14),
              FCheckbox(
                key: const Key('operations-app-login-start'),
                value: _operationsAppLoginStart,
                onChange: (value) {
                  setState(() => _operationsAppLoginStart = value);
                },
                label: const Text('Operations App 登录后启动（可选）'),
                description: const Text('默认关闭；启用时同样只切换登录触发器。'),
              ),
              const SizedBox(height: 14),
              _SettingsEffects(effects: widget.state.effects),
              const SizedBox(height: 14),
              Align(
                alignment: Alignment.centerRight,
                child: FButton(
                  key: const Key('save-global-settings'),
                  mainAxisSize: MainAxisSize.min,
                  onPress: widget.saving ? null : _save,
                  prefix: const Icon(FLucideIcons.save),
                  child: const Text('保存全局设置'),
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
    final theme = FTheme.of(context);
    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text(
              '设置效果',
              style: theme.typography.body.sm.copyWith(
                color: theme.colors.foreground,
                fontWeight: FontWeight.w600,
              ),
            ),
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

final class GatewayPasswordCard extends StatefulWidget {
  const GatewayPasswordCard({
    super.key,
    required this.state,
    required this.saving,
    required this.onSave,
  });

  final GatewayPasswordStatus state;
  final bool saving;
  final SaveGatewayPassword onSave;

  @override
  State<GatewayPasswordCard> createState() => _GatewayPasswordCardState();
}

String generateStrongPassword({Random? random}) {
  const upper = 'ABCDEFGHJKLMNPQRSTUVWXYZ';
  const lower = 'abcdefghijkmnopqrstuvwxyz';
  const digits = '23456789';
  const symbols = '!@#%^&*()-_=+?';
  const all = '$upper$lower$digits$symbols';
  const length = 24;
  final source = random ?? Random.secure();
  String pick(String values) => values[source.nextInt(values.length)];
  final characters = <String>[
    pick(upper),
    pick(lower),
    pick(digits),
    pick(symbols),
  ];
  while (characters.length < length) {
    characters.add(pick(all));
  }
  characters.shuffle(source);
  return characters.join();
}

final class _GatewayPasswordCardState extends State<GatewayPasswordCard> {
  final _formKey = GlobalKey<FormState>();
  final _newPassword = TextEditingController();
  bool _revealNew = false;
  bool _generatedInitialPassword = false;

  @override
  void initState() {
    super.initState();
    _generateInitialPasswordIfNeeded();
  }

  @override
  void didUpdateWidget(covariant GatewayPasswordCard oldWidget) {
    super.didUpdateWidget(oldWidget);
    _generateInitialPasswordIfNeeded();
  }

  void _generateInitialPasswordIfNeeded() {
    if (_generatedInitialPassword || _newPassword.text.isNotEmpty) {
      return;
    }
    if (widget.state.password case final password?) {
      _newPassword.text = password;
      _generatedInitialPassword = true;
      return;
    }
    _newPassword.text = generateStrongPassword();
    _generatedInitialPassword = true;
  }

  @override
  void dispose() {
    _newPassword.dispose();
    super.dispose();
  }

  Future<void> _save() async {
    if (!_formKey.currentState!.validate()) return;
    await widget.onSave(newPassword: _newPassword.text);
  }

  void _resetPassword() {
    final password = generateStrongPassword();
    setState(() {
      _newPassword.value = TextEditingValue(
        text: password,
        selection: TextSelection.collapsed(offset: password.length),
      );
    });
    _formKey.currentState?.validate();
  }

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FCard(
      key: const Key('gateway-password-card'),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        child: Form(
          key: _formKey,
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.center,
            children: <Widget>[
              Icon(
                FLucideIcons.lock,
                size: 18,
                color: theme.colors.mutedForeground,
              ),
              const SizedBox(width: 8),
              Text(
                '网页密码',
                style: theme.typography.body.md.copyWith(
                  color: theme.colors.foreground,
                  fontWeight: FontWeight.w700,
                ),
              ),
              const SizedBox(width: 14),
              Expanded(
                child: FTextFormField(
                  key: const Key('gateway-new-password'),
                  control: FTextFieldControl.managed(controller: _newPassword),
                  obscureText: !_revealNew,
                  enableSuggestions: false,
                  autocorrect: false,
                  autofillHints: const <String>[AutofillHints.newPassword],
                  hint: '输入密码',
                  suffixBuilder: (context, style, states) => FButton.icon(
                    key: const Key('toggle-gateway-password-visibility'),
                    variant: FButtonVariant.ghost,
                    onPress: () {
                      setState(() => _revealNew = !_revealNew);
                    },
                    child: Icon(
                      _revealNew ? FLucideIcons.eyeOff : FLucideIcons.eye,
                      size: 18,
                    ),
                  ),
                  validator: (value) {
                    if (value == null || value.isEmpty) {
                      return '请输入密码。';
                    }
                    if (value.length < 8) {
                      return '密码至少需要 8 个字符。';
                    }
                    if (value.length > 256) {
                      return '密码不能超过 256 个字符。';
                    }
                    return null;
                  },
                ),
              ),
              const SizedBox(width: 10),
              FButton(
                key: const Key('reset-gateway-password'),
                variant: FButtonVariant.outline,
                mainAxisSize: MainAxisSize.min,
                onPress: widget.saving ? null : _resetPassword,
                child: const Text('重置密码'),
              ),
              const SizedBox(width: 8),
              FButton(
                key: const Key('save-gateway-password'),
                mainAxisSize: MainAxisSize.min,
                onPress: widget.saving ? null : _save,
                child: Text(widget.saving ? '保存中…' : '保存'),
              ),
            ],
          ),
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
    final theme = FTheme.of(context);
    final statusColors = theme.statusColors;
    final color = switch (status) {
      SettingEffectStatus.applied => statusColors.running,
      SettingEffectStatus.failed => statusColors.stopped,
      SettingEffectStatus.unsupported => statusColors.degraded,
    };
    final icon = switch (status) {
      SettingEffectStatus.applied => FLucideIcons.circleCheck,
      SettingEffectStatus.failed => FLucideIcons.circleAlert,
      SettingEffectStatus.unsupported => FLucideIcons.info,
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
                  style: theme.typography.body.sm.copyWith(
                    color: color,
                    fontWeight: FontWeight.w700,
                  ),
                ),
                const SizedBox(height: 2),
                Text(
                  detail,
                  style: theme.typography.body.xs.copyWith(
                    color: theme.colors.mutedForeground,
                  ),
                ),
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
    required this.lanAddress,
    required this.onCheck,
  });

  final NetworkReadinessState? state;
  final bool checking;
  final String? lanAddress;
  final RunNetworkReadinessCheck onCheck;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final report = state?.result;
    final addressConfigured = lanAddress != null && lanAddress!.isNotEmpty;
    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Row(
              children: <Widget>[
                Icon(FLucideIcons.network, size: 20, color: colors.foreground),
                const SizedBox(width: 10),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        'Network Readiness（只读）',
                        style: theme.typography.display.sm.copyWith(
                          color: colors.foreground,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                      const SizedBox(height: 3),
                      Text(
                        '使用已保存的明确 LAN 地址执行现有预检；不猜测网卡，不修改防火墙，不自动提权。',
                        style: theme.typography.body.sm.copyWith(
                          color: colors.mutedForeground,
                        ),
                      ),
                    ],
                  ),
                ),
                const SizedBox(width: 12),
                FButton(
                  key: const Key('run-network-readiness'),
                  variant: FButtonVariant.secondary,
                  mainAxisSize: MainAxisSize.min,
                  onPress: addressConfigured && !checking ? onCheck : null,
                  prefix: checking
                      ? const FCircularProgress(
                          size: FCircularProgressSizeVariant.sm,
                        )
                      : const Icon(FLucideIcons.play),
                  child: Text(checking ? '检查中…' : '运行检查'),
                ),
              ],
            ),
            if (!addressConfigured) ...<Widget>[
              const SizedBox(height: 12),
              FAlert(
                icon: const Icon(FLucideIcons.info),
                title: const Text('先在全局设置中填写并保存一个明确的 RFC1918 LAN 地址。'),
              ),
            ],
            if (state?.stale == true) ...<Widget>[
              const SizedBox(height: 12),
              FAlert(
                icon: Icon(
                  FLucideIcons.triangleAlert,
                  color: theme.statusColors.degraded,
                ),
                title: const Text('输入已变化：当前 LAN 地址或网关端口与最近结果不同。请重新运行检查。'),
              ),
            ],
            if (report == null) ...<Widget>[
              const SizedBox(height: 12),
              Text(
                '尚无 Network Readiness 结果。',
                style: theme.typography.body.md.copyWith(
                  color: colors.mutedForeground,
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
    final theme = FTheme.of(context);
    final label = switch (report.overall) {
      NetworkReadinessOverall.pass => 'PASS',
      NetworkReadinessOverall.partial => 'PARTIAL EVIDENCE',
      NetworkReadinessOverall.insufficientPrivileges =>
        'INSUFFICIENT_PRIVILEGES',
      NetworkReadinessOverall.fail => 'FAIL',
    };
    final color = _networkOverallColor(context, report.overall);
    final icon = switch (report.overall) {
      NetworkReadinessOverall.pass => FLucideIcons.shieldCheck,
      NetworkReadinessOverall.partial => FLucideIcons.circleDashed,
      NetworkReadinessOverall.insufficientPrivileges =>
        FLucideIcons.shieldAlert,
      NetworkReadinessOverall.fail => FLucideIcons.circleX,
    };
    return FAlert(
      variant: report.overall == NetworkReadinessOverall.fail
          ? FAlertVariant.destructive
          : FAlertVariant.primary,
      icon: Icon(icon, color: color),
      title: Text(
        label,
        style: theme.typography.body.md.copyWith(
          color: color,
          fontWeight: FontWeight.w800,
        ),
      ),
      subtitle: Text(
        '检查时间 ${report.checkedAt} · 权限 '
        '${report.privilege == NetworkReadinessPrivilege.elevated ? 'elevated' : 'standard'}',
      ),
    );
  }
}

final class _NetworkCheckTile extends StatelessWidget {
  const _NetworkCheckTile({required this.check});

  final NetworkReadinessCheck check;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final color = _networkCheckColor(context, check.status);
    final label = switch (check.status) {
      NetworkReadinessCheckStatus.pass => 'PASS',
      NetworkReadinessCheckStatus.partial => 'PARTIAL',
      NetworkReadinessCheckStatus.insufficientPrivileges =>
        'INSUFFICIENT_PRIVILEGES',
      NetworkReadinessCheckStatus.fail => 'FAIL',
    };
    return FCard(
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
                    style: theme.typography.body.sm.copyWith(
                      color: color,
                      fontWeight: FontWeight.w700,
                    ),
                  ),
                ),
                if (check.failureCategory case final category?)
                  Text(
                    category.wireValue,
                    style: theme.typography.body.xs.copyWith(color: color),
                  ),
              ],
            ),
            const SizedBox(height: 5),
            Text(
              check.summary,
              style: theme.typography.body.md.copyWith(
                color: colors.foreground,
              ),
            ),
            for (final action in check.nextActions) ...<Widget>[
              const SizedBox(height: 8),
              Text(
                'Next: ${action.text}',
                style: theme.typography.body.sm.copyWith(
                  color: colors.foreground,
                  fontWeight: FontWeight.w600,
                ),
              ),
              if (action.command case final command?) ...<Widget>[
                const SizedBox(height: 4),
                SelectableText(
                  command,
                  style: theme.typography.body.sm.copyWith(
                    fontFamily: 'NotoSansSC',
                    color: colors.foreground,
                  ),
                ),
              ],
              if (action.requiresElevation)
                Text(
                  '需要手动在管理员 PowerShell 中执行；应用不会自动提权。',
                  style: theme.typography.body.sm.copyWith(
                    color: theme.statusColors.degraded,
                  ),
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
  final statusColors = FTheme.of(context).statusColors;
  return switch (overall) {
    NetworkReadinessOverall.pass => statusColors.running,
    NetworkReadinessOverall.partial => statusColors.degraded,
    NetworkReadinessOverall.insufficientPrivileges => statusColors.degraded,
    NetworkReadinessOverall.fail => statusColors.stopped,
  };
}

Color _networkCheckColor(
  BuildContext context,
  NetworkReadinessCheckStatus status,
) {
  final statusColors = FTheme.of(context).statusColors;
  return switch (status) {
    NetworkReadinessCheckStatus.pass => statusColors.running,
    NetworkReadinessCheckStatus.partial => statusColors.degraded,
    NetworkReadinessCheckStatus.insufficientPrivileges => statusColors.degraded,
    NetworkReadinessCheckStatus.fail => statusColors.stopped,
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
    final theme = FTheme.of(context);
    final colors = theme.colors;
    final statusColors = theme.statusColors;
    final wire = serviceId.wireValue;
    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Form(
          key: formKey,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Row(
                children: <Widget>[
                  Icon(icon, size: 20, color: colors.foreground),
                  const SizedBox(width: 10),
                  Text(
                    title,
                    style: theme.typography.display.sm.copyWith(
                      color: colors.foreground,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                  const Spacer(),
                  if (configuration.restartRequired)
                    FBadge(
                      key: Key('restart-required-$wire'),
                      variant: FBadgeVariant.outline,
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: <Widget>[
                          Icon(
                            FLucideIcons.rotateCw,
                            size: 14,
                            color: colors.foreground,
                          ),
                          const SizedBox(width: 6),
                          const Text('重启后生效'),
                        ],
                      ),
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
                    color: statusColors.info,
                  ),
                  _RevisionBadge(
                    key: Key('configuration-pending-$wire'),
                    label: 'Pending',
                    revision: configuration.pending,
                    color: statusColors.degraded,
                  ),
                  _RevisionBadge(
                    key: Key('configuration-lkg-$wire'),
                    label: 'Last Known Good',
                    revision: configuration.lastKnownGood,
                    color: statusColors.running,
                  ),
                ],
              ),
              if (configuration.failedAttempt case final attempt?) ...<Widget>[
                const SizedBox(height: 12),
                FAlert(
                  key: Key('configuration-failed-attempt-$wire'),
                  variant: FAlertVariant.destructive,
                  icon: const Icon(FLucideIcons.circleAlert),
                  title: Text(
                    attempt.status == ConfigurationAttemptStatus.failed
                        ? '失败尝试 revision ${attempt.revisionId}'
                        : '最近尝试 revision ${attempt.revisionId}：${attempt.status.wireValue}',
                  ),
                  subtitle: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: <Widget>[
                      Text(
                        attempt.failureCategory?.wireValue ?? attempt.message,
                      ),
                      if (configuration.rollbackAvailable) ...<Widget>[
                        const SizedBox(height: 10),
                        FButton(
                          key: Key('rollback-$wire'),
                          variant: FButtonVariant.outline,
                          size: FButtonSizeVariant.sm,
                          mainAxisSize: MainAxisSize.min,
                          onPress: saving
                              ? null
                              : () => _confirmRollback(context),
                          prefix: const Icon(FLucideIcons.undo2),
                          child: const Text('回滚并重启'),
                        ),
                      ],
                    ],
                  ),
                ),
              ],
              const SizedBox(height: 16),
              ...fields,
              const SizedBox(height: 14),
              Align(
                alignment: Alignment.centerRight,
                child: FButton(
                  key: Key('save-$wire-configuration'),
                  mainAxisSize: MainAxisSize.min,
                  onPress: saving ? null : onSave,
                  prefix: const Icon(FLucideIcons.save),
                  child: const Text('保存为 Pending Configuration'),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }

  Future<void> _confirmRollback(BuildContext context) async {
    final confirmed = await showFDialog<bool>(
      context: context,
      builder: (context, style, animation) => FDialog(
        animation: animation,
        builder: (context, style) => Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: <Widget>[
              Text('回滚并重启 $title？', style: style.titleTextStyle),
              const SizedBox(height: 8),
              Text(
                '将使用 Last Known Good Configuration 重新启动。失败的健康尝试不会自动回滚；此操作需要你明确确认。',
                style: style.bodyTextStyle,
              ),
              const SizedBox(height: 18),
              Row(
                mainAxisAlignment: MainAxisAlignment.end,
                children: <Widget>[
                  FButton(
                    variant: FButtonVariant.outline,
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(false),
                    child: const Text('取消'),
                  ),
                  const SizedBox(width: 8),
                  FButton(
                    key: const Key('confirm-configuration-rollback'),
                    variant: FButtonVariant.destructive,
                    mainAxisSize: MainAxisSize.min,
                    onPress: () => Navigator.of(context).pop(true),
                    child: const Text('确认回滚并重启'),
                  ),
                ],
              ),
            ],
          ),
        ),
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
    return FBadge(
      variant: FBadgeVariant.outline,
      child: Text('$label：$detail'),
    );
  }
}

final class _ConfigurationLoading extends StatelessWidget {
  const _ConfigurationLoading({required this.label});

  final String label;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return FCard(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Row(
          children: <Widget>[
            const FCircularProgress(size: FCircularProgressSizeVariant.sm),
            const SizedBox(width: 12),
            Text(
              label,
              style: theme.typography.body.md.copyWith(
                color: theme.colors.mutedForeground,
              ),
            ),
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
