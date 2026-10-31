import 'dart:convert';

import 'package:miaobb_contracts/miaobb_contracts.dart';

final class HybridEnvelopeCodec {
  const HybridEnvelopeCodec._();

  static HybridRequestEnvelope decodeRequest(String value) {
    final Object? decoded = jsonDecode(value);
    if (decoded is! Map<String, Object?>) {
      throw const FormatException('Hybrid request must be a JSON object');
    }
    final HybridRequestEnvelope request = HybridRequestEnvelope(
      requestId: _requiredString(decoded, 'requestId'),
      method: _requiredString(decoded, 'method'),
      payloadJson: _requiredString(decoded, 'payloadJson'),
      protocolVersion: _requiredInt(decoded, 'protocolVersion'),
    );
    if (request.protocolVersion != 1 && request.protocolVersion != 2) {
      throw const FormatException('unsupported Hybrid protocol version');
    }
    final Object? payload = jsonDecode(request.payloadJson);
    if (payload is! Map<String, Object?>) {
      throw const FormatException('Hybrid payload must be a JSON object');
    }
    return request;
  }

  static String encodeRequest(HybridRequestEnvelope request) =>
      jsonEncode(<String, Object?>{
        'requestId': request.requestId,
        'method': request.method,
        'payloadJson': request.payloadJson,
        'protocolVersion': request.protocolVersion,
      });

  static String validateResponse(
    String value,
    String expectedRequestId, {
    int protocolVersion = 1,
  }) {
    final Object? decoded = jsonDecode(value);
    if (decoded is! Map<String, Object?>) {
      throw const FormatException('Hybrid response must be a JSON object');
    }
    final Object? resultValue = decoded['resultJson'];
    final Object? errorValue = decoded['error'];
    if ((resultValue is String) == (errorValue is Map<String, Object?>)) {
      throw const FormatException(
        'Hybrid response must contain exactly one result or error',
      );
    }
    final HybridResponseEnvelope response = HybridResponseEnvelope(
      requestId: _requiredString(decoded, 'requestId'),
      protocolVersion: _requiredInt(decoded, 'protocolVersion'),
    );
    if (resultValue is String) response.resultJson = resultValue;
    if (errorValue is Map<String, Object?>) {
      response.error = HybridErrorDto(
        code: _requiredString(errorValue, 'code'),
        category: _requiredString(errorValue, 'category'),
        retryable: _requiredBool(errorValue, 'retryable'),
        traceId: _requiredString(errorValue, 'traceId'),
        message: errorValue['message'] as String?,
        userAction: errorValue['userAction'] is String
            ? errorValue['userAction']! as String
            : null,
      );
    }
    if (response.protocolVersion != protocolVersion ||
        response.requestId != expectedRequestId) {
      throw const FormatException('invalid Hybrid response envelope');
    }
    return _encodeResponse(response);
  }

  static String failure(String requestId, {int protocolVersion = 1, String? message}) =>
      _encodeResponse(
        HybridResponseEnvelope(
          requestId: requestId,
          error: HybridErrorDto(
            code: 'NATIVE_BRIDGE_FAILURE',
            message: message,
            category: 'internal',
            retryable: true,
            traceId: 'mobile-$requestId',
          ),
          protocolVersion: protocolVersion,
        ),
      );

  static String _encodeResponse(HybridResponseEnvelope response) =>
      jsonEncode(<String, Object?>{
        'requestId': response.requestId,
        if (response.hasResultJson()) 'resultJson': response.resultJson,
        if (response.hasError())
          'error': <String, Object?>{
            'code': response.error.code,
            'category': response.error.category,
            'retryable': response.error.retryable,
            if (response.error.hasUserAction())
              'userAction': response.error.userAction,
            'traceId': response.error.traceId,
            if (response.error.hasMessage()) 'message': response.error.message,
          },
        'protocolVersion': response.protocolVersion,
      });

  static String _requiredString(Map<String, Object?> map, String key) {
    final Object? value = map[key];
    if (value is! String || value.isEmpty) {
      throw FormatException('$key must be a non-empty string');
    }
    return value;
  }

  static int _requiredInt(Map<String, Object?> map, String key) {
    final Object? value = map[key];
    if (value is! int) throw FormatException('$key must be an integer');
    return value;
  }

  static bool _requiredBool(Map<String, Object?> map, String key) {
    final Object? value = map[key];
    if (value is! bool) throw FormatException('$key must be a boolean');
    return value;
  }
}
