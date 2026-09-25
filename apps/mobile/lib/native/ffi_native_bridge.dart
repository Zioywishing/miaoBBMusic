import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:isolate';

import 'package:ffi/ffi.dart';
import 'package:flutter/services.dart';
import 'package:miaobbmusic_mobile/native/native_host_bridge.dart';

typedef _CreateNative = Uint64 Function(Pointer<Utf8>);
typedef _CreateDart = int Function(Pointer<Utf8>);
typedef _StartNative = Uint64 Function(Uint64, Pointer<Utf8>);
typedef _StartDart = int Function(int, Pointer<Utf8>);
typedef _PollNative = Pointer<Utf8> Function(Uint64, Uint64);
typedef _PollDart = Pointer<Utf8> Function(int, int);
typedef _FreeNative = Void Function(Pointer<Utf8>);
typedef _FreeDart = void Function(Pointer<Utf8>);
typedef _RetainNative = Uint64 Function(Uint64);
typedef _RetainDart = int Function(int);
typedef _BusyNative = Uint8 Function(Uint64);
typedef _BusyDart = int Function(int);
typedef _DestroyNative = Void Function(Uint64);
typedef _DestroyDart = void Function(int);

class FfiNativeBridge implements NativeHostBridge {
  FfiNativeBridge._(this._isolate, this._commands);

  final Isolate _isolate;
  final SendPort _commands;
  final Map<int, Completer<String>> _pending = <int, Completer<String>>{};
  final Map<String, Future<String>> _requestCache = <String, Future<String>>{};
  final Map<String, Timer> _requestExpiryTimers = <String, Timer>{};
  int _sequence = 0;
  bool _disposed = false;

  static Future<FfiNativeBridge> create({
    required String dataDirectory,
    required String sourceMode,
  }) async {
    final String? mediaExecutable = await const MethodChannel(
      'miaobb/native-tools',
    ).invokeMethod<String>('mediaExecutable');
    final ReceivePort ready = ReceivePort();
    final Isolate isolate = await Isolate.spawn(_ffiWorker, <Object?>[
      ready.sendPort,
      jsonEncode(<String, Object?>{
        'platform': 'mobile',
        'dataDir': dataDirectory,
        'sourceMode': sourceMode,
        'mediaExecutable': mediaExecutable,
      }),
    ]);
    final Object? first = await ready.first;
    if (first is! SendPort) {
      isolate.kill(priority: Isolate.immediate);
      throw StateError('Native FFI worker failed to initialize: $first');
    }
    return FfiNativeBridge._(isolate, first);
  }

  @override
  Future<String> handleEnvelope(String requestJson) {
    if (_disposed) {
      return Future<String>.error(StateError('NATIVE_HOST_CLOSED'));
    }
    final Object? decoded = jsonDecode(requestJson);
    final String? requestId = decoded is Map<String, Object?>
        ? decoded['requestId'] as String?
        : null;
    if (requestId == null || requestId.isEmpty) {
      return _dispatchEnvelope(requestJson);
    }
    final Future<String>? cached = _requestCache[requestId];
    if (cached != null) return cached;
    final Future<String> response = _dispatchEnvelope(requestJson);
    _requestCache[requestId] = response;
    response.then(
      (_) => _scheduleExpiry(requestId, response),
      onError: (_) => _scheduleExpiry(requestId, response),
    );
    return response;
  }

  Future<String> _dispatchEnvelope(String requestJson) {
    final int id = ++_sequence;
    final ReceivePort reply = ReceivePort();
    final Completer<String> completer = Completer<String>();
    _pending[id] = completer;
    reply.first.then((Object? message) {
      reply.close();
      final Completer<String>? current = _pending.remove(id);
      if (current == null) return;
      if (message is List<Object?> &&
          message.length == 2 &&
          message[0] == true &&
          message[1] is String) {
        current.complete(message[1]! as String);
      } else {
        final Object? detail = message is List<Object?> && message.length > 1
            ? message[1]
            : message;
        current.completeError(StateError('$detail'));
      }
    });
    _commands.send(<Object?>['request', requestJson, reply.sendPort]);
    return completer.future;
  }

  void _scheduleExpiry(String requestId, Future<String> response) {
    _requestExpiryTimers.remove(requestId)?.cancel();
    _requestExpiryTimers[requestId] = Timer(const Duration(seconds: 30), () {
      if (identical(_requestCache[requestId], response)) {
        _requestCache.remove(requestId);
      }
      _requestExpiryTimers.remove(requestId);
    });
  }

