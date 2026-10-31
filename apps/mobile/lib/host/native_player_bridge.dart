import 'dart:async';
import 'dart:convert';
import 'package:flutter/services.dart';
import 'package:miaobbmusic_mobile/native/native_host_bridge.dart';

/// UI-process router. Media buffers stay in the separate Native media Service.
class NativePlayerBridge {
  NativePlayerBridge(this.host, this.changed);
  final NativeHostBridge host;
  final void Function() changed;
  static const channel = MethodChannel('miaobb/native-tools');
  bool videoAttached = false;
  bool appVisible = true;
  Map<String, dynamic> layout = {'x': 0, 'y': 0, 'width': 0, 'height': 0, 'visible': false};
  double videoWidth = 16, videoHeight = 9;
  bool fullscreen = false;
  List<dynamic> nodes = [];
  List<dynamic>? edges;
  Future<void>? _connection;
  int _sequence = 0;
  Future<void> connect({bool refresh = false}) {
    if (refresh) _connection = null;
    return _connection ??= () async {
      try { final bridge = await _worker('nativePlayer.runtimeBridge'); await callHost('system.setMediaRuntimeBridge', bridge); }
      catch (_) { _connection = null; rethrow; }
    }();
  }
  Future<dynamic> callHost(String method, Map<String, dynamic> payload) async {
    final envelope = jsonDecode(await host.handleEnvelope(jsonEncode({
      'protocolVersion': 1, 'requestId': 'native-player-${++_sequence}', 'method': method, 'payloadJson': jsonEncode(payload),
    }))) as Map<String, dynamic>;
    if (envelope['error'] != null) throw StateError((envelope['error'] as Map)['message']?.toString() ?? (envelope['error'] as Map)['code'].toString());
    return jsonDecode(envelope['resultJson'] as String);
  }
  Future<Map<String, dynamic>> _worker(String method, [Map<String, dynamic> payload = const {}]) async {
    final text = await channel.invokeMethod<String>('nativePlayerCommand', jsonEncode({'method': method, 'payload': payload}));
    final response = jsonDecode(text!) as Map<String, dynamic>;
    if (response['error'] != null) throw StateError(response['error'].toString());
    final result = response['result'] as Map<String, dynamic>;
    final width = (result['videoWidth'] as num?)?.toDouble() ?? 0;
    final height = (result['videoHeight'] as num?)?.toDouble() ?? 0;
    if (width > 0 && height > 0 && (width != videoWidth || height != videoHeight)) { videoWidth = width; videoHeight = height; changed(); }
    return result;
  }
  Future<dynamic> _visibility() async { await connect(); return callHost('nativePlayer.visibility', {'visible': appVisible && videoAttached && layout['visible'] == true}); }
  Future<dynamic> handle(String method, Map<String, dynamic> payload) async {
    if (method == 'nativePlayer.attachVideo') {
      videoAttached = true; changed(); return {'attached': true};
    }
    if (method == 'nativePlayer.videoLayout') { final previous = layout['visible']; layout = payload; changed(); if (previous != payload['visible']) await _visibility(); return {'attached': true}; }
    if (method == 'nativePlayer.detachVideo') { videoAttached = false; layout = {...layout, 'visible': false}; changed(); await _visibility(); return {'attached': false}; }
    if (method == 'nativePlayer.visibility') { appVisible = payload['visible'] == true; return _visibility(); }
    if (method == 'nativePlayer.fullscreen') {
      fullscreen = payload['fullscreen'] == true;
      await channel.invokeMethod<bool>('setPlayerFullscreen', fullscreen); changed(); return {'fullscreen': fullscreen};
    }
    await connect(refresh: method == 'nativePlayer.open');
    if (method == 'nativePlayer.open') {
      final snapshot = await callHost('nativePlayer.snapshot', {});
      final error = snapshot['error']?.toString() ?? '';
      if (error.contains('NATIVE_CALL_TIMEOUT:') || error.contains('WorkTimeout(')) {
        try {
          await callHost('system.prepareMediaRestart', {});
          await channel.invokeMethod<bool>('restartMediaRuntime'); await connect(refresh: true);
          await callHost('system.abandonPlayback', {}); await callHost('system.restoreMediaRuntime', {});
        } catch (error) { await callHost('system.abortMediaRestart', {'error': error.toString()}); rethrow; }
      }
    }
    if (method == 'nativePlayer.open' || method == 'nativePlayer.play') await channel.invokeMethod<bool>('requestMediaNotifications');
    final result = await callHost(method, payload);
    if (result is Map && result['state'] != null) {
      nodes = List<dynamic>.from(result['nodes'] as List? ?? nodes);
      edges = result['edges'] as List<dynamic>?;
      final width = (result['videoWidth'] as num?)?.toDouble() ?? 0;
      final height = (result['videoHeight'] as num?)?.toDouble() ?? 0;
      if (width > 0 && height > 0 && (width != videoWidth || height != videoHeight)) { videoWidth = width; videoHeight = height; changed(); }
    }
    return result;
  }
  Future<dynamic> mutatePlugin(String method, Map<String, dynamic> payload) async {
    await connect(refresh: true);
    if (!['plugins.activatePending', 'plugins.uninstall'].contains(method)) return callHost(method, payload);
    try {
      await callHost('system.prepareMediaRestart', {'method': method, 'payload': payload, 'excludePlugin': method == 'plugins.uninstall' ? payload['id'] : null});
      await channel.invokeMethod<bool>('restartMediaRuntime');
      await connect(refresh: true);
      final result = await callHost(method, payload);
      await callHost('system.restoreMediaRuntime', {});
      return result;
    } catch (error) { await callHost('system.abortMediaRestart', {'error': error.toString()}); rethrow; }
  }
  Future<void> dispose() async { if (_connection != null) { try { await callHost('nativePlayer.stop', {}); } catch (_) {} } }
}
