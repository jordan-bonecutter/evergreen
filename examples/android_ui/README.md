# The dashboard on Android

`examples/ui/dashboard` drawn with GLES2 by `NativeActivity`, answering taps,
with no Java and no bundled font. `live/live.evg` holds it in a page of its own
(`Node::map`): its speed goes up every 2 s by a `std::async` sleep, and a
digit on stdin chooses a tab, a swipe left the next one, and a hold stops the
speed, which falls to 0 by `on_frame`. See "Android" in `doc/UI.md`.

```sh
./examples/android_ui/check.sh build/stage2      # arm64 libmain.so against a stand-in for Android under qemu-aarch64
./examples/android_ui/apk.sh build/stage2        # build/android_ui/apk/evergreen.apk for arm64-v8a
./examples/android_ui/emulator.sh build/stage2 emulator-5582   # the x86_64 build, installed and started there
```

The scripts are `examples/android`'s, given this directory; they need what
those need.