  /// Native service owns this retained handle and must release it through JNI.
  Future<int> retainPlatformOwner() => _platformCommand('retainPlatform');
  Future<bool> schedulerBusy() async =>
      (await _platformCommand('schedulerBusy')) != 0;

  Future<int> _platformCommand(String operation) async {
    if (_disposed) throw StateError('NATIVE_HOST_CLOSED');
    final ReceivePort reply = ReceivePort();
    _commands.send(<Object?>[operation, reply.sendPort]);
    try {
      final Object? result = await reply.first.timeout(
        const Duration(seconds: 5),
      );
      if (result is! int) throw StateError('INVALID_PLATFORM_RESPONSE');
      return result;
    } finally {
      reply.close();
    }
  }

  @override
  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
    for (final Timer timer in _requestExpiryTimers.values) {
      timer.cancel();
    }
    _requestExpiryTimers.clear();
    _requestCache.clear();
    final ReceivePort reply = ReceivePort();
    _commands.send(<Object?>['dispose', reply.sendPort]);
    await reply.first.timeout(const Duration(seconds: 5));
    reply.close();
    _isolate.kill(priority: Isolate.beforeNextEvent);
  }
}

void _ffiWorker(List<Object?> arguments) {
  final SendPort ready = arguments[0]! as SendPort;
  final String config = arguments[1]! as String;
  try {
    final DynamicLibrary library = DynamicLibrary.open(
      'libmiaobb_native_host.so',
    );
    final _CreateDart create = library
        .lookupFunction<_CreateNative, _CreateDart>('miaobb_host_create');
    final _StartDart start = library.lookupFunction<_StartNative, _StartDart>(
      'miaobb_host_request_start',
    );
    final _PollDart poll = library.lookupFunction<_PollNative, _PollDart>(
      'miaobb_host_request_poll',
    );
    final _FreeDart free = library.lookupFunction<_FreeNative, _FreeDart>(
      'miaobb_host_free_string',
    );
    final _DestroyDart destroy = library
        .lookupFunction<_DestroyNative, _DestroyDart>('miaobb_host_destroy');
    final _RetainDart retain = library
        .lookupFunction<_RetainNative, _RetainDart>('miaobb_host_retain');
    final _BusyDart busy = library.lookupFunction<_BusyNative, _BusyDart>(
      'miaobb_host_scheduler_busy',
    );
    final Pointer<Utf8> configPointer = config.toNativeUtf8();
    final int handle = create(configPointer);
    malloc.free(configPointer);
    if (handle == 0) throw StateError('Rust Native Host initialization failed');
    final ReceivePort commands = ReceivePort();
    final Map<int, SendPort> pending = <int, SendPort>{};
    final Timer poller = Timer.periodic(const Duration(milliseconds: 10), (_) {
      for (final int requestId in pending.keys.toList()) {
        final Pointer<Utf8> output = poll(handle, requestId);
        if (output == nullptr) continue;
        final String response = output.toDartString();
        free(output);
        pending.remove(requestId)!.send(<Object?>[true, response]);
      }
    });
    ready.send(commands.sendPort);
    commands.listen((Object? message) {
      final List<Object?> command = message! as List<Object?>;
      if (command[0] == 'retainPlatform' || command[0] == 'schedulerBusy') {
        (command[1]! as SendPort).send(
          command[0] == 'retainPlatform' ? retain(handle) : busy(handle),
        );
        return;
      }
      if (command[0] == 'dispose') {
        poller.cancel();
        for (final SendPort reply in pending.values) {
          reply.send(<Object?>[false, 'NATIVE_HOST_CLOSED']);
        }
        pending.clear();
        destroy(handle);
        (command[1]! as SendPort).send(true);
        commands.close();
        return;
      }
      final String payload = command[1]! as String;
      final SendPort reply = command[2]! as SendPort;
      final Pointer<Utf8> input = payload.toNativeUtf8();
      final int requestId = start(handle, input);
      malloc.free(input);
      if (requestId == 0) {
        reply.send(<Object?>[false, 'NATIVE_REQUEST_ADMISSION_REJECTED']);
        return;
      }
      pending[requestId] = reply;
    });
  } catch (error) {
    ready.send(error.toString());
  }
}
