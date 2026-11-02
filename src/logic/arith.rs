use std::collections::{BTreeMap, HashSet};

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{One, Signed, Zero};

use crate::logic::congruence::NodeId;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Linear {
    pub coefficients: BTreeMap<NodeId, BigInt>,
    pub constant: BigInt,
}

impl Linear {
    pub fn constant(value: BigInt) -> Self {
        Self { coefficients: BTreeMap::new(), constant: value }
    }

    pub fn atom(id: NodeId) -> Self {
        Self { coefficients: BTreeMap::from([(id, BigInt::one())]), constant: BigInt::zero() }
    }

    pub fn as_constant(&self) -> Option<&BigInt> {
        self.coefficients.is_empty().then_some(&self.constant)
    }

    pub fn add(mut self, other: &Linear) -> Self {
        for (id, coefficient) in &other.coefficients {
            let entry = self.coefficients.entry(*id).or_default();
            *entry += coefficient;
            if entry.is_zero() {
                self.coefficients.remove(id);
            }
        }
        self.constant += &other.constant;
        self
    }

    pub fn scale(mut self, factor: &BigInt) -> Self {
        if factor.is_zero() {
            return Linear::constant(BigInt::zero());
        }
        self.coefficients.values_mut().for_each(|c| *c *= factor);
        self.constant *= factor;
        self
    }

    pub fn negate(self) -> Self {
        self.scale(&BigInt::from(-1))
    }

    pub fn sub(self, other: &Linear) -> Self {
        self.add(&other.clone().negate())
    }

    pub fn plus(self, value: i64) -> Self {
        self.add(&Linear::constant(BigInt::from(value)))
    }

    fn normalized_nonpositive(mut self) -> Self {
        let gcd = self.coefficients.values().fold(BigInt::zero(), |acc, c| acc.gcd(c));
        if gcd > BigInt::one() {
            self.coefficients.values_mut().for_each(|c| *c /= &gcd);
            self.constant = -(-&self.constant).div_floor(&gcd);
        }
        self
    }
}

#[derive(Default, Clone)]
pub struct System {
    nonpositive: Vec<Linear>,
    zero: Vec<Linear>,
}

const CONSTRAINT_LIMIT: usize = 6000;

impl System {
    pub fn assert_le(&mut self, a: Linear, b: Linear) {
        self.nonpositive.push(a.sub(&b));
    }

    pub fn assert_lt(&mut self, a: Linear, b: Linear) {
        self.nonpositive.push(a.sub(&b).plus(1));
    }

    pub fn assert_eq(&mut self, a: Linear, b: Linear) {
        let difference = a.sub(&b);
        if !difference.coefficients.is_empty() || !difference.constant.is_zero() {
            self.zero.push(difference);
        }
    }

    pub fn feasible(&self) -> bool {
        let mut inequalities: Vec<Linear> = self.nonpositive.clone();
        let mut equalities: Vec<Linear> = self.zero.clone();
        while let Some(position) = equalities.iter().position(|e| e.coefficients.values().any(|c| c.abs().is_one())) {
            let equality = equalities.remove(position);
            let (variable, coefficient) = equality.coefficients.iter().find(|(_, c)| c.abs().is_one()).map(|(v, c)| (*v, c.clone())).unwrap();
            let mut solution = equality.clone();
            solution.coefficients.remove(&variable);
            let solution = solution.scale(&-coefficient);
            let substitute = |target: &Linear| -> Linear {
                match target.coefficients.get(&variable) {
                    None => target.clone(),
                    Some(c) => {
                        let mut without = target.clone();
                        without.coefficients.remove(&variable);
                        without.add(&solution.clone().scale(c))
                    }
                }
            };
            inequalities = inequalities.iter().map(substitute).collect();
            equalities = equalities.iter().map(substitute).filter(|e| !e.coefficients.is_empty() || !e.constant.is_zero()).collect();
        }
        if equalities.iter().any(|e| e.coefficients.is_empty() && !e.constant.is_zero()) {
            return false;
        }
        for equality in equalities {
            inequalities.push(equality.clone());
            inequalities.push(equality.negate());
        }
        fourier_motzkin(inequalities)
    }

    pub fn implies_le(&self, a: Linear, b: Linear) -> bool {
        let mut negated = self.clone();
        negated.assert_lt(b, a);
        !negated.feasible()
    }

    pub fn implies_eq(&self, a: &Linear, b: &Linear) -> bool {
        self.implies_le(a.clone(), b.clone()) && self.implies_le(b.clone(), a.clone())
    }
}

fn fourier_motzkin(mut constraints: Vec<Linear>) -> bool {
    loop {
        let mut seen = HashSet::new();
        constraints = constraints
            .into_iter()
            .map(Linear::normalized_nonpositive)
            .filter(|c| seen.insert(c.clone()))
            .collect();
        if constraints.iter().any(|c| c.coefficients.is_empty() && c.constant.is_positive()) {
            return false;
        }
        constraints.retain(|c| !c.coefficients.is_empty());
        if constraints.len() > CONSTRAINT_LIMIT {
            return true;
        }
        let Some(variable) = cheapest_variable(&constraints) else { return true };
        let (positive, rest): (Vec<Linear>, Vec<Linear>) =
            std::mem::take(&mut constraints).into_iter().partition(|c| c.coefficients.get(&variable).is_some_and(|k| k.is_positive()));
        let (negative, mut remaining): (Vec<Linear>, Vec<Linear>) =
            rest.into_iter().partition(|c| c.coefficients.contains_key(&variable));
        for p in &positive {
            let a = &p.coefficients[&variable];
            for n in &negative {
                let b = n.coefficients[&variable].abs();
                remaining.push(p.clone().scale(&b).add(&n.clone().scale(a)));
            }
        }
        if remaining.is_empty() {
            return true;
        }
        constraints = remaining;
    }
}

fn cheapest_variable(constraints: &[Linear]) -> Option<NodeId> {
    let mut counts: BTreeMap<NodeId, (usize, usize)> = BTreeMap::new();
    for constraint in constraints {
        for (variable, coefficient) in &constraint.coefficients {
            let entry = counts.entry(*variable).or_default();
            if coefficient.is_positive() { entry.0 += 1 } else { entry.1 += 1 }
        }
    }
    counts.into_iter().min_by_key(|(_, (p, n))| p * n).map(|(variable, _)| variable)
}
