import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:miaobb_contracts/miaobb_contracts.dart';
import 'support/mock_native_bridge.dart';
import 'support/native_mock_host.dart';

void main() {
  test(
    'mock bridge uses the identical envelope consumed by Rust FFI',
    () async {
      final MockNativeBridge bridge = MockNativeBridge(NativeMockHost());
      final HybridRequestEnvelope request = HybridRequestEnvelope(
        requestId: 'flutter-1',
        method: 'app.getBootstrapSnapshot',
        payloadJson: '{}',
        protocolVersion: 1,
      );
      final String responseText = await bridge.handleEnvelope(
        request.writeToJson(),
      );
      final HybridResponseEnvelope response = HybridResponseEnvelope.fromJson(
        responseText,
      );
      expect(response.requestId, 'flutter-1');
      expect(
        (jsonDecode(response.resultJson) as Map<String, Object?>)['platform'],
        'mobile',
      );
    },
  );
}
