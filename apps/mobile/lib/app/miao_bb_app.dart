import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';
import 'package:miaobbmusic_mobile/host/mobile_appearance.dart';
import 'package:miaobbmusic_mobile/host/webview_host_page.dart';

class MiaoBbApp extends StatefulWidget {
  const MiaoBbApp({required this.config, super.key});

  final HostConfig config;

  @override
  State<MiaoBbApp> createState() => _MiaoBbAppState();
}

class _MiaoBbAppState extends State<MiaoBbApp> {
  MobileAppearance? _appearance;

  void _setAppearance(MobileAppearance appearance) {
    if (!mounted ||
        (_appearance?.dark == appearance.dark &&
            _appearance?.background == appearance.background)) {
      return;
    }
    setState(() => _appearance = appearance);
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'MiaoMusic',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        brightness: Brightness.light,
        colorSchemeSeed: const Color(0xFF191919),
        scaffoldBackgroundColor: _appearance?.background ?? Colors.white,
      ),
      darkTheme: ThemeData(
        brightness: Brightness.dark,
        colorSchemeSeed: const Color(0xFF191919),
        scaffoldBackgroundColor:
            _appearance?.background ?? const Color(0xFF161616),
      ),
      themeMode: _appearance == null
          ? ThemeMode.system
          : _appearance!.dark
          ? ThemeMode.dark
          : ThemeMode.light,
      themeAnimationDuration: Duration.zero,
      builder: (BuildContext context, Widget? child) {
        final theme = Theme.of(context);
        final appearance =
            _appearance ??
            MobileAppearance(
              dark: theme.brightness == Brightness.dark,
              background: theme.scaffoldBackgroundColor,
            );
        return AnnotatedRegion<SystemUiOverlayStyle>(
          value: appearance.overlayStyle,
          child: child ?? const SizedBox.shrink(),
        );
      },
      home: WebViewHostPage(
        config: widget.config,
        onAppearanceChanged: _setAppearance,
      ),
    );
  }
}
