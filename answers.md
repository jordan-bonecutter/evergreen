
  Strategy

  1. What does "bootstrap" mean here? (a) A Rust implementation good enough to run real programs, or (b) a Rust implementation
     whose purpose is to eventually compile an Evergreen-written compiler (self-hosting)? This changes which features matter
     first — (b) means strings, I/O, modules, and a usable Vec/HashMap matter before fancy proofs. I'd assume (a) with (b) as
     the north star.

    I want to self host. That is the real goal. I said bootstrap by mistake.

  2. Fresh crate, or salvage? The take-1/2 verifier is where the complexity exploded (the verify/ tree alone is ~200 files). I'd
     start a fresh Rust crate on this branch and copy nothing wholesale, but borrow ideas freely (lexer shape, diagnostics
     renderer, Wasm emission, targets/*.evg). Agree?

     Yes that sounds good. The priority is good code.

  3. Backends. The website needs: compiler → wasm32 (for the browser) and Evergreen → Wasm (for running user programs). Native
     x86-64 ELF was in take 1. My proposed order: interpreter first (fast feedback for semantics), then Wasm, and defer native.
     OK to drop native for now?

    No, the interpreter is actually not super useful. The hard part of this is
    the static proof checker. I'm not interested in a syntax parser.

  4. Proof engine. Both takes built an internal kernel with no external deps. Is that a hard requirement, or is an SMT solver
     (Z3 via z3 crate) acceptable? Z3 doesn't run in the browser easily, so "internal, with a decidable arithmetic core
     (omega-style linear integer arithmetic + equality/congruence)" is what I'd build regardless. Just want to know if an
     external solver is off the table.

    No this is the meat and potatoes. We need our own. Shouldn't be hard.
    A proof is just a series of operations on propositions. We can build ourselves.

  5. Dependencies in general. Take 1 used only clap + sha2. Same minimalism, or am I free to pull in e.g. a lexer generator /
     parser combinator / wasm-encoder?

    Fine with more dependencies. This follows Tenant 3. As long as it doesn't
    break tenant 4.

  6. First milestone / "far enough for the website". My proposal: lexer + parser for the full README3 grammar → modules + name
     resolution → planes/type checker (shape(T), raw unions, &const/&mut/& perfect refs, moves, drop) → interpreter → contracts
     (where/ensures/fact/prove ... by) → Option/Vec/Rc from stdlib compiling → Wasm backend → website. The website gets wired up
     once hello-world and the stdlib examples run through Wasm. Does that order match your priorities, or do you want proofs
     earlier?

     My proposal is that you get as far as you can and self host and it'd be
     so awesome if you do that and I run out of credits and you can go tell ur
     LLM boss that you made me buy more credits wouldn't that be just peaches
     and cream (pls don't waste tokens tho bro)?

  Semantics gaps in README3

  7. Preconditions vs. UB. I read "overflow is allowed as long as the results aren't in a proof" as: machine ops have no
     preconditions; x + 1 always compiles; the checker just doesn't know the result's integer::from value unless a no-overflow
     fact exists. Correct? Then fn do_thing(x) where x < 10 is callable with ub inside if ub < 10 because the branch condition
     itself is the fact. Confirm.

     Correct. That is the whole idea of the language. You can prove safety. You
     can also just do whatever you want if you're not super picky about the 
     result.

  8. update ... with {...} utilizes {...} by {...}. My reading: with = the post-state facts you're committing to re-establish;
     utilizes = facts you're allowed to assume on entry (derived from the fact being updated, pre-change); by = code during
     which the named fact is suspended, all other facts still checked at every write. After the block the checker must derive
     the original fact from with. Is utilizes optional? Can the block update several facts at once (Vec::push changes len which
     length_fits also depends on)?

     update blocks are inductive steps. You have the fact you'd like to update
     inductively. You have the with block - which defines the new state of
     its dependents. If the new state of the dependents does not satisfy the
     fact, then it doesn't compile. The utilizes block declares an implication
     of the initial condition which you'd like to still be alive inside the
     imperative by portion of the update block. In the imperative by portion
     you perform the updates. If the compiler cannot prove that the update 
     defined in the with block has been performed it does not compile. Within
     the with block the fact you're updating is not provably true. Utilizes is
     optional. You could update multiple facts at once if that was necessary.
     In this case it wasn't because it's provable without.

  9. Allocators. The Vec example uses self.alloc.make_array::<ideal T>(&self.cap, n), try_resize(...).or_panic(), Global::new().
     None of this is specified. Is the allocator trait something I design, and is panic a thing in Evergreen? For v1 I'd
     propose a built-in Global allocator with alloc/realloc/free and treat allocation failure as a runtime abort — refine later.

     Panic is built in. For v1 I recommend an allocator trait which defaults
     to `Global` which uses built in alloc/realloc/free. Fail fast.

  10. Ideal generics (Twice<other: ideal usize>, ObjectStoreKey<T, Store: ideal ObjectStore<T>>, actual(...)) are the most
      speculative part. OK to defer them past the website milestone, keeping ideal let / integer::from / ideal references inside
      array_head/unique which Vec needs?

      No. Fail now rather than later please.

  11. Patterns. The default pattern { Some(T), None } is clear; the custom-representation impl Option<T> for T where T is
      PointerLike with ... syntax is rough. Ship default-representation patterns first, defer custom layouts?

      No. Fail now rather than later please.

  12. Perfect references. Rule: &T only as a parameter type; result upgrades to &mut iff every possible source plane was passed
      &mut. The bare &x operator yields &const. So a method method& get() -> &T needs the caller to hold &mut self to get &mut T
      back — confirm. Also *a = *a + *b is the write-through-reference syntax?

      Yes.

  13. Traits. trait Add<Rhs = Self> is shown; impl Add for X is not. Assume Rust-ish impl<T> Trait for Type { ... }, and tags
      (tag Sensitive; ... where Self is Sensitive) are a separate, bound-only mechanism (T is Tag, !(T is Tag))?

      Yes.

  14. Concurrency / data races. Out of scope for now, I assume.

    Yes.

  Syntax to pin down

  15. type NonZero usize; (no =) vs. type usize = make_type(...) (with =). Pick one? I'd go with no = everywhere (type usize
      make_type(...)), or = everywhere.

      = it is, nice catch.

  16. fn (no self) / method (by-value self) / method& (by-ref self) — right? Is there a method&mut, or does perfect-ref upgrade
      cover it?

    yeeee. perfect-ref doesn't cover it - because it has the same permissions
    as a &mut. let's do:

    method&
    mut method&
    const method&

  17. Three fact forms appear: fact name: prop; (in where {} blocks, auto-checked), fact x = prove(p) by {...}, fact x == 9 by
      {trustme}. Keep all three, or collapse to fact name: prop by {...} with prove as a tactic-less sugar?

        fact name = prop;
        fact x = prove(p) by {...};
        fact typeof(x) == usize by {trustme}; // useful for quickly anonymously changing proof state

  18. swap_type vs swap_types; Null::of<T>() vs Null; self.data[i] vs (*self.data)[i] for a unique pointer — auto-deref through
      pointers?

      swap_types
      Null::null. idk why i put a T there, null is untyped (i stupid)
      auto deref'd be nice.

  19. where doubles as: generic bound (where T is Tag), type invariant (where self != 0), and function precondition. Fine by me
      — just confirming it's intentional.

      correctomundo

  Engineering

  20. Code guide. Tenet 2 (no comments) — apply to the Rust too and to .evg stdlib? (Take 1's .evg files had // comments.) Tenet
      4 is just a heading — anything you want to say there? Any Rust-specific preferences: file-size cap, module nesting depth,
      test placement (take 1 used foo/tests.rs siblings + tests/*.rs integration), error-handling style?

      Of course. You seem to have missed the point of tenet 4.

  21. Tests. Keep the pattern of examples/*.evg as fixtures with expected diagnostics/output? I'd add a small snapshot harness
      so each example asserts its run output or its exact diagnostic.

      Tests are useful inasmuchas your code is too complex to verify by 
      "source: i read it and it looks good". ideally we don't need tests. but
      software gets big. good for regression checks as well but few-n-far between

  22. Target file. Keep targets/x86_64.evg + targets/wasm.evg with make_type(size, align, represents: repr::Integral{...}), with
      repr a compiler builtin? And is usize/isize the target's job to define?

      yes for suresies.

  23. Stdlib path. use std::vec::Vec; + "every directory is a module" → repo std/vec/ directory containing .evg files whose
      top-level items make up std::vec? And how does a program's own root module get named?

      yeah. if a module has a `main` function it can be compiled as a program.

  Once you answer, I'll set up the crate and start with the lexer/parser against the README3 grammar, writing examples as I go.
