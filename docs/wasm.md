# WebAssembly target

```sh
cargo run -- build examples/hello.evg --target targets/wasm32.evg -o hello.wasm
cargo run -- run examples/hello.evg --target targets/wasm32.evg
```

`run` on the wasm32 target executes the module with Node and the console host
built into the compiler. Without `-o`, Wasm builds replace `.evg` with `.wasm`.

Both targets share one lowering. The verifier runs first, then the program is
lowered to a small structured frame IR, and `src/codegen/x86.rs` or
`src/codegen/wasm.rs` encodes that IR. Every value lives in a shadow stack in
linear memory, `usize` is 64 bits on both targets, and frames follow the same
layout, so a program that runs natively runs identically in the browser.

`targets/wasm32.evg` defines the machine types and the address of the runtime
page. `std/sys/wasm32.evg` is the system layer: `write` becomes the host import
`evergreen.console_write(count: i64, pointer: i64) -> i64`, the allocator's
`arena_base` and `reserve` grow linear memory, and file system calls return
`ENOSYS`. Programs that only use `std::io`, `std::string`, `std::vec`,
`std::rc` and `std::result` run unchanged on both targets.

Modules export `main() -> i64` and `memory`. Boolean results are 0/1 and unit
is 0. Interpret unsigned results with `BigInt.asUintN(64, value)` in JavaScript.
A panic traps with `unreachable`. See `web/public/runtime.js` for a reusable
host that also caps console output.

## Compiler in the browser

The compiler itself builds for `wasm32-unknown-unknown` without the `cli`
feature. The standard library and target files are embedded at build time
(`build.rs`), and `evergreen::web::compile` returns the metadata JSON and the
module bytes that the playground expects. `web/compiler` wraps that function in
the buffer ABI used by `web/public/worker.js`.
