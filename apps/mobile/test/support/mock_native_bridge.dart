import 'dart:convert';

import 'package:miaobb_contracts/miaobb_contracts.dart';
import 'package:miaobbmusic_mobile/native/native_host_bridge.dart';
import 'native_mock_host.dart';

class MockNativeBridge implements NativeHostBridge {
  MockNativeBridge(this._host);

  final NativeMockHost _host;

  @override
  Future<String> handleEnvelope(String requestJson) async {
    final HybridRequestEnvelope request = HybridRequestEnvelope.fromJson(
      requestJson,
    );
    late final HybridResponseEnvelope response;
    try {
      final Map<String, Object?> payload =
          ((jsonDecode(request.payloadJson) as Map?) ??
                  const <String, Object?>{})
              .cast<String, Object?>();
      final Map<String, Object?> result = await _host.request(
        request.method,
        payload,
      );
      response = HybridResponseEnvelope(
        requestId: request.requestId,
        protocolVersion: 1,
        resultJson: jsonEncode(result),
      );
    } on NativeHostException catch (error) {
      response = HybridResponseEnvelope(
        requestId: request.requestId,
        protocolVersion: 1,
        error: HybridErrorDto(
          code: error.code,
          category: error.category,
          retryable: error.retryable,
          traceId: 'flutter-mock-${error.code}',
        ),
      );
    }
    return response.writeToJson();
  }

  @override
  Future<void> dispose() async {}
}
