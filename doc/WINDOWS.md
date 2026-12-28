# Windows

`--machine x86_64 --platform x86_64-windows` gives a Windows x64 console
executable (`x86_64/v3` works too). Everything is built and tested on
Linux; no Windows machine has run it yet.

## The file

`core/pe/executable.evg` writes it from an `Executable`: the libraries, each
a `Library` (`core/pe/library.evg`: the DLL's name and the names it gives),
the bytes of storage before the import table, where the code starts and the
stack size. It is data layout only, as `core/mach_o` is.

| RVA | What it holds |
|-----|---------------|
| `0` | the MZ stub (only `e_lfanew`), `PE\0\0`, the COFF header, the PE32+ optional header, one section header |
| `0x1000` | the one section `.text`, read-write-execute as the Linux ELF's one segment is: the runtime's storage (512 bytes), the argument and environment cache (4 words), the import descriptors, the lookup table, the import address table, the hint/name entries and the DLL names |
| `0x2000` | the code: `start` first, then the program and its data |

The image is fixed at `0x400000` with `IMAGE_FILE_RELOCS_STRIPPED` and no
`DYNAMIC_BASE`: the code has no absolute pointers but the import slots,
which are called as `call [abs32]`, so there is nothing to relocate. File
offsets equal RVAs. The file ends padded to the 512-byte file alignment by
`trailer`. Subsystem console, Windows Vista or later. The stack is 8 MiB,
reserved and committed whole, so a frame larger than a page needs no
probing (Windows grows a stack only through its guard page).

## The platform

`platforms/x86_64-windows/`: `image.evg` (the `Executable`, `imported`),
`names.evg` (KERNEL32.dll and its 18 names), `platform.evg` (`start`,
`header`, `trailer`), `win64.evg` (the calling convention), `kernel32.evg`
(each import as an operation), `system.evg` (what `std` calls), `wide.evg`
and `wide_path.evg` (UTF-8 to UTF-16 and back), `command_line.evg`,
`listing.evg`, `state.evg`, `zone.evg`. Only KERNEL32.dll is imported.

| std | Windows |
|-----|---------|
| `print`, `eprint`, reading 0 | fds 0, 1, 2 are `GetStdHandle`; `WriteFile`, `ReadFile` (a broken pipe reads as the end) |
| `std::fs` read, write, append, rename, remove, make, size | `CreateFileW` (create is `CREATE_ALWAYS`, append is `FILE_APPEND_DATA` with `OPEN_ALWAYS`), `MoveFileExW` replacing, `DeleteFileW`, `CreateDirectoryW`, `GetFileSizeEx` |
| `std::fs::list_directory`, `is_directory` | a directory opens with `FILE_FLAG_BACKUP_SEMANTICS` and must have the directory attribute (`FileBasicInfo`); `getdents64` is `GetFileInformationByHandleEx(FileFullDirectoryInfo)` rewritten as Linux records, so `std` is unchanged |
| `Timestamp::now`, `Instant::now` | `GetSystemTimeAsFileTime` less 1601–1970; `QueryPerformanceCounter` over `QueryPerformanceFrequency` |
| the heap | `VirtualAlloc` committed read-write pages |
| `argument(i)`, `variable(name)` | `GetCommandLineW` split as the C runtime splits it; `GetEnvironmentStringsW`; both turned to UTF-8 once and kept |
| `exit`, returning from `main` | `ExitProcess` |

Paths are UTF-8 in `std` and UTF-16 at the call: `wide` refuses bytes that
are not UTF-8, `narrow` turns a lone surrogate into U+FFFD. Errors are the
negated `GetLastError()`. `random` fails (no kernel32 source: the next DLL
is `bcryptprimitives.dll`'s `ProcessPrng`), time zones are
`NO_SYSTEM_ZONE`, `read_link` fails.

**The calling convention** costs no compiler or machine change. Evergreen
keeps its own convention inside the program; only a call to KERNEL32 is
Win64, and that is `imported_call(slot, kinds)` in `win64.evg`: the first
four arguments in `rcx`, `rdx`, `r8`, `r9` or `xmm0`–`xmm3` by position,
the rest pinned to spare registers and pushed, the stack aligned to 16,
32 bytes of shadow space, `call [slot]`, and the clobbers Win64 allows
(`rax`, `rcx`, `rdx`, `r8`–`r11`, `xmm0`–`xmm5`). The callee-saved
`xmm6`–`xmm15` only matter when Windows calls Evergreen: `start` never
returns (it calls `ExitProcess`), so nothing is saved yet. A window
procedure or a thread's start routine is passed as a typed C entry,
`c_pointer(f)` (`doc/ARCHITECTURE.md`, "A shared object"), once the platform
has a Win64 `entry`: the same wrapper `machines/x86_64/shared/foreign.evg`
writes for System V, saving `rbx`, `rbp`, `rdi`, `rsi`, `r12`–`r15` and
`xmm6`–`xmm15` and taking the arguments from `rcx`, `rdx`, `r8`, `r9`.

**What is trusted** (`grep trustme platforms/x86_64-windows`): eleven
KERNEL32 operations whose contract any caller may rely on (`ExitProcess`,
`GetStdHandle`, `GetLastError`, `WriteFile`, `CloseHandle`,
`GetFileSizeEx`, `GetFileInformationByHandleEx`, `VirtualAlloc`, both
counters, `GetSystemTimeAsFileTime`); four one-line calls that pass a
`WidePath` (whose fact says it ends in a zero unit) to `CreateFileW`,
`CreateDirectoryW`, `DeleteFileW`, `MoveFileExW`; `read`, whose `ensures`
says what `ReadFile` filled; `copied`, which reads the command line or the
environment block up to its zeros; `kept`, which leaks the UTF-8 block and
lays out its pointers; and the two cache words. Splitting, UTF-8 and
UTF-16, the directory records and the error mapping are proven code. Plus
the bytes of `start`, as on Linux.

`runtime` is a fixed address, so there is one heap: threads need their own
(a TLS slot through `gs`) before `std::thread` can run here.

## Tested on Linux

`tests/windows/check.sh` (in `verify.sh`): `hello.evg` and `system.evg` are
compiled for Windows, `hello.evg` also for `x86_64/v3`; `llvm-readobj` must
show the lines in `wanted`. Then `loader.c`, a stand-in for the Windows
loader and KERNEL32 compiled by the system `cc`, reads the file back
(signature, machine, one read-write-execute section whose file bytes match
its address, sizes, alignment, only the import directories, the address
table a copy of the lookup table, only KERNEL32.dll, every name one it
has: `summary`), maps it at its base, binds each import and calls the entry
point as Win64 does. Each KERNEL32 function is C with `ms_abi`, behind a
trampoline that refuses a misaligned stack, fills the shadow space with
`0xCC` before the call and every volatile register with garbage after it,
so a wrong convention or clobber list fails the run. `system.evg` makes,
writes, appends, reads, sizes, renames, lists (a non-ASCII name), removes,
reads stdin, reads quoted arguments and a variable, allocates 50 MB and
reads both clocks (`system.out`); `line.out` checks the command-line
splitting on backslashes and quotes. When `wine` is installed, `hello.exe`
also runs under it; this machine has none.

## What Linux-only std needs on Windows

| Module | Class | Windows work |
|--------|-------|--------------|
| `std::io`, `std::fs`, `std::time::{Timestamp, Instant}`, `std::env`, the heap | portable, done | above |
| `std::random` (and `uuid`, TLS keys) | portable with one platform op | `ProcessPrng` in `bcryptprimitives.dll` (a second library; the PE writer already takes several) |
| `std::time::tz` system zone | portable with one platform op | `GetDynamicTimeZoneInformation` and the CLDR Windows-to-IANA table |
| `std::x509` system roots | portable with one platform op | `crypt32` `CertOpenSystemStoreW("ROOT")` instead of the `/etc` bundles |
| `std::mem::shared_memory` | real Win32 work, small | `CreateFileMappingW`, `MapViewOfFile`; pagefile-backed sections |
| `std::net` (TCP, UDP, DNS) | real Win32 work | Winsock (`ws2_32.dll`: `WSAStartup`, `socket`, `connect`, `WSASend`…); DNS through the existing resolver over UDP, the servers from `GetNetworkParams` (`iphlpapi`) |
| `std::tls::connect`, `std::http`, `std::web::serve` | follow `std::net` and the reactor | no Windows code of their own |
| `std::process` | real Win32 work | `CreateProcessW` with a quoted command line, `CreatePipe` and `STARTUPINFO` handles for the pipes, `WaitForSingleObject`, `GetExitCodeProcess`, `TerminateProcess` |
| `std::thread`, `std::sync`, `std::region`, `std::kernel` | real Win32 work | `CreateThread` with a committed stack, a per-thread heap through a TLS slot, the start routine a typed C entry (`c_pointer`); `WaitOnAddress`/`WakeByAddressSingle` (`api-ms-win-core-synch`) where Linux uses a futex; the atomics are the machine's and carry over |
| `std::epoll` (the reactor under net and http) | Linux by nature | I/O completion ports (`CreateIoCompletionPort`, `GetQueuedCompletionStatusEx`); readiness-style code fits `WSAPoll` first, completion-style is the real sibling |
| `std::wayland`, `std::x11`, `std::ui::{wayland, x11}`, `std::segment` | Linux by nature | Win32 windows (`user32` `CreateWindowExW`, the window procedure a typed C entry), drawing through GDI `StretchDIBits` for the software renderer, then DXGI/Direct3D 11 or WGL; DWM composes |
| `std::audio::pulse` | Linux by nature | WASAPI (`IAudioClient`, `IAudioRenderClient`, COM) |
