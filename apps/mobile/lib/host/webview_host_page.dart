import 'package:flutter/services.dart';
import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:miaobbmusic_mobile/host/bundled_web_server.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';
import 'package:miaobbmusic_mobile/host/hybrid_envelope_codec.dart';
import 'package:miaobbmusic_mobile/native/ffi_native_bridge.dart';
import 'package:miaobbmusic_mobile/native/native_host_bridge.dart';
import 'package:path_provider/path_provider.dart';
import 'package:webview_flutter/webview_flutter.dart';
import 'package:webview_flutter_android/webview_flutter_android.dart';

class WebViewHostPage extends StatefulWidget {
  const WebViewHostPage({required this.config, super.key});

  final HostConfig config;

  @override
  State<WebViewHostPage> createState() => _WebViewHostPageState();
}

class _WebViewHostPageState extends State<WebViewHostPage> {
  WebViewController? _controller;
  NativeHostBridge? _nativeHost;
  BundledWebServer? _webServer;
  Object? _initializationError;

  @override
  void initState() {
    super.initState();
    unawaited(_initialize());
  }

  Future<void> _initialize() async {
    setState(() => _initializationError = null);
    NativeHostBridge? nativeHost;
    BundledWebServer? webServer;
    try {
      nativeHost = await FfiNativeBridge.create(
        dataDirectory: (await getApplicationSupportDirectory()).path,
        sourceMode: widget.config.sourceMode,
      );
      webServer = widget.config.isBundledAsset
          ? await BundledWebServer.start()
          : null;
      final Uri loadedWebUri = webServer?.entryUri ?? widget.config.webUri;
      final WebViewController controller = WebViewController()
        ..setJavaScriptMode(JavaScriptMode.unrestricted)
        ..setBackgroundColor(const Color(0xFFF7F8FC))
        ..addJavaScriptChannel(
          'MiaoNative',
          onMessageReceived: _handleNativeRequest,
        )
        ..setNavigationDelegate(
          NavigationDelegate(
            onPageFinished: (_) {
              unawaited(
                _controller?.runJavaScript(
                  'window.__miaoNativeReady = true; '
                  'window.dispatchEvent(new Event("miao-native-ready"));',
                ),
              );
            },
            onNavigationRequest: (NavigationRequest request) {
              final Uri? destination = Uri.tryParse(request.url);
              final bool sameWebOrigin =
                  destination != null &&
                  destination.scheme == loadedWebUri.scheme &&
                  destination.host == loadedWebUri.host &&
                  destination.port == loadedWebUri.port;
              final bool internalBlank = destination?.scheme == 'about';
              if (!sameWebOrigin && !internalBlank) {
                return NavigationDecision.prevent;
              }
              return NavigationDecision.navigate;
            },
          ),
        );
      final platformController = controller.platform;
      if (platformController is AndroidWebViewController) {
        await platformController.setMediaPlaybackRequiresUserGesture(false);
      }
      if (!mounted) {
        await nativeHost.dispose();
        await webServer?.close();
        return;
      }
      setState(() {
        _nativeHost = nativeHost;
        _webServer = webServer;
        _controller = controller;
      });
      await controller.loadRequest(loadedWebUri);
    } catch (error) {
      await nativeHost?.dispose();
      await webServer?.close();
      if (mounted) {
        setState(() {
          _controller = null;
          _nativeHost = null;
          _webServer = null;
          _initializationError = error;
        });
      }
    }
  }

  Future<void> _handleNativeRequest(JavaScriptMessage message) async {
    final NativeHostBridge? nativeHost = _nativeHost;
    final WebViewController? controller = _controller;
    if (nativeHost == null || controller == null) return;
    Object? requestId;
    int protocolVersion = 1;
    try {
      final request = HybridEnvelopeCodec.decodeRequest(message.message);
      requestId = request.requestId;
      protocolVersion = request.protocolVersion;
      if (kDebugMode) {
        debugPrint('[MiaoNative] request ${request.method} ($requestId)');
      }
      final String responseText = await nativeHost
          .handleEnvelope(HybridEnvelopeCodec.encodeRequest(request))
          .timeout(const Duration(seconds: 60));
      final String response = HybridEnvelopeCodec.validateResponse(
        responseText,
        request.requestId,
        protocolVersion: protocolVersion,
      );
      if (protocolVersion == 2 &&
          (request.method == 'separation.ensure' ||
              request.method == 'separation.resume') &&
          (jsonDecode(response) as Map<String, dynamic>)['error'] == null) {
        await const MethodChannel(
          'miaobb/native-tools',
        ).invokeMethod<bool>('startSeparationService');
      }
      if (protocolVersion == 2 &&
          (request.method == 'scheduler.putRule' || request.method == 'scheduler.update') &&
          (jsonDecode(response) as Map<String, dynamic>)['error'] == null) {
        final envelope = jsonDecode(response) as Map<String, dynamic>;
        final result = jsonDecode(envelope['resultJson'] as String) as Map<String, dynamic>;
        final enabled = request.method == 'scheduler.update'
            ? (result['policy'] as Map<String, dynamic>)['enabled'] == true : true;
        final scheduled = await const MethodChannel('miaobb/native-tools')
            .invokeMethod<bool>('scheduleSeparation', enabled);
        if (scheduled != true) throw StateError('OS_SCHEDULING_REJECTED');
      }
      await controller.runJavaScript(
        'window.__miaoNativeResolve?.(${jsonEncode(requestId)}, $response);',
      );
      if (kDebugMode) {
        debugPrint('[MiaoNative] response ${request.method} ($requestId)');
      }
    } catch (error, stackTrace) {
      if (kDebugMode) {
        debugPrint('[MiaoNative] request failed: $error');
        debugPrintStack(stackTrace: stackTrace);
      }
      final String failure = HybridEnvelopeCodec.failure(
        '$requestId',
        protocolVersion: protocolVersion,
      );
      await controller.runJavaScript(
        'window.__miaoNativeResolve?.(${jsonEncode(requestId)}, $failure);',
      );
    }
  }

  @override
  Widget build(BuildContext context) {
    final WebViewController? controller = _controller;
    if (_initializationError != null) {
      return Scaffold(
        body: Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: <Widget>[
                const Text('应用启动失败，请重新尝试。'),
                const SizedBox(height: 16),
                FilledButton(onPressed: _initialize, child: const Text('重试')),
              ],
            ),
          ),
        ),
      );
    }
    if (controller == null) {
      return const Scaffold(body: Center(child: CircularProgressIndicator()));
    }
    return Scaffold(
      resizeToAvoidBottomInset: false,
      body: SafeArea(
        bottom: false,
        // The page is the entire content surface. Keep Android video in the
        // native view hierarchy instead of copying it through a Flutter texture.
        child: controller.platform is AndroidWebViewController
            ? WebViewWidget.fromPlatformCreationParams(
                params: AndroidWebViewWidgetCreationParams(
                  controller: controller.platform,
                  displayWithHybridComposition: true,
                ),
              )
            : WebViewWidget(controller: controller),
      ),
    );
  }

  @override
  void dispose() {
    unawaited(_nativeHost?.dispose());
    unawaited(_webServer?.close());
    super.dispose();
  }
}
