import 'package:flutter_test/flutter_test.dart';
import 'support/native_mock_host.dart';

void main() {
  test(
    'serves the complete mock Hybrid surface from the Flutter host',
    () async {
      final NativeMockHost host = NativeMockHost();

      final Map<String, Object?> bootstrap = await host.request(
        'app.getBootstrapSnapshot',
        const <String, Object?>{},
      );
      expect(
        (bootstrap['auth']! as Map<String, Object?>)['status'],
        'authenticated',
      );

      final Map<String, Object?> search = await host.request(
        'search.videos',
        <String, Object?>{'query': '晴天', 'cursor': ''},
      );
      expect(search['items'], hasLength(6));

      final Map<String, Object?> folder = await host.request(
        'favorite.createFolder',
        <String, Object?>{'name': '练唱', 'parentId': 'folder-ktv'},
      );
      expect(folder['nodeId'], isNotEmpty);

      final Map<String, Object?> player = await host.request(
        'player.createSession',
        <String, Object?>{'videoId': 'video-1', 'partId': 'video-1-part-1'},
      );
      expect(player['playing'], isTrue);

      final Map<String, Object?> settings = await host.request(
        'settings.update',
        <String, Object?>{'wifiOnly': false},
      );
      expect(settings['wifiOnly'], isFalse);
    },
  );

  test('returns a typed error for an unknown Hybrid method', () async {
    final NativeMockHost host = NativeMockHost();
    expect(
      () => host.request('missing.method', const <String, Object?>{}),
      throwsA(
        isA<NativeHostException>().having(
          (NativeHostException error) => error.code,
          'code',
          'METHOD_NOT_FOUND',
        ),
      ),
    );
  });
}
