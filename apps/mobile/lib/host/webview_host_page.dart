import 'package:flutter/services.dart';
import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:miaobbmusic_mobile/host/bundled_web_server.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';
import 'package:miaobbmusic_mobile/host/fullscreen_webview_page.dart';
import 'package:miaobbmusic_mobile/host/hybrid_envelope_codec.dart';
import 'package:miaobbmusic_mobile/host/mobile_playback_state.dart';
import 'package:miaobbmusic_mobile/host/native_player_bridge.dart';
import 'package:miaobbmusic_mobile/host/native_video_view.dart';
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

class _WebViewHostPageState extends State<WebViewHostPage> with WidgetsBindingObserver {
  WebViewController? _controller;
  NativeHostBridge? _nativeHost;
  BundledWebServer? _webServer;
  Object? _initializationError;
  bool _handlingBack = false;
  Route<void>? _fullscreenRoute;
  NativePlayerBridge? _player;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    const MethodChannel('miaobb/native-tools').setMethodCallHandler((
      call,
    ) async {
      if (call.method != 'playbackCommand') return;
      final args = Map<String, dynamic>.from(call.arguments as Map);
      await _controller?.runJavaScript(
        'window.__miaoMobileMediaCommand?.(${jsonEncode(args['command'])}, ${jsonEncode(args['positionMs'])});',
      );
    });
    unawaited(_initialize());
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    unawaited(_player?.handle('nativePlayer.visibility', {'visible': state == AppLifecycleState.resumed}).catchError((Object _) => null));
  }

  Future<void> _handlePlaybackState(JavaScriptMessage message) async {
    if (defaultTargetPlatform != TargetPlatform.android) return;
    final state = decodeMobilePlaybackState(message.message);
    if (state == null) return;
    try {
      await const MethodChannel(
        'miaobb/native-tools',
      ).invokeMethod<bool>('updatePlaybackState', state);
    } catch (error) {
      if (kDebugMode) debugPrint('Background playback failed: $error');
      await _controller?.runJavaScript(
        'window.dispatchEvent(new Event("miao-background-playback-error"));',
      );
    }
  }

  Future<void> _initialize() async {
    setState(() => _initializationError = null);
    NativeHostBridge? nativeHost;
    BundledWebServer? webServer;
    try {
      final String dataDirectory =
          (await getApplicationSupportDirectory()).path;
      nativeHost = await FfiNativeBridge.create(
        dataDirectory: dataDirectory,
        sourceMode: widget.config.sourceMode,
      );
      await const MethodChannel('miaobb/native-tools').invokeMethod<bool>('retainNativeHost', jsonEncode({'platform': 'mobile', 'dataDir': dataDirectory, 'sourceMode': widget.config.sourceMode}));
      _player = NativePlayerBridge(nativeHost, () { if (mounted) setState(() {}); });
      await _player!.connect();
      webServer = widget.config.isBundledAsset
          ? await BundledWebServer.start()
          : null;
      final Uri loadedWebUri = webServer?.entryUri ?? widget.config.webUri;
      final WebViewController controller = WebViewController()
        ..setJavaScriptMode(JavaScriptMode.unrestricted)
        ..setBackgroundColor(Colors.transparent)
        ..addJavaScriptChannel(
          'MiaoHost',
          onMessageReceived: _handlePlaybackState,
        )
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
        await platformController.setCustomWidgetCallbacks(
          onShowCustomWidget: (widget, onHide) {
            if (!mounted || _fullscreenRoute != null) {
              onHide();
              return;
            }
            final route = MaterialPageRoute<void>(
              builder: (_) => FullscreenWebViewPage(
                onExit: () => unawaited(_handleBack(exitFullscreen: onHide)),
                child: widget,
              ),
              fullscreenDialog: true,
            );
            _fullscreenRoute = route;
            unawaited(Navigator.of(context).push(route));
          },
          onHideCustomWidget: () {
            final route = _fullscreenRoute;
            _fullscreenRoute = null;
            if (route?.isActive == true) route!.navigator?.removeRoute(route);
          },
        );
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

  Future<void> _handleBack({VoidCallback? exitFullscreen}) async {
    if (_handlingBack) return;
    _handlingBack = true;
    try {
      final Object? handled = await _controller?.runJavaScriptReturningResult(
        'window.__miaoMobileBack?.() ?? false',
      );
      if (handled == true || handled == 'true') return;
      if (exitFullscreen != null) {
        exitFullscreen();
        return;
      }
      // Keep the Activity/WebView alive at the root, including on Android 11.
      // SystemNavigator.pop would finish it and lose the in-memory player.
      if (defaultTargetPlatform == TargetPlatform.android) {
        await const MethodChannel(
          'miaobb/native-tools',
        ).invokeMethod<bool>('backgroundApp');
      } else {
        await SystemNavigator.pop();
      }
    } catch (error) {
      if (kDebugMode) debugPrint('Back navigation failed: $error');
      exitFullscreen?.call();
    } finally {
      _handlingBack = false;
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
      if (request.method == 'plugins.pickImport') {
        final path = await const MethodChannel('miaobb/native-tools').invokeMethod<String>('pickPluginImport');
        final response = jsonEncode({
          'requestId': request.requestId,
          'protocolVersion': protocolVersion,
          'resultJson': jsonEncode({'path': path}),
        });
        await controller.runJavaScript('window.__miaoNativeResolve?.(${jsonEncode(requestId)}, $response);');
        return;
      }
      if (kDebugMode) {
        debugPrint('[MiaoNative] request ${request.method} ($requestId)');
      }
      final payload = Map<String, dynamic>.from(jsonDecode(request.payloadJson) as Map);
      final player = _player;
      String responseText;
      if (player != null && request.method.startsWith('nativePlayer.')) {
        final result = await player.handle(request.method, payload);
        responseText = jsonEncode({'requestId': request.requestId, 'protocolVersion': protocolVersion, 'resultJson': jsonEncode(result)});
      } else if (player != null && ['plugins.setEnabled', 'plugins.activatePending', 'plugins.uninstall'].contains(request.method)) {
        final result = await player.mutatePlugin(request.method, payload);
        responseText = jsonEncode({'requestId': request.requestId, 'protocolVersion': protocolVersion, 'resultJson': jsonEncode(result)});
      } else if (player != null && request.method == 'plugins.call' && payload['method'] == 'plugin.exportFile') {
        final parameters = Map<String, dynamic>.from(payload['payload'] as Map? ?? {});
        final source = await player.callHost('plugins.call', {'id': payload['id'], 'method': 'plugin.storage.resolve', 'payload': parameters});
        final result = await const MethodChannel('miaobb/native-tools').invokeMethod<Object?>('exportPluginFile', {'path': source['path'], 'suggestedName': parameters['suggestedName'] ?? 'export.dat'});
        responseText = jsonEncode({'requestId': request.requestId, 'protocolVersion': protocolVersion, 'resultJson': jsonEncode(result)});
      } else if (player != null && request.method == 'plugins.call' && (payload['method'] as String? ?? '').startsWith('nativePlayer.')) {
        await player.callHost('plugins.requireEnabled', {'id': payload['id']});
        final result = await player.handle(payload['method'] as String, Map<String, dynamic>.from(payload['payload'] as Map));
        responseText = jsonEncode({'requestId': request.requestId, 'protocolVersion': protocolVersion, 'resultJson': jsonEncode(result)});
      } else {
        try {
          responseText = await nativeHost.handleEnvelope(HybridEnvelopeCodec.encodeRequest(request)).timeout(const Duration(seconds: 60));
        } finally {
          if (request.method == 'plugins.import' && payload['path'] is String) {
            await const MethodChannel('miaobb/native-tools').invokeMethod<bool>('finishPluginImport', payload['path']);
          }
        }
      }
      final String response = HybridEnvelopeCodec.validateResponse(
        responseText,
        request.requestId,
        protocolVersion: protocolVersion,
      );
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
        message: error.toString(),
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
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) unawaited(_handleBack());
      },
      child: Scaffold(
        resizeToAvoidBottomInset: false,
        body: SafeArea(
          top: _player?.fullscreen != true,
          bottom: false,
          // The page is the entire content surface. Keep Android video in the
          // native view hierarchy instead of copying it through a Flutter texture.
          child: Stack(fit: StackFit.expand, children: [
            if (_player?.videoAttached == true && _player?.layout['visible'] == true)
              Positioned(
                left: (_player!.layout['x'] as num).toDouble(), top: (_player!.layout['y'] as num).toDouble(),
                width: (_player!.layout['width'] as num).toDouble(), height: (_player!.layout['height'] as num).toDouble(),
                child: ColoredBox(color: Colors.black, child: FittedBox(fit: BoxFit.contain, child: SizedBox(width: _player!.videoWidth, height: _player!.videoHeight, child: const NativeVideoView()))),
              ),
            if (controller.platform is AndroidWebViewController)
              WebViewWidget.fromPlatformCreationParams(
                  params: AndroidWebViewWidgetCreationParams(
                    controller: controller.platform,
                    displayWithHybridComposition: true,
                  ),
                )
            else WebViewWidget(controller: controller),
          ]),
        ),
      ),
    );
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    const MethodChannel('miaobb/native-tools').setMethodCallHandler(null);
    unawaited((_player?.dispose() ?? Future<void>.value()).whenComplete(() async { await _nativeHost?.dispose(); }));
    unawaited(_webServer?.close());
    super.dispose();
  }
}
