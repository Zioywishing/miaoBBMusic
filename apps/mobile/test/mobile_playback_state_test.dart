import 'dart:convert';
import 'package:flutter_test/flutter_test.dart';
import 'package:miaobbmusic_mobile/host/mobile_playback_state.dart';

void main() {
  Map<String, Object> state() => {
    'version': 1,
    'type': 'playback',
    'attached': true,
    'playing': true,
    'buffering': true,
    'title': 'Video',
    'artist': 'Author',
    'positionMs': 42000.4,
    'durationMs': 60000,
  };

  test('accepts active playback and preserves buffering protection', () {
    expect(decodeMobilePlaybackState(jsonEncode(state())), {
      'attached': true,
      'playing': true,
      'buffering': true,
      'title': 'Video',
      'artist': 'Author',
      'positionMs': 42000,
      'durationMs': 60000,
    });
  });
  test('detaching clears playing state without requesting app shutdown', () {
    final input = state()..['attached'] = false;
    expect(decodeMobilePlaybackState(jsonEncode(input))?['playing'], false);
  });
  test('rejects unsupported messages and invalid positions', () {
    for (final text in [
      'broken',
      '[]',
      jsonEncode(state()..['version'] = 2),
      jsonEncode(state()..['type'] = 'other'),
      jsonEncode(state()..['positionMs'] = -1),
      jsonEncode(state()..['playing'] = 'yes'),
      jsonEncode(state()..['durationMs'] = '60000'),
      jsonEncode(state()..['title'] = 'x' * 8192),
    ]) {
      expect(decodeMobilePlaybackState(text), null);
    }
  });
}
