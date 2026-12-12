import 'package:flutter_test/flutter_test.dart';
import 'package:miaobbmusic_mobile/host/host_config.dart';

void main() {
  group('HostConfig', () {
    test('defaults the bundled web entry route to /home', () {
      final HostConfig config = HostConfig.fromEnvironment();

      expect(config.isBundledAsset, isTrue);
      expect(config.webUri.fragment, '/home');
    });

    test('adds the mobile host parameter without losing an existing path', () {
      final Uri uri = HostConfig.resolve('http://127.0.0.1:4173/#/search');

      expect(uri.origin, 'http://127.0.0.1:4173');
      expect(uri.queryParameters, <String, String>{'host': 'mobile'});
      expect(uri.fragment, '/search');
    });

    test('preserves explicit query parameters and supports a native host', () {
      final Uri uri = HostConfig.resolve(
        'https://example.test/app?channel=dev#/settings',
      );

      expect(uri.queryParameters, <String, String>{
        'channel': 'dev',
        'host': 'mobile',
      });
      expect(uri.fragment, '/settings');
    });
  });
}
