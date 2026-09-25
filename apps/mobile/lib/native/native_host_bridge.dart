abstract interface class NativeHostBridge {
  Future<String> handleEnvelope(String requestJson);
  Future<void> dispose();
}
