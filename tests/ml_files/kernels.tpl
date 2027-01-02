use std::ml::{
	blocked::blocked_each,
	each::{activated, difference, joined, mapped, mapped_singly, product, quotient, raised, rectified, root, sum},
	layers::{affine, biased, multiplied, normalized, recurrent, tapped},
	math::ln,
	moves::{copied, filled, gathered, laid, summed},
	tensor::Tensor,
	weights::Weights,
};

/// A tensor of six numbers, 0 to 5.
fn counted() -> Tensor(6) {
	let made = Tensor(6)::new();
	for i in 0..6 {
		made.values[i] = i.into_u32().into_f32();
	}
	made
}

fn moves() {
	let a = counted();
	let b = Tensor(6)::new();
	gathered(6, 0, 1, 0, 1, 0, 3, 1, 2, 3)(&a, &mut b);
	print("transposed {b.values[0]} {b.values[1]} {b.values[2]} {b.values[3]} {b.values[4]} {b.values[5]}\n");
	let part = Tensor(2)::new();
	gathered(6, 4, 1, 0, 1, 0, 1, 0, 2, 1)(&a, &mut part);
	print("sliced {part.values[0]} {part.values[1]}\n");
	let spread = Tensor(6)::new();
	gathered(2, 0, 1, 0, 1, 0, 3, 0, 2, 1)(&part, &mut spread);
	print("spread {spread.values[0]} {spread.values[1]} {spread.values[4]} {spread.values[5]}\n");
	let c = Tensor(12)::new();
	laid(12, 2, 2, 3, 6)(&a, &mut c);
	print("laid {c.values[1]} {c.values[2]} {c.values[4]} {c.values[8]} {c.values[10]} {c.values[11]}\n");
	let s = Tensor(2)::new();
	summed(2, 3, 1)(&a, &mut s);
	let down = Tensor(3)::new();
	summed(1, 2, 3)(&a, &mut down);
	print("summed {s.values[0]} {s.values[1]} {down.values[0]} {down.values[2]}\n");
	let f = Tensor(3)::new();
	let ones: Weights = @ONE23@;
	filled(3)(ones, &mut f);
	let g = Tensor(3)::new();
	copied(3)(&f, &mut g);
	print("filled {g.values[0]} {g.values[2]}\n");
}

fn each() {
	let a = Tensor(7)::new();
	let b = Tensor(7)::new();
	let c = Tensor(7)::new();
	for i in 0..7 {
		a.values[i] = i.into_u32().into_f32() - 3.0;
		b.values[i] = 0.5;
	}
	joined(7, sum)(&a, &b, &mut c);
	print("sum {c.values[0]} {c.values[6]}\n");
	joined(7, difference)(&a, &b, &mut c);
	print("difference {c.values[0]} {c.values[6]}\n");
	joined(7, product)(&a, &b, &mut c);
	print("product {c.values[0]} {c.values[6]}\n");
	joined(7, quotient)(&a, &b, &mut c);
	print("quotient {c.values[0]} {c.values[6]}\n");
	mapped(7, rectified)(&a, &mut c);
	print("rectified {c.values[0]} {c.values[3]} {c.values[6]}\n");
	raised(7, 3)(&a, &mut c);
	print("cubed {c.values[0]} {c.values[6]}\n");
	for i in 0..7 {
		b.values[i] = 2.25;
	}
	mapped_singly(7, root)(&b, &mut c);
	print("root {c.values[0]} {c.values[6]}\n");
	activated(7, "Sigmoid")(&a, &mut c);
	let worst = (c.values[0] - 0.047425873).abs().max((c.values[3] - 0.5).abs());
	worst = worst.max((c.values[6] - 0.952574127).abs());
	activated(7, "Tanh")(&a, &mut c);
	worst = worst.max((c.values[0] + 0.995054754).abs()).max((c.values[4] - 0.761594156).abs());
	mapped_singly(7, ln)(&b, &mut c);
	worst = worst.max((c.values[5] - 0.810930216).abs());
	print("sigmoid, tanh, ln within 0.000001: {worst < 0.000001}\n");
}

fn layers() {
	let a = counted();
	let ones: Weights = @ONES9@;
	let none: Weights = @NONE3@;
	let tiny: Weights = @TINY@;
	let one: Weights = @ONE@;
	let n = Tensor(6)::new();
	normalized(2, 3)(&a, ones.slice(0, 12), none, tiny, &mut n);
	print("normalized {n.values[1]} {(n.values[0] + 1.2247448).abs() < 0.000001} {(n.values[5] - 1.2247448).abs() < 0.000001}\n");
	let v = Tensor(6)::new();
	biased(1, 6)(one, &mut v);
@TAPS@	print("convolved {v.values[0]} {v.values[1]} {v.values[2]} {v.values[3]} {v.values[4]} {v.values[5]}\n");
	let m = Tensor(4)::new();
	multiplied(1, 1, 2, 3, 2)(&a, ones.slice(0, 24), none.slice(0, 8), &mut m);
	print("multiplied {m.values[0]} {m.values[3]}\n");
	affine(2, 3, 2)(&a, ones.slice(0, 24), ones.slice(0, 8), &mut m);
	print("affine {m.values[0]} {m.values[3]}\n");
	let stacked = Tensor(2)::new();
	let two: Weights = @TWO@;
	multiplied(1, 2, 1, 3, 1)(&a, two, none.slice(0, 4), &mut stacked);
	print("stacked {stacked.values[0]} {stacked.values[1]}\n");
}

/// A layer of two directions over three steps, and one of one direction whose new value is
/// rectified, against the same layers computed in Python.
fn gru() {
	let x = Tensor(6)::new();
	let given: array(f32, 6) = [0.5, -1.0, 1.5, 0.25, -0.75, 2.0];
	for i in 0..6 {
		x.values[i] = given[i];
	}
	let input: Weights = blocked_each(@W@, 2, 6, 2);
	let recurrence: Weights = blocked_each(@R@, 2, 6, 2);
	let bias: Weights = @B@;
	let start: Weights = @H0@;
	let y = Tensor(12)::new();
	let last = Tensor(4)::new();
	recurrent(3, 2, 2, 2, 1, "Sigmoid", "Tanh")(&x, input, recurrence, bias, start, &mut y, &mut last);
	let worst: f32 = 0.0;
@CHECKS@	print("recurrent within 0.000001: {worst < 0.000001}\n");
	let plain = Tensor(6)::new();
	let end = Tensor(2)::new();
	let one_input: Weights = blocked_each(@W1@, 1, 6, 2);
	let one_recurrence: Weights = blocked_each(@R1@, 1, 6, 2);
	let one_bias: Weights = @B1@;
	let one_start: Weights = @H1@;
	recurrent(3, 2, 2, 1, 2, "Sigmoid", "Relu")(
		&x,
		one_input,
		one_recurrence,
		one_bias,
		one_start,
		&mut plain,
		&mut end,
	);
	worst = 0.0;
@PLAIN@	print("recurrent with another activation within 0.000001: {worst < 0.000001}\n");
}

fn main() {
	moves();
	each();
	layers();
	gru();
}
