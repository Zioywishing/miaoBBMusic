class HostConfig {
  const HostConfig({required this.webUri, required this.sourceMode});

  final Uri webUri;
  final String sourceMode;

  factory HostConfig.fromEnvironment() {
    const String baseUrl = String.fromEnvironment(
      'MIAOBB_WEB_URL',
      defaultValue: 'asset:///assets/web/index.html#/search',
    );
    return HostConfig(webUri: resolve(baseUrl), sourceMode: 'bilibili');
  }

  static Uri resolve(String baseUrl) {
    final Uri base = Uri.parse(baseUrl);
    if (base.scheme == 'asset') return base;
    return base.replace(
      queryParameters: <String, String>{
        ...base.queryParameters,
        'host': 'mobile',
      },
    );
  }

  bool get isBundledAsset => webUri.scheme == 'asset';

  String get assetPath =>
      webUri.path.startsWith('/') ? webUri.path.substring(1) : webUri.path;
}
