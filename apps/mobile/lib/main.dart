import 'dart:io';
import 'package:miaobbmusic_mobile/native/separation_background.dart';

import 'package:flutter/material.dart';
import 'package:flutter/foundation.dart';
import 'package:miaobbmusic_mobile/app/miao_bb_app.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';
import 'package:webview_flutter/webview_flutter.dart';
import 'package:webview_flutter_android/webview_flutter_android.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  const bool enableCdp = bool.fromEnvironment('MIAOBB_ENABLE_CDP');
  if ((kDebugMode || enableCdp) &&
      Platform.isAndroid &&
      WebViewPlatform.instance is AndroidWebViewPlatform) {
    await AndroidWebViewController.enableDebugging(true);
  }

  runApp(MiaoBbApp(config: HostConfig.fromEnvironment()));
}

@pragma('vm:entry-point')
Future<void> separationBackgroundMain() => runSeparationBackground();
