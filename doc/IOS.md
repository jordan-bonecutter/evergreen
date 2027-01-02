# iOS

`--machine aarch64/shared --platform ios/aarch64` gives an arm64 Mach-O
executable for iOS. Everything is built and tested on Linux; signing and
installing are separate steps (below).

## The file

`core/mach_o/executable.evg` writes it from an `Executable`: the libraries,
each a `Library` (`core/mach_o/library.evg`: install path and the names it
gives), the bytes of storage before the import table, and where the code
starts. It is data layout only.

| Segment | What it holds |
|---------|---------------|
| `__PAGEZERO` | 4GB unmapped, as dyld wants of an arm64 executable |
| `__TEXT` r-x | the header and load commands, `__const` (one word: how far `__DATA` is), `__text` (`start`, the code, the C entries, the data) |
| `__DATA` rw- | the runtime's storage (512 bytes), `argc`, `argv`, `envp`, then one pointer per import |
| `__LINKEDIT` r-- | bind opcodes, the symbol table, its strings; last, so a signer can append the signature |

Pages are 16KB, as on every arm64 iOS device. The type is `MH_EXECUTE` with
`MH_PIE`; the code is position independent and has no absolute pointers, so
there are no rebases. `LC_BUILD_VERSION` says iOS 14.0, SDK 17.0. `LC_MAIN`
points at `start`.

**Binds are opcodes, not chained fixups.** `LC_DYLD_INFO_ONLY` with
`SET_DYLIB_ORDINAL_IMM`, `SET_SYMBOL_TRAILING_FLAGS_IMM`, `SET_TYPE_IMM`,
`SET_SEGMENT_AND_OFFSET_ULEB`, `DO_BIND`: five opcodes and one table of
non-lazy pointers. Every dyld on arm64 (non-arm64e) still loads them, and
Apple's linker still writes them for a deployment target below iOS 15, as
this one is.
Chained fixups would rewrite every import slot with a chain and add a
starts-per-page table for no gain when nothing needs rebasing.

The compiler learned one thing: a platform may define `trailer(code_size)`,
whose bytes follow the code (`backend.evg`, 9 lines), because Mach-O wants
`__DATA` and `__LINKEDIT` after `__TEXT`. Since `__DATA` therefore moves with
the code, `start` finds it through the word in `__const`, which `header`
writes.

## The platform

`platforms/ios/aarch64/`: `image.evg` (the `Executable`, `imported`),
`names.evg` (libraries and their names), `platform.evg` (`start`, `header`,
`trailer`), `system.evg`, `variadic.evg`, `instance.evg` (the one session's address, kept in
`__DATA`). The executable loads libSystem, libobjc, Foundation, UIKit,
QuartzCore and OpenGLES, whether or not a program uses them. Nothing is a
system call: every
function is a libSystem import, with the contract the Android platform states
for the same POSIX call. `open` is variadic, and on Apple arm64 variadic
arguments go on the stack, so `variadic(function, kinds, fixed)` stores those
past `fixed` there. Darwin's constants differ (`O_CREAT` 0x200, `MAP_ANON`
0x1000, `CLOCK_MONOTONIC` 6). `random` is `getentropy`, at most 256 bytes a
call.

`start` is a C `main(argc, argv, envp)`: it keeps `argc`, `argv` and `envp`
in `__DATA`, so `argument(i)` and `variable(name)` read them, sets the
`pthread_once_t` of `platform::context` before anything else can run, and
calls `main`. Returning from `main` returns to dyld, which calls `exit`.
Every callback is a C entry (`doc/ARCHITECTURE.md`, "A shared object"),
which finds `__DATA` through the word in `__const`. The allocator's storage
is the one in `__DATA` on every thread; a C entry whose stack has no bound
runs on a stack of its own (`platform::context`).

## Objective-C

`std::objc` (in `doc/BASICS.md`) calls the runtime through libobjc imports
(`platforms/ios/objc.evg`). `objc_msgSend` is not variadic on arm64: it is
called with the method's own signature. Since words and floats use separate
registers, one shape carries every message of up to six words and four
floats besides the receiver and selector: three trusted operations differ
only in what they return (a word in `x0`, a float in `d0`, or up to four
doubles in `d0`-`d3`, which is how `CGRect` and `CGPoint` come back). What
makes them safe is the check before each send: `class_getInstanceMethod` and
`method_getTypeEncoding` give the method's types, `encoding.evg` reads them
(integers, objects, selectors, C strings, `float`, `double`, and structs of
doubles spread over float registers; pointers and blocks are refused), and
the arguments must match them kind by kind.

