#!/usr/bin/env bash
# Host-side integration test for the actual JNI loader and native providers.
# Requires a Linux JDK and C/C++ compilers. No device, media or Android SDK.
set -euo pipefail
cd -- "$(dirname -- "$0")"
src=../../../shells/android/app/src/mbxlab
jdk=${JAVA_HOME:-"$(dirname "$(dirname "$(readlink -f "$(command -v javac)")")")"}
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/android/os"
cat > "$work/android/log.h" <<'H'
#define ANDROID_LOG_ERROR 6
static inline int __android_log_print(int level, const char *tag, const char *format, ...) {
    (void)level; (void)tag; (void)format; return 0;
}
H
cat > "$work/android/os/OperationCanceledException.java" <<'JAVA'
package android.os;
public final class OperationCanceledException extends RuntimeException {
    public OperationCanceledException(String message) { super(message); }
}
JAVA
common=(-Wall -Wextra -Werror -fPIC -shared -O2 -I../../mbx)
"${CC:-cc}" -std=c17 "${common[@]}" -I"$work" -I"$jdk/include" -I"$jdk/include/linux" \
    "$src/cpp/runner.c" -ldl -lm -o "$work/runner.so"
"${CC:-cc}" -std=c17 "${common[@]}" probe.c -o "$work/probe.so"
"${CC:-cc}" -std=c17 "${common[@]}" -DSHORT_TABLE probe.c -o "$work/shortTable.so"
"${CC:-cc}" -std=c17 "${common[@]}" -DINVALID_ABI probe.c -o "$work/invalid.so"
for kind in prism dual task; do
    srcfile="fixtures/$kind.cpp"
    if [[ $kind == prism ]]; then srcfile=mbx.cpp; fi
    "${CXX:-c++}" -std=c++17 "${common[@]}" -fno-exceptions -fno-rtti -pthread \
        "../../examples/prism/$srcfile" -o "$work/$kind.so"
done
# Pull the real service declarations into the JDK harness, so a JNI signature
# change cannot silently leave this test exercising an obsolete entry point.
sed -n '/private static native long open/,/private static native void destroy/p' \
    "$src/java/com/miaobili/lim/MbxService.java" > "$work/native.txt"
sed "/NATIVE_DECLARATIONS/r $work/native.txt" MbxService.java.in > "$work/MbxService.java"
"$jdk/bin/javac" -d "$work" "$work/MbxService.java" "$work/android/os/OperationCanceledException.java"
"$jdk/bin/java" -Xcheck:jni -ea -cp "$work" com.miaobili.lim.MbxService "$work"

# Compile the playback policy unchanged. Only OS calls, the decoder source and
# the transport are substituted, with deterministic sequences of window states.
main=../../../shells/android/app/src/main/java/com/miaobili/lim
cat > "$work/CancellationSignal.java" <<'JAVA'
package android.os;
public final class CancellationSignal { public void cancel() {} }
JAVA
cat > "$work/Log.java" <<'JAVA'
package android.util;
public final class Log { public static int i(String tag, String message) { return 0; } }
JAVA
cat > "$work/UnstableApi.java" <<'JAVA'
package androidx.media3.common.util;
public @interface UnstableApi {}
JAVA
cp WindowPolicy.java.in "$work/WindowPolicy.java"
"$jdk/bin/javac" -d "$work" "$work/WindowPolicy.java" "$work/CancellationSignal.java" \
    "$work/Log.java" "$work/UnstableApi.java" "$main/StemMixer.java" "$main/StemMix.java"
timeout 15 "$jdk/bin/java" -ea -cp "$work" com.miaobili.lim.WindowPolicy

"$jdk/bin/javac" -d "$work" "$main/MbxFrameCadence.java" "$main/MbxFrameInput.java" \
    "$main/MbxFramePacing.java" CadenceTest.java FrameInputTest.java
"$jdk/bin/java" -ea -cp "$work" com.miaobili.lim.CadenceTest
"$jdk/bin/java" -ea -cp "$work" com.miaobili.lim.FrameInputTest
