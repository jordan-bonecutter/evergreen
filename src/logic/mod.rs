mod arith;
mod congruence;
mod search;
pub mod term;
#[cfg(test)]
mod tests;

pub use search::{Outcome, TRACE, prove, prove_counted, prove_within, BUDGET};
