import 'dart:io';

import 'package:flutter/services.dart';
import 'package:forui/forui.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../../notifications/app_notifications.dart';
import '../../theme/app_theme.dart';

typedef LanAddressesResolver = Future<List<String>> Function();

Future<List<String>> resolveLocalLanAddresses() async {
  try {
    final interfaces = await NetworkInterface.list(
      type: InternetAddressType.IPv4,
      includeLoopback: false,
      includeLinkLocal: false,
    );
    final addresses = <String>[];
    for (final interface in interfaces) {
      for (final address in interface.addresses) {
        final ip = address.address.trim();
        if (ip.isEmpty || address.isLoopback || address.isLinkLocal) continue;
        if (!addresses.contains(ip)) {
          addresses.add(ip);
        }
      }
    }
    addresses.sort((a, b) => _lanPriority(a).compareTo(_lanPriority(b)));
    return addresses;
  } on Object {
    return const <String>[];
  }
}

int _lanPriority(String ip) {
  if (ip.startsWith('192.168.')) return 0;
  if (ip.startsWith('10.')) return 1;
  if (ip.startsWith('172.')) {
    final parts = ip.split('.');
    final second = parts.length > 1 ? int.tryParse(parts[1]) ?? -1 : -1;
    if (second >= 16 && second <= 31) return 2;
  }
  return 3;
}

final class WebUiEntryCard extends StatefulWidget {
  const WebUiEntryCard({
    super.key,
    required this.port,
    required this.enabled,
    required this.onOpen,
    this.lanAddress,
    this.lanAddressesResolver = resolveLocalLanAddresses,
  });

  final int port;
  final String? lanAddress;
  final bool enabled;
  final Future<void> Function(int port) onOpen;
  final LanAddressesResolver lanAddressesResolver;

  @override
  State<WebUiEntryCard> createState() => _WebUiEntryCardState();
}

final class _WebUiEntryCardState extends State<WebUiEntryCard> {
  bool _opening = false;
  bool _loadingQr = false;

  Future<void> _open() async {
    if (!widget.enabled || _opening) return;
    setState(() => _opening = true);
    try {
      await widget.onOpen(widget.port);
    } on Object {
      if (mounted) {
        AppNotificationScope.maybeOf(context)?.show(
          message: '无法自动打开浏览器，请复制上方地址到浏览器打开。',
          tone: AppNotificationTone.error,
        );
      }
    } finally {
      if (mounted) setState(() => _opening = false);
    }
  }

