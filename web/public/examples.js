export const examples = {
  hello: `fn main() {
	print("Hello, Evergreen!\\n");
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

fn main() {
	let my_nonzero = NonZero::new(10);
	print("{my_nonzero.into_usize()}\\n");
}
`,
  error: `fn increment(n: usize) -> usize
	where n < usize::MAX
	ensures result == n + 1
{
	n + 1
}

fn main() {
	print("{increment(usize::MAX)}\\n");
}
`,
  vec: `fn main() {
	let numbers = Vec<usize>::new();
	numbers.push(20);
	numbers.push(22);
	print("{numbers[0] + numbers[1]}\\n");
}
`,
  result: `fn halve(n: usize) -> Result<usize, ()>
	ensures result is Ok => (result as Ok) == n / 2
{
	if n % 2 == 0 { Result::Ok(n / 2) } else { Result::Err(()) }
}

fn main() {
	let outcome = halve(84);
	if outcome is Err {
		print("odd input\\n");
		return;
	}
	print("{outcome as Ok}\\n");
}
`,
  utf8: `use std::utf8::view::Utf8View;

fn main() -> Result<(), String> {
	let checked = Utf8View::validate("héllo → wörld ✓");
	if checked is Err {
		return Result::Err("invalid");
	}
	let text = checked as Ok;
	print("{text} has {text.len} bytes\\n");
	Result::Ok(())
}
`,
};

// What the compiler says of the examples written to be refused; web/check.sh holds it to this.
export const refusals = {
  error: "main.evg:9:19: cannot prove `n < usize::MAX` for `increment`; it is false here: `n` == 4294967295\n",
};
