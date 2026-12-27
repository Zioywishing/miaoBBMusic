# Rust and the MBX runtime call host methods by name through JNI, including
# private callbacks with no Java callers. Preserve the host ABI in its entirety.
-keep class com.miaobili.lim.** { *; }
-keep class dev.lim.input.** { *; }
-keep interface com.miaobili.extension.AudioEffect { *; }
