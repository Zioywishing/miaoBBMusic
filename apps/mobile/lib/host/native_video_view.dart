import 'package:flutter/gestures.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';

/// Hybrid composition retains the Android SurfaceView in the native hierarchy.
class NativeVideoView extends StatelessWidget {
  const NativeVideoView({super.key});
  @override
  Widget build(BuildContext context) => PlatformViewLink(
    viewType: 'miaobb/native-video',
    surfaceFactory: (context, controller) => AndroidViewSurface(
      controller: controller as AndroidViewController,
      gestureRecognizers: const <Factory<OneSequenceGestureRecognizer>>{},
      hitTestBehavior: PlatformViewHitTestBehavior.transparent,
    ),
    onCreatePlatformView: (params) => PlatformViewsService.initExpensiveAndroidView(
      id: params.id,
      viewType: 'miaobb/native-video',
      layoutDirection: TextDirection.ltr,
      creationParams: const <String, dynamic>{},
      creationParamsCodec: const StandardMessageCodec(),
      onFocus: () => params.onFocusChanged(true),
    )..addOnPlatformViewCreatedListener(params.onPlatformViewCreated)..create(),
  );
}
