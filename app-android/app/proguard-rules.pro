# What R8 must not remove or rename in release builds: what's found by name while the app runs.
# MapLibre and AndroidX bring their own rules; these are for the core's bindings (UniFFI), which
# reach the core through JNA. Each rule keeps its classes out of R8's reach, and Google Play asks for
# a share that's within it: `gradlew analyzeReleaseR8Config` shows what each one costs.

# JNA's native half finds its Java half by name, and its own reflection reads the rest. It has no
# rules of its own (github.com/java-native-access/jna, FrequentlyAskedQuestions, "JNA on Android").
-keep class com.sun.jna.** { *; }
# For desktop windows; Android has no AWT.
-dontwarn java.awt.**

# The bindings' structures, whose fields JNA matches with the core's by name and order, and the
# functions the core calls back.
-keep class * extends com.sun.jna.Structure { *; }
-keep class * extends com.sun.jna.Callback { *; }
