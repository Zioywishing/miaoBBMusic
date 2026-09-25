# miaoBBMusic Mobile

Flutter Android shell for the shared Vue SPA. Production builds always load the
SPA from `assets/web/` and dispatch every application request to the Rust Native
Host through Dart FFI.

## Checks

```bash
flutter analyze
./tool/test.sh
```

`tool/test.sh` compiles the desktop test library with Rust's `test-fixtures`
feature and exposes it only to Flutter integration tests. Test doubles and the
fixture entry point live outside `lib/` and are not packaged by a production
build.

## Prepare and build

Build `apps/web/dist` first, then copy the immutable Web release output:

```bash
./tool/prepare-web-assets.sh
```

Android release signing must be provided explicitly:

```bash
MIAOBB_ANDROID_STORE_FILE=/absolute/path/release.jks \
MIAOBB_ANDROID_STORE_PASSWORD=... \
MIAOBB_ANDROID_KEY_ALIAS=... \
MIAOBB_ANDROID_KEY_PASSWORD=... \
./tool/build-release.sh
```

Release builds compile Rust without any feature flags. They fail rather than
falling back to debug signing or a fixture Native source.

## CDP acceptance

The deterministic all-page suite uses a dedicated test-only Flutter entry point
and Rust fixture feature:

```bash
./tool/build-fixture-apk.sh
adb install -r -d -t build/app/outputs/flutter-apk/app-profile.apk
./tool/start-emulator-cdp.sh
npm run test:cdp
```

For a release candidate, build with `--dart-define=MIAOBB_ENABLE_CDP=true`,
forward its WebView DevTools socket to port 9225, then run:

```bash
npm run test:cdp:live
```

The final store APK must be rebuilt without `MIAOBB_ENABLE_CDP`; WebView
debugging is disabled by default in release mode.
