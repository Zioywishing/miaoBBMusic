import 'dart:convert';

const int _maxCoverUrlLength = 2048;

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

    double playbackRate = 1.0;
    final rawRate = value['playbackRate'];
    if (rawRate != null) {
      if (rawRate is! num || !rawRate.isFinite) return null;
      playbackRate = rawRate.toDouble().clamp(0.25, 4.0);
    }

    bool canNext = false;
    final rawCanNext = value['canNext'];
    if (rawCanNext != null) {
      if (rawCanNext is! bool) return null;
      canNext = rawCanNext;
    }

    bool canPrev = false;
    final rawCanPrev = value['canPrev'];
    if (rawCanPrev != null) {
      if (rawCanPrev is! bool) return null;
      canPrev = rawCanPrev;
    }

    String coverUrl = '';
    final rawCoverUrl = value['coverUrl'];
    if (rawCoverUrl != null) {
      if (rawCoverUrl is! String || rawCoverUrl.length > _maxCoverUrlLength) {
        return null;
      }
      coverUrl = rawCoverUrl;
    }

    final attached = value['attached'] as bool;
    return {
      'attached': attached,
      'playing': attached && value['playing'] == true,
      'buffering': value['buffering'] as bool,
      'title': value['title'] as String,
      'artist': value['artist'] as String,
      'positionMs': position.round(),
      'durationMs': duration.round(),
      'playbackRate': playbackRate,
      'canNext': attached && canNext,
      'canPrev': attached && canPrev,
      'coverUrl': attached ? coverUrl : '',
    };
  } on FormatException {
    return null;
  }
}
