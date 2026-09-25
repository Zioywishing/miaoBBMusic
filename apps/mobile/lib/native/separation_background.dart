import 'dart:async';
import 'package:flutter/widgets.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';
import 'ffi_native_bridge.dart';

/// Platform lifecycle adapter only. Preparation and inference run in the Native runner.
Future<void> runSeparationBackground() async {
  WidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('miaobb/separation-service');
  FfiNativeBridge? bridge;
  Timer? timer;
  bool stopped = false;
  bool polling = false;
  int idleSamples = 0;
  final setupComplete = Completer<void>();
  channel.setMethodCallHandler((call) async {
    if (call.method == 'stop') {
      stopped = true;
      timer?.cancel();
      await setupComplete.future;
      await bridge?.dispose();
    }
  });
  try {
    bridge = await FfiNativeBridge.create(
      dataDirectory: (await getApplicationSupportDirectory()).path,
      sourceMode: 'bilibili',
    );
    if (stopped) {
      await bridge.dispose();
      return;
    }
    final owner = await bridge.retainPlatformOwner();
    // The Service adopts the handle even if it has already stopped, releasing it in that case.
    final adopted = await channel.invokeMethod<bool>('adoptNativeOwner', owner);
    if (adopted != true || stopped) {
      await bridge.dispose();
      return;
    }
    timer = Timer.periodic(const Duration(seconds: 1), (_) async {
      if (polling || stopped) return;
      polling = true;
      try {
        idleSamples = await bridge!.schedulerBusy() ? 0 : idleSamples + 1;
        if (idleSamples >= 20) {
          timer?.cancel();
          await channel.invokeMethod<void>('idle');
        }
      } catch (_) {
        timer?.cancel();
        await channel.invokeMethod<void>('failed');
      } finally {
        polling = false;
      }
    });
  } catch (_) {
    await bridge?.dispose();
    await channel.invokeMethod<void>('failed');
  } finally {
    setupComplete.complete();
  }
}
