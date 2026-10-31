import 'dart:convert';

/// Validates the small UI-to-host message used for Android playback priority.
Map<String, Object>? decodeMobilePlaybackState(String text) {
  if (text.length > 8192) return null;
  try {
    final value = jsonDecode(text);
    if (value is! Map<String, dynamic> ||
        value['version'] != 1 ||
        value['type'] != 'playback') {
      return null;
    }
    if (value['attached'] is! bool ||
        value['playing'] is! bool ||
        value['buffering'] is! bool ||
        value['title'] is! String ||
        value['artist'] is! String) {
      return null;
    }
    final position = value['positionMs'], duration = value['durationMs'];
    if (position is! num ||
        !position.isFinite ||
        position < 0 ||
        duration is! num ||
        !duration.isFinite ||
        duration < 0) {
      return null;
    }
    return {
      'attached': value['attached'] as bool,
      'playing': value['attached'] == true && value['playing'] == true,
      'buffering': value['buffering'] as bool,
      'title': value['title'] as String,
      'artist': value['artist'] as String,
      'positionMs': position.round(),
      'durationMs': duration.round(),
    };
  } on FormatException {
    return null;
  }
}
