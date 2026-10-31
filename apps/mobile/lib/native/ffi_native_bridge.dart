import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:isolate';

import 'package:ffi/ffi.dart';
import 'package:miaobbmusic_mobile/native/native_host_bridge.dart';

typedef _CreateNative = Uint64 Function(Pointer<Utf8>);
typedef _CreateDart = int Function(Pointer<Utf8>);
typedef _StartNative = Uint64 Function(Uint64, Pointer<Utf8>, Int64, Pointer<Void>);
typedef _StartDart = int Function(int, Pointer<Utf8>, int, Pointer<Void>);
typedef _DestroyNative = Void Function(Uint64);
typedef _DestroyDart = void Function(int);

class FfiNativeBridge implements NativeHostBridge {
  FfiNativeBridge._(this._isolate, this._commands);

  final Isolate _isolate;
  final SendPort _commands;
  final Map<int, Completer<String>> _pending = <int, Completer<String>>{};
  int _sequence = 0;
  bool _disposed = false;

  static Future<FfiNativeBridge> create({
    required String dataDirectory,
    required String sourceMode,
  }) async {
    final ReceivePort ready = ReceivePort();
    final Isolate isolate = await Isolate.spawn(_ffiWorker, <Object?>[
      ready.sendPort,
      jsonEncode(<String, Object?>{
        'platform': 'mobile',
        'dataDir': dataDirectory,
        'sourceMode': sourceMode,
      }),
    ]);
    final Object? first = await ready.first;
    ready.close();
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
    return _dispatchEnvelope(requestJson);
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

  @override
  Future<void> dispose() async {
    if (_disposed) return;
    _disposed = true;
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
      'miaobb_host_request_start_port',
    );
    final _DestroyDart destroy = library
        .lookupFunction<_DestroyNative, _DestroyDart>('miaobb_host_destroy');
    final Pointer<Utf8> configPointer = config.toNativeUtf8();
    final int handle = create(configPointer);
    malloc.free(configPointer);
    if (handle == 0) throw StateError('Rust Native Host initialization failed');
    final ReceivePort commands = ReceivePort();
    final Map<int, SendPort> pending = <int, SendPort>{};
    final ReceivePort completed = ReceivePort();
    completed.listen((Object? message) {
      final value = message! as List<dynamic>;
      pending.remove(value[0] as int)?.send(<Object?>[true, value[1] as String]);
    });
    ready.send(commands.sendPort);
    commands.listen((Object? message) {
      final List<Object?> command = message! as List<Object?>;
      if (command[0] == 'dispose') {
        completed.close();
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
      final int requestId = start(handle, input, completed.sendPort.nativePort, NativeApi.postCObject.cast<Void>());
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