  Future<void> _showQrDialog() async {
    if (!widget.enabled || _loadingQr) return;
    setState(() => _loadingQr = true);
    List<String> candidates;
    final configured = widget.lanAddress?.trim();
    if (configured != null && configured.isNotEmpty) {
      candidates = <String>[configured];
    } else {
      candidates = await widget.lanAddressesResolver();
    }
    if (!mounted) return;
    setState(() => _loadingQr = false);
    await showFDialog<void>(
      context: context,
      builder: (dialogContext, style, animation) => _WebUiQrDialog(
        animation: animation,
        port: widget.port,
        addresses: candidates,
        configuredExplicitly: configured != null && configured.isNotEmpty,
        parentContext: context,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final localUrl = 'http://127.0.0.1:${widget.port}/';
    final configuredLan = widget.lanAddress?.trim();
    final lanUrl = configuredLan == null || configuredLan.isEmpty
        ? null
        : 'http://$configuredLan:${widget.port}/';
    final accent = widget.enabled
        ? theme.colors.primary
        : theme.colors.mutedForeground;
    final statusLabel = widget.enabled ? '可访问' : '等待网关';
    final hint = widget.enabled ? '启动完成后，用浏览器访问下面的地址。' : '网关启动并正常后即可打开网页。';
    final qrButton = FButton(
      key: const Key('show-web-ui-qr'),
      variant: FButtonVariant.outline,
      mainAxisSize: MainAxisSize.min,
      onPress: widget.enabled && !_loadingQr ? _showQrDialog : null,
      prefix: _loadingQr
          ? const FCircularProgress(size: FCircularProgressSizeVariant.sm)
          : const Icon(FLucideIcons.qrCode),
      child: const Text('二维码'),
    );
    final button = FButton(
      key: const Key('open-web-ui'),
      mainAxisSize: MainAxisSize.min,
      onPress: widget.enabled && !_opening ? _open : null,
      prefix: _opening
          ? const FCircularProgress(size: FCircularProgressSizeVariant.sm)
          : const Icon(FLucideIcons.externalLink),
      child: Text(_opening ? '正在打开…' : '打开网页'),
    );
    final actions = Row(
      mainAxisSize: MainAxisSize.min,
      children: <Widget>[qrButton, const SizedBox(width: 8), button],
    );
    final addresses = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: <Widget>[
        _WebUiAddressLine(
          label: '本机',
          address: localUrl,
          addressKey: const Key('web-ui-local-address'),
        ),
        if (lanUrl != null) ...<Widget>[
          const SizedBox(height: 4),
          _WebUiAddressLine(
            label: '局域网',
            address: lanUrl,
            addressKey: const Key('web-ui-lan-address'),
          ),
        ],
      ],
    );
    final heading = Row(
      children: <Widget>[
        Icon(FLucideIcons.globe, size: 20, color: accent),
        const SizedBox(width: 8),
        Text(
          '网页入口',
          style: theme.typography.body.md.copyWith(
            color: theme.colors.foreground,
            fontWeight: FontWeight.w700,
          ),
        ),
        const SizedBox(width: 10),
        FBadge(
          variant: widget.enabled
              ? FBadgeVariant.secondary
              : FBadgeVariant.outline,
          child: Text(statusLabel),
        ),
      ],
    );
    return FCard(
      key: const Key('web-ui-entry-card'),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 11),
        child: LayoutBuilder(
          builder: (context, constraints) {
            final details = Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: <Widget>[
                heading,
                const SizedBox(height: 4),
                Text(
                  hint,
                  style: theme.typography.body.sm.copyWith(
                    color: theme.colors.mutedForeground,
                  ),
                ),
                const SizedBox(height: 7),
                addresses,
              ],
            );
            if (constraints.maxWidth < 720) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  details,
                  const SizedBox(height: 9),
                  Align(alignment: Alignment.centerRight, child: actions),
                ],
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.center,
              children: <Widget>[
                Expanded(child: details),
                const SizedBox(width: 16),
                actions,
              ],
            );
          },
        ),
      ),
    );
  }
}

final class _WebUiQrDialog extends StatefulWidget {
  const _WebUiQrDialog({
    required this.animation,
    required this.port,
    required this.addresses,
    required this.configuredExplicitly,
    required this.parentContext,
  });

  final Animation<double> animation;
  final int port;
  final List<String> addresses;
  final bool configuredExplicitly;
  final BuildContext parentContext;

  @override
  State<_WebUiQrDialog> createState() => _WebUiQrDialogState();
}

final class _WebUiQrDialogState extends State<_WebUiQrDialog> {
  int _selectedIndex = 0;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final selectedIp = widget.addresses.isEmpty
        ? null
        : widget.addresses[_selectedIndex.clamp(
            0,
            widget.addresses.length - 1,
          )];
    final url = selectedIp == null
        ? null
        : 'http://$selectedIp:${widget.port}/';

