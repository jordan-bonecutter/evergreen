# Compiler Architecture

The compiler is very generic. It supports 3 types of backends:

- Register machines (modern CPUs)
- Stack machines (WASM)
- Transpilers

Each of these define the basic types they support (should be the types defined
in BASICS.md, otherwise the program probably won't compile due to missing 
types). Then it defined operations on those basic types and how to emit them.
From this the compiler can generate code.
