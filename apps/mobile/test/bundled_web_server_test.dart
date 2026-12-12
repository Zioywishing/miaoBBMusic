import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:miaobbmusic_mobile/host/bundled_web_server.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('serves the bundled SPA and its ES module from one origin', () async {
    final BundledWebServer server = await BundledWebServer.start();
    addTearDown(server.close);

    expect(server.entryUri.fragment, '/home');
    final Uri indexUri = server.entryUri.replace(fragment: '');
    final _RawResponse indexResponse = await _get(indexUri);
    final String html = utf8.decode(indexResponse.body);
    expect(indexResponse.statusLine, contains(' 200 '));
    expect(indexResponse.headers, contains('content-type: text/html'));

    final RegExpMatch? scriptMatch = RegExp(
      r'<script[^>]+src="([^"]+\.js)"',
    ).firstMatch(html);
    expect(scriptMatch, isNotNull);
    final Uri scriptUri = indexUri.resolve(scriptMatch!.group(1)!);
    final _RawResponse scriptResponse = await _get(scriptUri);
    expect(scriptResponse.statusLine, contains(' 200 '));
    expect(
      scriptResponse.headers,
      contains('content-type: application/javascript'),
    );
    expect(scriptResponse.body, isNotEmpty);
    expect(scriptUri.origin, indexUri.origin);
  });

  test('isolated acceptance origins can coexist with the normal app', () async {
    final normal = await BundledWebServer.start();
    addTearDown(normal.close);
    final isolated = await BundledWebServer.start(port: 0);
    addTearDown(isolated.close);
    expect(normal.entryUri.port, 39177);
    expect(isolated.entryUri.origin, isNot(normal.entryUri.origin));
    final response = await _get(isolated.entryUri.replace(fragment: ''));
    expect(response.statusLine, contains(' 200 '));
  });
}

Future<_RawResponse> _get(Uri uri) async {
  final Socket socket = await Socket.connect(uri.host, uri.port);
  socket.write(
    'GET ${uri.path} HTTP/1.0\r\nHost: ${uri.host}\r\nConnection: close\r\n\r\n',
  );
  await socket.flush();
  final List<int> bytes = await socket.fold<List<int>>(
    <int>[],
    (List<int> output, Uint8List chunk) => output..addAll(chunk),
  );
  final List<int> separator = ascii.encode('\r\n\r\n');
  final int bodyOffset = _indexOf(bytes, separator);
  final String headers = ascii.decode(bytes.sublist(0, bodyOffset));
  final List<String> lines = headers.split('\r\n');
  return _RawResponse(
    statusLine: lines.first,
    headers: lines.skip(1).join('\n').toLowerCase(),
    body: bytes.sublist(bodyOffset + separator.length),
  );
}

int _indexOf(List<int> bytes, List<int> needle) {
  for (int index = 0; index <= bytes.length - needle.length; index += 1) {
    if (bytes
        .skip(index)
        .take(needle.length)
        .toList()
        .asMap()
        .entries
        .every(
          (MapEntry<int, int> entry) => entry.value == needle[entry.key],
        )) {
      return index;
    }
  }
  throw StateError('HTTP response has no header terminator');
}

class _RawResponse {
  const _RawResponse({
    required this.statusLine,
    required this.headers,
    required this.body,
  });

  final String statusLine;
  final String headers;
  final List<int> body;
}
