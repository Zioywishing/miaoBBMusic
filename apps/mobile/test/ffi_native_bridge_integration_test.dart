import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:flutter/services.dart';
import 'package:miaobbmusic_mobile/native/ffi_native_bridge.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  setUp(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
          const MethodChannel('miaobb/native-tools'),
          (MethodCall call) async => File(
            '../../target/media-toolchain/linux/bin/ffmpeg',
          ).absolute.path,
        );
  });
  tearDown(() {
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(
          const MethodChannel('miaobb/native-tools'),
          null,
        );
  });
  test(
    'Flutter bridge dispatches a generated envelope through Rust FFI',
    () async {
      final Directory dataDirectory = await Directory.systemTemp.createTemp(
        'miaobb-flutter-ffi-',
      );
      final FfiNativeBridge bridge = await FfiNativeBridge.create(
        dataDirectory: dataDirectory.path,
        sourceMode: 'fixture',
      );
      addTearDown(() async {
        await bridge.dispose();
        await dataDirectory.delete(recursive: true);
      });

      final String responseJson = await bridge.handleEnvelope(
        jsonEncode(<String, Object?>{
          'requestId': 'flutter-ffi-1',
          'method': 'search.videos',
          'payloadJson': jsonEncode(<String, Object?>{
            'query': 'music',
            'cursor': '',
          }),
          'protocolVersion': 1,
        }),
      );
      final Map<String, Object?> response =
          jsonDecode(responseJson) as Map<String, Object?>;
      final Map<String, Object?> result =
          jsonDecode(response['resultJson']! as String) as Map<String, Object?>;
      final List<Object?> items = result['items']! as List<Object?>;

      expect(response['requestId'], 'flutter-ffi-1');
      expect(
        (items.first! as Map<String, Object?>)['id'],
        startsWith('BV1FIXTURE'),
      );

      final String createFolderEnvelope = jsonEncode(<String, Object?>{
        'requestId': 'flutter-ffi-deduplicated-folder',
        'method': 'favorite.createFolder',
        'payloadJson': jsonEncode(<String, Object?>{
          'parentId': 'root',
          'name': '只创建一次',
        }),
        'protocolVersion': 1,
      });
      final List<String> duplicateResponses =
          await Future.wait(<Future<String>>[
            bridge.handleEnvelope(createFolderEnvelope),
            bridge.handleEnvelope(createFolderEnvelope),
          ]);
      expect(duplicateResponses[0], duplicateResponses[1]);
      final String snapshotResponseJson = await bridge.handleEnvelope(
        jsonEncode(<String, Object?>{
          'requestId': 'flutter-ffi-snapshot-after-deduplication',
          'method': 'app.getBootstrapSnapshot',
          'payloadJson': '{}',
          'protocolVersion': 1,
        }),
      );
      final Map<String, Object?> snapshotEnvelope =
          jsonDecode(snapshotResponseJson) as Map<String, Object?>;
      final Map<String, Object?> snapshot =
          jsonDecode(snapshotEnvelope['resultJson']! as String)
              as Map<String, Object?>;
      final Map<String, Object?> favorites =
          snapshot['favorites']! as Map<String, Object?>;
      expect((favorites['children']! as List<Object?>).length, 1);
    },
  );
}
