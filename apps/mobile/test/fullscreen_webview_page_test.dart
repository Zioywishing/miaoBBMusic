import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:miaobbmusic_mobile/host/fullscreen_webview_page.dart';

void main() {
  const channel = MethodChannel('miaobb/native-tools');

  testWidgets('fills the screen and restores system bars after Android Back', (
    tester,
  ) async {
    final calls = <MethodCall>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(channel, (
      call,
    ) async {
      calls.add(call);
      return true;
    });
    addTearDown(() {
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        channel,
        null,
      );
    });
    final navigator = GlobalKey<NavigatorState>();
    await tester.pumpWidget(
      MaterialApp(
        navigatorKey: navigator,
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(
            context,
          ).copyWith(padding: const EdgeInsets.only(top: 24, bottom: 48)),
          child: child!,
        ),
        home: const Scaffold(body: Text('Player')),
      ),
    );
    var exits = 0;
    late Route<void> fullscreen;
    fullscreen = MaterialPageRoute<void>(
      builder: (_) => FullscreenWebViewPage(
        child: const ColoredBox(key: Key('video'), color: Colors.black),
        onExit: () {
          exits++;
          // WebView calls onHideCustomWidget after onCustomViewHidden.
          navigator.currentState!.removeRoute(fullscreen);
        },
      ),
      fullscreenDialog: true,
    );
    navigator.currentState!.push(fullscreen);
    await tester.pumpAndSettle();
    expect(
      tester.getRect(find.byKey(const Key('video'))),
      const Rect.fromLTWH(0, 0, 800, 600),
    );
    expect(calls.map((call) => [call.method, call.arguments]), [
      ['setPlayerFullscreen', true],
    ]);

    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(exits, 1);
    expect(find.text('Player'), findsOneWidget);
    expect(calls.map((call) => [call.method, call.arguments]), [
      ['setPlayerFullscreen', true],
      ['setPlayerFullscreen', false],
    ]);
  });
}