`Definition::method(selector, f, types)` makes `f` (`fn(receiver: usize,
selector: usize, ...)`) a method's implementation through `c_pointer`; a
function that takes the method's arguments as its `types` encode them.

## std::ui on iOS

`std::ui::ios::run::run(start)` is `main` for a `std::ui` app on iOS, as
`std::ui::android::run::run` is on Android. `main` defines three classes and
calls `UIApplicationMain`, which never returns: `EvergreenDelegate` (a
`UIResponder` and `UIApplicationDelegate`), `EvergreenView` (a `UIView` whose
`+layerClass` is `CAEAGLLayer`, with the four touch methods and
`layoutSubviews`) and `EvergreenTicker` (the target of a `CADisplayLink`).
Each of their methods is a C entry, a generic function of `M` and `A`.

| Method | What it does |
|------|--------------|
| `application:didFinishLaunchingWithOptions:` | the `UIWindow` over `UIScreen.mainScreen.bounds`, the view at `nativeScale`, its controller, the app from `start`, the font, the session (kept in `__DATA`), the display link on the main run loop |
| `layoutSubviews` | the first time, the EAGL context, framebuffer and renderbuffer on the layer and the GLES2 renderer of `std::ui::gles`; after, the renderbuffer is stored again for the new size |
| `frame:` | as Android's `FRAME`: drags, holds that are due, `Event::frame`, layout, and a draw when something changed, then `presentRenderbuffer:` |
| `touches…:withEvent:` | each `UITouch` is a pointer, its address the pointer's id, located in the view and scaled to pixels: press, move, lift; cancel loses them |
| `applicationDidEnterBackground:` / `WillEnterForeground:` | no frames are drawn in the background, where iOS kills an app that draws with GL |

The font is `font.ttf` beside the executable; `examples/ios/ipa.sh` puts
Liberation Sans there. The session has no `Driven` tasks yet (those wait on
`epoll`; iOS has `kqueue`), so its `start` is given no `Tasks` and an iOS
app starts no work beside its page.

`std::ui::gles` is shared with Android as is: `gles.evg` and the `gl_*`
handles live in `platforms/parts/gles`, a declared parent of both platforms,
and take `imported` from `platform::imports` (a one-line module on each
platform).
`platforms/parts/renderbuffer/framebuffer.evg` (shared through `platforms/ios/parents`) adds what EAGL needs and EGL did not: a
framebuffer and a renderbuffer. Metal is the next backend: the same `Batch`,
its shaders as Metal source compiled on the device by `newLibraryWithSource:`.

`examples/ios/check.sh` runs the app under the stand-ins of `tests/ios`
plus `uikit.c` (the classes above as UIKit would answer, and a
`UIApplicationMain` that launches the delegate, lays out, sends frames, a tap
on `+` and the background) and `gles.c` (GL calls logged): `expected`.

## Tested on Linux

`tests/ios/check.sh` (in `verify.sh`): `hello.evg` is compiled for iOS;
`llvm-objdump --macho` must show the lines in `wanted`; then a stand-in for
dyld and libSystem written in C (`dyld.c`, `libsystem.c`), compiled by
`clang` for arm64 Linux and run under `qemu-aarch64`, reads the file back,
checking every load command, segment, alignment and bind against the symbol
table (`summary`), maps it, binds each import to a C function that does the
Linux system call with Darwin's flags and errno convention (`open` takes its
mode from the stack, as Apple's ABI puts it), and runs it with arguments
(`expected`). `objc.c` is a stand-in Objective-C runtime: classes, metaclasses,
selectors, reference counts and an `objc_msgSend` that finds the method and
jumps to it with the argument registers untouched. `objc.evg` sends messages
with words, doubles and a `CGRect` result, is refused for wrong arguments and
missing methods, defines a class whose method is a typed C entry, and is called back
through it during a message (`objc.out`).

## An app

`examples/ios/ipa.sh COMPILER` builds `build/ios/ipa/evergreen.ipa` from
`examples/ios/main.evg` (a counter): an unsigned `Payload/Evergreen.app`
holding `Info.plist`, the executable and `font.ttf`. `examples/ios/check.sh`
checks its layout and runs it under the stand-ins.

Signing and installing from Linux, with an Apple ID (free: 7 days) or a paid
account, one of:

- **Sideloader** (Dadoum): signs with the Apple ID and installs over USB.
- **xtool** (xtool-org): Xcode's replacement for Linux, signs through Apple
  Developer Services and installs.
- **SideServer** for Linux, with SideStore on the device, refreshes it.
- **theos** builds and packages; its `ldid` signs.

Each adds `LC_CODE_SIGNATURE` in the room after the load commands and appends
the signature to `__LINKEDIT`.
