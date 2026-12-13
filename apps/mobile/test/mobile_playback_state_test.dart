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

  test('accepts legacy active playback and defaults Sprint 10 fields cleanly', () {
    expect(decodeMobilePlaybackState(jsonEncode(state())), {
      'attached': true,
      'playing': true,
      'buffering': true,
      'title': 'Video',
      'artist': 'Author',
      'positionMs': 42000,
      'durationMs': 60000,
      'playbackRate': 1.0,
      'canNext': false,
      'canPrev': false,
      'coverUrl': '',
    });
  });

  test('preserves playbackRate, canNext, canPrev, and coverUrl for full Sprint 10 payloads', () {
    final full = state()
      ..['playbackRate'] = 0.75
      ..['canNext'] = true
      ..['canPrev'] = true
      ..['coverUrl'] = 'https://i0.hdslb.com/bfs/archive/cover.jpg';
    expect(decodeMobilePlaybackState(jsonEncode(full)), {
      'attached': true,
      'playing': true,
      'buffering': true,
      'title': 'Video',
      'artist': 'Author',
      'positionMs': 42000,
      'durationMs': 60000,
      'playbackRate': 0.75,
      'canNext': true,
      'canPrev': true,
      'coverUrl': 'https://i0.hdslb.com/bfs/archive/cover.jpg',
    });
  });

  test('clamps playbackRate into [0.25, 4.0]', () {
    final slow = state()..['playbackRate'] = 0.05;
    final fast = state()..['playbackRate'] = 9.5;
    expect(decodeMobilePlaybackState(jsonEncode(slow))?['playbackRate'], 0.25);
    expect(decodeMobilePlaybackState(jsonEncode(fast))?['playbackRate'], 4.0);
  });

  test('detaching clears playing, navigation flags, and cover without requesting app shutdown', () {
    final input = state()
      ..['attached'] = false
      ..['canNext'] = true
      ..['canPrev'] = true
      ..['coverUrl'] = 'https://i0.hdslb.com/bfs/archive/cover.jpg';
    final decoded = decodeMobilePlaybackState(jsonEncode(input));
    expect(decoded?['playing'], false);
    expect(decoded?['canNext'], false);
    expect(decoded?['canPrev'], false);
    expect(decoded?['coverUrl'], '');
  });

  test('rejects unsupported messages, invalid positions, and malformed Sprint 10 fields', () {
    for (final text in [
      'broken',
      '[]',
      jsonEncode(state()..['version'] = 2),
      jsonEncode(state()..['type'] = 'other'),
      jsonEncode(state()..['positionMs'] = -1),
      jsonEncode(state()..['playing'] = 'yes'),
      jsonEncode(state()..['durationMs'] = '60000'),
      jsonEncode(state()..['title'] = 'x' * 8192),
      jsonEncode(state()..['playbackRate'] = 'fast'),
      jsonEncode(state()..['canNext'] = 'yes'),
      jsonEncode(state()..['canPrev'] = 1),
      jsonEncode(state()..['coverUrl'] = 123),
      jsonEncode(state()..['coverUrl'] = 'https://example.com/${'a' * 2048}'),
    ]) {
      expect(decodeMobilePlaybackState(text), null);
    }
  });
}
