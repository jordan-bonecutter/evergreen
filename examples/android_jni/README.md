# Java from Evergreen, with no Java

`main.evg` is an Android app with no `.java` file and no dex in its APK. When
the activity is created it

- reads `android.os.Build.MODEL` and calls `getPackageName()`,
- asks for a class that does not exist and gets the exception as a `Result`,
- shows a `Toast`,
- checks and requests the camera permission,
- posts two `Runnable`s to the main `Handler`; Java calls each back into
  Evergreen.

The callbacks need a Java class with `native` methods. `std::jni::dex` writes
its dex file while the program compiles (`std::jni::callbacks::CALLBACK`, about
730 bytes inside `libmain.so`), and `Callbacks::load` hands it to
`InMemoryDexClassLoader` and registers `ran` and `invoked` as its natives, each
a typed C entry (`c_pointer`), so Android 8 (API 26) is the oldest that runs
this.

```sh
./examples/android_jni/check.sh build/stage2                    # compile for arm64, read the dex files back with dexdump
./examples/android_jni/apk.sh build/stage2                      # build/android_jni/apk/evergreen.apk for arm64-v8a
./examples/android_jni/emulator.sh build/stage2 emulator-5554   # run on an x86_64 emulator and print its log
```

```
I evergreen: model sdk_gphone64_x86_64
I evergreen: package dev.evergreen.jni
I evergreen: missing failed: java.lang.NoClassDefFoundError: Class not found using the boot class loader; no stack trace available
I evergreen: toast shown
I evergreen: permission was -1, asked
I evergreen: posted two runnables
I evergreen: ran 41
I evergreen: invoked 42
I evergreen: through run
```

`listener.evg` writes a `NotificationListenerService` with its own `<init>`, and
`started.evg` a class with a `<clinit>`; `check.sh` reads both back too.

`doc/BASICS.md` lists `std::jni`.
