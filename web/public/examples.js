export const examples = {
  hello: `use std::io::println;

fn main() {
    println("Hello, Evergreen!");
}
`,
  nonzero: `type NonZero = usize where self != 0;

impl NonZero {
    fn new(x: usize) -> Self
        where x != 0
    {
        NonZero(x)
    }
}

fn main() -> usize {
    let my_nonzero = NonZero::new(10);
    0
}
`,
  error: `// Try a smaller input to satisfy the precondition.
fn increment(n: usize) -> usize
    where n < usize::MAX
    ensures result == n + 1
{
    n + 1
}

fn main() -> usize {
    increment(usize::MAX)
}
`,
  vec: `use std::vec::Vec;

fn main() -> usize {
    let numbers = Vec::<usize>::new();
    numbers.push(20);
    numbers.push(22);
    // get requires idx < length; the pushes prove it.
    *numbers.get(0) + *numbers.get(1)
}
`,
  result: `use std::io::println;
use std::result::Result;

fn halve(n: usize) -> Result<usize, ()>
    ensures match result {
        Ok(half) => n % 2 == 0 && half == n / 2,
        Err(_) => n % 2 != 0,
    }
{
    if n % 2 == 0 { Result::Ok(n / 2) } else { Result::Err(()) }
}

fn main() -> usize {
    let outcome = halve(84);
    if outcome is Err {
        println("odd input");
        return 0;
    }
    // Extracting the payload needs proof that the variant is Ok.
    outcome as Ok
}
`,
  utf8: `use std::io::println;
use std::str::Utf8;
use std::string::String;

fn main() -> usize {
    // Literals are known to be valid; other bytes go through the validator.
    let checked = Utf8::validate("héllo → wörld ✓");
    if checked is Err {
        println("invalid");
        return 1;
    }
    let text = String::from(checked as Ok);
    text.push_str(" has ");
    text.push_usize(text.len());
    text.push_str(" bytes");
    println(text.as_str());
    0
}
`,
};