    return FDialog(
      key: const Key('web-ui-qr-dialog'),
      animation: widget.animation,
      builder: (context, style) => Padding(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: <Widget>[
            Text('手机扫码访问网页', style: style.titleTextStyle),
            const SizedBox(height: 6),
            Text('请确保手机与本机处于同一局域网。', style: style.bodyTextStyle),
            const SizedBox(height: 16),
            if (url != null) ...<Widget>[
              Center(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    color: Colors.white,
                    borderRadius: BorderRadius.circular(12),
                    border: Border.all(color: theme.colors.border),
                  ),
                  child: Padding(
                    padding: const EdgeInsets.all(14),
                    child: QrImageView(
                      key: const Key('web-ui-qr-image'),
                      data: url,
                      version: QrVersions.auto,
                      size: 200,
                      backgroundColor: Colors.white,
                    ),
                  ),
                ),
              ),
              const SizedBox(height: 12),
              Center(
                child: SelectableText(
                  url,
                  key: const Key('web-ui-qr-url'),
                  style: theme.typography.body.md.copyWith(
                    color: theme.colors.foreground,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              if (widget.addresses.length > 1) ...<Widget>[
                const SizedBox(height: 12),
                Wrap(
                  alignment: WrapAlignment.center,
                  spacing: 6,
                  runSpacing: 6,
                  children: <Widget>[
                    for (var i = 0; i < widget.addresses.length; i++)
                      FButton(
                        variant: i == _selectedIndex
                            ? FButtonVariant.secondary
                            : FButtonVariant.outline,
                        size: FButtonSizeVariant.xs,
                        mainAxisSize: MainAxisSize.min,
                        onPress: () => setState(() => _selectedIndex = i),
                        child: Text(widget.addresses[i]),
                      ),
                  ],
                ),
              ],
              if (!widget.configuredExplicitly) ...<Widget>[
                const SizedBox(height: 12),
                Text(
                  '如无法访问，请在设置中确认网关已监听局域网地址或检查防火墙。',
                  textAlign: TextAlign.center,
                  style: theme.typography.body.xs.copyWith(
                    color: theme.colors.mutedForeground,
                  ),
                ),
              ],
            ] else
              const FAlert(
                title: Text('未检测到局域网地址'),
                subtitle: Text('请在设置中配置局域网地址（LAN），或检查本机网络连接。'),
              ),
            const SizedBox(height: 20),
            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              children: <Widget>[
                if (url != null) ...<Widget>[
                  FButton(
                    key: const Key('copy-web-ui-qr-url'),
                    variant: FButtonVariant.outline,
                    mainAxisSize: MainAxisSize.min,
                    prefix: const Icon(FLucideIcons.copy),
                    onPress: () async {
                      await Clipboard.setData(ClipboardData(text: url));
                      if (widget.parentContext.mounted) {
                        AppNotificationScope.maybeOf(widget.parentContext)
                            ?.show(
                              message: '已复制局域网地址',
                              tone: AppNotificationTone.success,
                            );
                      }
                    },
                    child: const Text('复制地址'),
                  ),
                  const SizedBox(width: 8),
                ],
                FButton(
                  key: const Key('close-web-ui-qr-dialog'),
                  mainAxisSize: MainAxisSize.min,
                  onPress: () => Navigator.of(context).pop(),
                  child: const Text('关闭'),
                ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

final class _WebUiAddressLine extends StatelessWidget {
  const _WebUiAddressLine({
    required this.label,
    required this.address,
    required this.addressKey,
  });

  final String label;
  final String address;
  final Key addressKey;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    return Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: <Widget>[
        SizedBox(
          width: 54,
          child: Text(
            label,
            style: theme.typography.body.sm.copyWith(
              color: theme.colors.mutedForeground,
            ),
          ),
        ),
        Flexible(
          child: SelectableText(
            address,
            key: addressKey,
            style: theme.typography.body.md.copyWith(
              color: theme.colors.foreground,
              fontWeight: FontWeight.w600,
              letterSpacing: 0.2,
            ),
          ),
        ),
      ],
    );
  }
}

final class HostAgentConnectionFixCard extends StatelessWidget {
  const HostAgentConnectionFixCard({
    super.key,
    required this.gatewayReady,
    required this.connecting,
    required this.onConnect,
  });

  final bool gatewayReady;
  final bool connecting;
  final VoidCallback onConnect;

  @override
  Widget build(BuildContext context) {
    final theme = FTheme.of(context);
    final statusColor = theme.statusColors.degraded;
    final hint = !gatewayReady ? '先点击“全部启动”，网关正常后即可连接。' : '点一下自动完成配对，不需要输入配对码。';
    final button = FButton(
      key: const Key('pair-host-agent'),
      mainAxisSize: MainAxisSize.min,
      onPress: gatewayReady && !connecting ? onConnect : null,
      prefix: connecting
          ? const FCircularProgress(size: FCircularProgressSizeVariant.sm)
          : const Icon(FLucideIcons.link),
      child: Text(connecting ? '连接中…' : '一键连接'),
    );
    return FCard(
      key: const Key('host-agent-connection-fix'),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
        child: LayoutBuilder(
          builder: (context, constraints) {
            final details = Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: <Widget>[
                Row(
                  children: <Widget>[
                    Icon(FLucideIcons.unlink, size: 19, color: statusColor),
                    const SizedBox(width: 8),
                    Text(
                      '本机助手还没连接',
                      style: theme.typography.body.md.copyWith(
                        color: theme.colors.foreground,
                        fontWeight: FontWeight.w700,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 3),
                Text(
                  hint,
                  style: theme.typography.body.sm.copyWith(
                    color: theme.colors.mutedForeground,
                  ),
                ),
              ],
            );
            if (constraints.maxWidth < 620) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: <Widget>[
                  details,
                  const SizedBox(height: 8),
                  Align(alignment: Alignment.centerRight, child: button),
                ],
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.center,
              children: <Widget>[
                Expanded(child: details),
                const SizedBox(width: 16),
                button,
              ],
            );
          },
        ),
      ),
    );
  }
}
