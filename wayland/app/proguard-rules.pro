# the Rust core calls into these classes by name (JNI), and they declare the native methods
-keep class com.termux.wayland.** { *; }
-dontwarn **
