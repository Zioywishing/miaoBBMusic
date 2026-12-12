import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:miaobbmusic_mobile/host/mobile_appearance.dart';

void main() {
  Map<String, Object> message() => {
    'version': 1,
    'type': 'appearance',
    'dark': true,
    'background': '#161616',
  };

  test('dark pages paint the navigation bar with light system icons', () {
    final appearance = decodeMobileAppearance(jsonEncode(message()))!;
    expect(appearance.dark, true);
    expect(appearance.background, const Color(0xFF161616));
    final style = appearance.overlayStyle;
    expect(style.statusBarColor, Colors.transparent);
    expect(style.statusBarIconBrightness, Brightness.light);
    expect(style.statusBarBrightness, Brightness.dark);
    expect(style.systemNavigationBarColor, const Color(0xFF161616));
    expect(style.systemNavigationBarDividerColor, const Color(0xFF161616));
    expect(style.systemNavigationBarIconBrightness, Brightness.light);
    expect(style.systemNavigationBarContrastEnforced, false);
    expect(style.systemStatusBarContrastEnforced, false);
  });

  test('light pages restore white surfaces and dark icons', () {
    final input = message()
      ..['dark'] = false
      ..['background'] = '#ffffff';
    final appearance = decodeMobileAppearance(jsonEncode(input))!;
    expect(appearance.background, Colors.white);
    expect(appearance.overlayStyle.statusBarIconBrightness, Brightness.dark);
    expect(appearance.overlayStyle.statusBarBrightness, Brightness.light);
    expect(
      appearance.overlayStyle.systemNavigationBarIconBrightness,
      Brightness.dark,
    );
  });

  test(
    'player backgrounds stay black regardless of the regular page palette',
    () {
      final input = message()..['background'] = '#000000';
      final appearance = decodeMobileAppearance(jsonEncode(input))!;
      expect(appearance.background, Colors.black);
      expect(appearance.overlayStyle.systemNavigationBarColor, Colors.black);
    },
  );

  test('rejects malformed, unrelated and unsupported appearance messages', () {
    for (final text in [
      'broken',
      '[]',
      jsonEncode(message()..['version'] = 2),
      jsonEncode(message()..['type'] = 'playback'),
      jsonEncode(message()..['dark'] = 'true'),
      jsonEncode(message()..['background'] = '#fff'),
      jsonEncode(message()..['background'] = '#00161616'),
      jsonEncode(message()..['background'] = 'red'),
      jsonEncode(message()..['background'] = 'x' * 1024),
    ]) {
      expect(decodeMobileAppearance(text), null);
    }
  });
}
