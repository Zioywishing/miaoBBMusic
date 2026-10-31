import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

/// Hosts Android's custom WebView surface without safe-area or system-bar gaps.
class FullscreenWebViewPage extends StatefulWidget {
  const FullscreenWebViewPage({
    required this.child,
    required this.onExit,
    super.key,
  });

  final Widget child;
  final VoidCallback onExit;

  @override
  State<FullscreenWebViewPage> createState() => _FullscreenWebViewPageState();
}

class _FullscreenWebViewPageState extends State<FullscreenWebViewPage> {
  static const _channel = MethodChannel('miaobb/native-tools');

  @override
  void initState() {
    super.initState();
    unawaited(_channel.invokeMethod<bool>('setPlayerFullscreen', true));
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: false,
    onPopInvokedWithResult: (didPop, _) {
      if (!didPop) widget.onExit();
    },
    child: Scaffold(
      backgroundColor: Colors.black,
      resizeToAvoidBottomInset: false,
      body: SizedBox.expand(child: widget.child),
    ),
  );

  @override
  void dispose() {
    unawaited(_channel.invokeMethod<bool>('setPlayerFullscreen', false));
    super.dispose();
  }
}
