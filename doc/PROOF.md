# Proofs and Facts

Evergreen lets you, the programmer, prove facts about your code. This is a 
powerful and dangerous weapon. Let's see some examples.

```evg
fn foo(cond: bool) -> usize 
    ensures cond => result == 3
{
    if cond { 3 } else { rand::random() }
}
```

The most common way you'll interact with proofs and facts in Evergreen is with
`where` and `ensures` clauses. These clauses impose facts which the compiler
must be able to prove before (`where` clause) or after (`ensures` clause)
a function is called.

In the above example we see an `ensures` clause which says that if the `cond`
passed into `foo` is `true` then the result must be 3. Evergreen won't compile
if it couldn't prove that `ensures` clause.

The `ensures` clause also gives us a fact we can use after the function has
returned. Consider this:

```evg
fn baz(x: usize) where x == 3 {}

fn bar() -> usize {
    let b = rand::bool();
    let y = foo(b); @1

    prop y_is_3_if_b: b => y == 3;
    prove(y_is_three_if_b) by {
        @1
        foo::ensures;
        nomut(@1, y, b);
    };

    if b { @2
        prove(y == 3) by {
            y_is_three_if_b;
            nomut(@1, y, b);
            @2 => b;
            unconditional(b, y_is_three_if_b);
        };
        baz(y);
    }
}
```

In order to prove things we often need to leave markers in the code. Markers
start with an `@` symbol and may contain numbers, letters, and underscores.
Markers are scoped and refer to events in the code. For instance in the above 
example `@1` is the event when `y` is assigned to `foo(b)`.
