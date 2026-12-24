# An Android activity with no Java

`main.evg` is a whole app: Android's `NativeActivity` loads `libmain.so`,
calls `ANativeActivity_onCreate`, and from then on calls back through the
doors the program handed it. On each frame it clears the window to a colour
that drifts from blue to orange.

```sh
./examples/android/check.sh build/stage2      # compile, check the object, run it against a stand-in for Android under qemu-aarch64
./examples/android/apk.sh build/stage2        # build/android/apk/evergreen.apk for arm64-v8a
adb install -r build/android/apk/evergreen.apk
adb shell am start -n dev.evergreen.example/android.app.NativeActivity
adb logcat -s evergreen
```

`apk.sh` needs the Android SDK's build tools (`aapt2`, `aapt`, `zipalign`,
`apksigner`, so a `java` on the path) under `$ANDROID_HOME` or
`~/Android/Sdk`, and signs with the debug keystore. No NDK is used.

`emulator.sh build/stage2 [serial]` runs the same program on an x86_64
emulator: it puts an `x86_64-android` platform together under `build/` from
`platforms/x86_64-linux/shared` and the activity's declarations, since no
such platform is kept in the tree.

The mechanism is in `doc/ARCHITECTURE.md`, "A shared object".
