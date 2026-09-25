// Test-only Flutter/WebView host. No production bridge, no fixture fallback.
import 'package:flutter/material.dart';
import 'package:webview_flutter/webview_flutter.dart';
import 'package:webview_flutter_android/webview_flutter_android.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await AndroidWebViewController.enableDebugging(true);
  const url = String.fromEnvironment(
    'MIAOBB_PROBE_URL',
    defaultValue: 'http://127.0.0.1:18765/',
  );
  final controller = WebViewController()
    ..setJavaScriptMode(JavaScriptMode.unrestricted);
  await (controller.platform as AndroidWebViewController)
      .setMediaPlaybackRequiresUserGesture(false);
  await controller.loadRequest(Uri.parse(url));
  runApp(
    MaterialApp(
      home: Scaffold(
        body: SafeArea(child: WebViewWidget(controller: controller)),
      ),
    ),
  );
}
