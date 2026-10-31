import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';
import 'package:miaobbmusic_mobile/host/webview_host_page.dart';

class MiaoBbApp extends StatelessWidget {
  const MiaoBbApp({required this.config, super.key});

  final HostConfig config;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'miaoBB Music',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        brightness: Brightness.light,
        colorSchemeSeed: const Color(0xFF5E6CFF),
        scaffoldBackgroundColor: const Color(0xFFFFFFFF),
      ),
      builder: (BuildContext context, Widget? child) {
        return AnnotatedRegion<SystemUiOverlayStyle>(
          value: SystemUiOverlayStyle.dark.copyWith(
            statusBarColor: Colors.transparent,
            systemNavigationBarColor: const Color(0xFFFFFFFF),
          ),
          child: child ?? const SizedBox.shrink(),
        );
      },
      home: WebViewHostPage(config: config),
    );
  }
}
