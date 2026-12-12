import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

/// The resolved page appearance, including the background behind system bars.
class MobileAppearance {
  const MobileAppearance({required this.dark, required this.background});

  final bool dark;
  final Color background;

  SystemUiOverlayStyle get overlayStyle => SystemUiOverlayStyle(
    statusBarColor: Colors.transparent,
    statusBarBrightness: dark ? Brightness.dark : Brightness.light,
    statusBarIconBrightness: dark ? Brightness.light : Brightness.dark,
    systemNavigationBarColor: background,
    systemNavigationBarDividerColor: background,
    systemNavigationBarIconBrightness: dark
        ? Brightness.light
        : Brightness.dark,
    systemStatusBarContrastEnforced: false,
    systemNavigationBarContrastEnforced: false,
  );
}

MobileAppearance? decodeMobileAppearance(String text) {
  if (text.length > 1024) return null;
  try {
    final value = jsonDecode(text);
    if (value is! Map<String, dynamic> ||
        value['version'] != 1 ||
        value['type'] != 'appearance' ||
        value['dark'] is! bool ||
        value['background'] is! String) {
      return null;
    }
    final background = value['background'] as String;
    if (!RegExp(r'^#[0-9a-fA-F]{6}$').hasMatch(background)) return null;
    return MobileAppearance(
      dark: value['dark'] as bool,
      background: Color(
        0xFF000000 | int.parse(background.substring(1), radix: 16),
      ),
    );
  } on FormatException {
    return null;
  }
}
