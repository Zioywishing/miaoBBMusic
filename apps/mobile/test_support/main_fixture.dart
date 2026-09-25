import 'dart:io';

import 'package:flutter/material.dart';
import 'package:miaobbmusic_mobile/app/miao_bb_app.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';
import 'package:webview_flutter/webview_flutter.dart';
import 'package:webview_flutter_android/webview_flutter_android.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  if (Platform.isAndroid &&
      WebViewPlatform.instance is AndroidWebViewPlatform) {
    await AndroidWebViewController.enableDebugging(true);
  }
  runApp(
    MiaoBbApp(
      config: HostConfig(
        webUri: HostConfig.resolve('asset:///assets/web/index.html#/search'),
        sourceMode: 'fixture',
      ),
    ),
  );
}
