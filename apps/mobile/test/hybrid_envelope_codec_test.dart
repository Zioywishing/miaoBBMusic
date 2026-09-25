import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:miaobb_contracts/miaobb_contracts.dart';
import 'package:miaobbmusic_mobile/host/hybrid_envelope_codec.dart';

void main() {
  test('validates browser JSON with generated request and response DTOs', () {
    final String browserRequest = jsonEncode(<String, Object?>{
      'requestId': 'mobile-1',
      'method': 'app.getBootstrapSnapshot',
      'payloadJson': '{}',
      'protocolVersion': 1,
    });
    final HybridRequestEnvelope decoded = HybridEnvelopeCodec.decodeRequest(
      browserRequest,
    );
    expect(decoded.requestId, 'mobile-1');
    expect(
      jsonDecode(HybridEnvelopeCodec.encodeRequest(decoded)),
      <String, Object?>{
        'requestId': 'mobile-1',
        'method': 'app.getBootstrapSnapshot',
        'payloadJson': '{}',
        'protocolVersion': 1,
      },
    );

    final String validated = HybridEnvelopeCodec.validateResponse(
      jsonEncode(<String, Object?>{
        'requestId': 'mobile-1',
        'resultJson': '{}',
        'protocolVersion': 1,
      }),
      'mobile-1',
    );
    expect(jsonDecode(validated), <String, Object?>{
      'requestId': 'mobile-1',
      'resultJson': '{}',
      'protocolVersion': 1,
    });
  });

  test('rejects malformed payloads and mismatched responses', () {
    expect(
      () => HybridEnvelopeCodec.decodeRequest(
        jsonEncode(<String, Object?>{
          'requestId': 'mobile-1',
          'method': 'search.videos',
          'payloadJson': '[]',
          'protocolVersion': 1,
        }),
      ),
      throwsFormatException,
    );
    expect(
      () => HybridEnvelopeCodec.validateResponse(
        jsonEncode(<String, Object?>{
          'requestId': 'other',
          'resultJson': '{}',
          'protocolVersion': 1,
        }),
        'mobile-1',
      ),
      throwsFormatException,
    );
    expect(
      () => HybridEnvelopeCodec.validateResponse(
        jsonEncode(<String, Object?>{
          'requestId': 'mobile-1',
          'resultJson': '{}',
          'error': <String, Object?>{},
          'protocolVersion': 1,
        }),
        'mobile-1',
      ),
      throwsFormatException,
    );
  });

  test('serializes bridge failures with the generated error DTO', () {
    final Map<String, Object?> response =
        jsonDecode(HybridEnvelopeCodec.failure('mobile-1'))
            as Map<String, Object?>;
    final Map<String, Object?> error =
        response['error']! as Map<String, Object?>;
    expect(response['requestId'], 'mobile-1');
    expect(error['code'], 'NATIVE_BRIDGE_FAILURE');
    expect(response['protocolVersion'], 1);
  });
  test('v2 media envelopes keep their version and reject v1 replies', () {
    final request = HybridEnvelopeCodec.decodeRequest(
      jsonEncode({
        'requestId': 'v2-media',
        'method': 'media.get',
        'payloadJson': '{"resourceId":"r"}',
        'protocolVersion': 2,
      }),
    );
    expect(request.protocolVersion, 2);
    final reply = jsonEncode({
      'requestId': 'v2-media',
      'protocolVersion': 2,
      'resultJson': '{}',
    });
    expect(
      jsonDecode(
        HybridEnvelopeCodec.validateResponse(
          reply,
          'v2-media',
          protocolVersion: 2,
        ),
      )['protocolVersion'],
      2,
    );
    expect(
      () => HybridEnvelopeCodec.validateResponse(reply, 'v2-media'),
      throwsFormatException,
    );
    expect(
      jsonDecode(
        HybridEnvelopeCodec.failure('v2-media', protocolVersion: 2),
      )['protocolVersion'],
      2,
    );
  });
}
