import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

class BundledWebServer {
  BundledWebServer._(this._server);

  static const String _assetRoot = 'assets/web';
  final HttpServer _server;

  Uri get entryUri => Uri(
    scheme: 'http',
    host: InternetAddress.loopbackIPv4.address,
    port: _server.port,
    path: '/index.html',
    fragment: '/search',
  );

  static Future<BundledWebServer> start({int port = 39177}) async {
    final HttpServer server = await HttpServer.bind(
      InternetAddress.loopbackIPv4,
      port,
      shared: false,
    );
    final BundledWebServer bundledServer = BundledWebServer._(server);
    unawaited(bundledServer._serve());
    return bundledServer;
  }

  Future<void> _serve() async {
    await for (final HttpRequest request in _server) {
      unawaited(_handle(request));
    }
  }

  Future<void> _handle(HttpRequest request) async {
    final String path = request.uri.path == '/'
        ? 'index.html'
        : request.uri.path.substring(1);
    if ((request.method != 'GET' && request.method != 'HEAD') ||
        path.contains('..') ||
        path.contains(r'\')) {
      request.response.statusCode = HttpStatus.badRequest;
      await request.response.close();
      return;
    }

    try {
      final ByteData asset = await rootBundle.load('$_assetRoot/$path');
      request.response.headers.contentType = _contentType(path);
      request.response.headers.set(
        HttpHeaders.cacheControlHeader,
        path.startsWith('assets/')
            ? 'public, max-age=31536000, immutable'
            : 'no-cache, no-store, must-revalidate',
      );
      request.response.contentLength = asset.lengthInBytes;
      if (request.method == 'GET') {
        request.response.add(
          asset.buffer.asUint8List(asset.offsetInBytes, asset.lengthInBytes),
        );
      }
    } on FlutterError {
      request.response.statusCode = HttpStatus.notFound;
    } finally {
      await request.response.close();
    }
  }

  Future<void> close() => _server.close(force: true);

  static ContentType _contentType(String path) {
    if (path.endsWith('.html')) return ContentType.html;
    if (path.endsWith('.wasm')) return ContentType('application','wasm');
    if (path.endsWith('.js') || path.endsWith('.mjs')) {
      return ContentType('application', 'javascript', charset: 'utf-8');
    }
    if (path.endsWith('.css')) {
      return ContentType('text', 'css', charset: 'utf-8');
    }
    if (path.endsWith('.svg')) return ContentType('image', 'svg+xml');
    if (path.endsWith('.json')) return ContentType.json;
    if (path.endsWith('.png')) return ContentType('image', 'png');
    if (path.endsWith('.jpg') || path.endsWith('.jpeg')) {
      return ContentType('image', 'jpeg');
    }
    if (path.endsWith('.webp')) return ContentType('image', 'webp');
    return ContentType.binary;
  }
}
