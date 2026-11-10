use std::collections::{BTreeMap, HashSet};

use num_bigint::BigInt;
use num_rational::BigRational;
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

fn substitute(target: &Linear, variable: NodeId, solution: &Linear) -> Linear {
    match target.coefficients.get(&variable) {
        None => target.clone(),
        Some(c) => {
            let mut without = target.clone();
            without.coefficients.remove(&variable);
            without.add(&solution.clone().scale(c))
        }
    }
}

pub struct Solved {
    pub inequalities: Vec<Linear>,
    pub equalities: Vec<Linear>,
    pub solutions: Vec<(NodeId, Linear)>,
}

impl Solved {
    pub fn canonical(&self, target: &Linear) -> Linear {
        self.solutions.iter().fold(target.clone(), |acc, (variable, solution)| substitute(&acc, *variable, solution))
    }

    pub fn two_sided(&self, variable: NodeId) -> bool {
        let signs = |positive: bool| self.inequalities.iter().any(|c| c.coefficients.get(&variable).is_some_and(|k| k.is_positive() == positive));
        signs(true) && signs(false)
    }
}

#[derive(Default, Clone)]
pub struct System {
    nonpositive: Vec<Linear>,
    zero: Vec<Linear>,
}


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


    pub fn solved(&self) -> Solved {
        let mut inequalities: Vec<Linear> = self.nonpositive.clone();
        let mut equalities: Vec<Linear> = self.zero.clone();
        let mut solutions: Vec<(NodeId, Linear)> = Vec::new();
        while let Some(position) = equalities.iter().position(|e| e.coefficients.values().any(|c| c.abs().is_one())) {
            let equality = equalities.remove(position);
            let (variable, coefficient) = equality.coefficients.iter().find(|(_, c)| c.abs().is_one()).map(|(v, c)| (*v, c.clone())).unwrap();
            let mut solution = equality.clone();
            solution.coefficients.remove(&variable);
            let solution = solution.scale(&-coefficient);
            inequalities = inequalities.iter().map(|t| substitute(t, variable, &solution)).collect();
            equalities = equalities.iter().map(|t| substitute(t, variable, &solution)).filter(|e| !e.coefficients.is_empty() || !e.constant.is_zero()).collect();
            solutions.push((variable, solution));
        }
        Solved { inequalities, equalities, solutions }
    }

    pub fn feasible(&self) -> bool {
        let Solved { mut inequalities, equalities, .. } = self.solved();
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

fn fourier_motzkin(constraints: Vec<Linear>) -> bool {
    components(constraints).into_iter().all(eliminate)
}

fn components(constraints: Vec<Linear>) -> Vec<Vec<Linear>> {
    let mut owner: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut groups: Vec<Vec<Linear>> = Vec::new();
    for constraint in constraints {
        let mut touched: Vec<usize> = constraint.coefficients.keys().filter_map(|v| owner.get(v).copied()).collect();
        touched.sort_unstable();
        touched.dedup();
        let home = match touched.first() {
            Some(first) => *first,
            None => {
                groups.push(Vec::new());
                groups.len() - 1
            }
        };
        for other in touched.iter().skip(1) {
            let moved = std::mem::take(&mut groups[*other]);
            for c in &moved {
                for v in c.coefficients.keys() {
                    owner.insert(*v, home);
                }
            }
            groups[home].extend(moved);
        }
        for v in constraint.coefficients.keys() {
            owner.insert(*v, home);
        }
        groups[home].push(constraint);
    }
    groups.into_iter().filter(|g| !g.is_empty()).collect()
}

fn eliminate(constraints: Vec<Linear>) -> bool {
    let mut seen = HashSet::new();
    let constraints: Vec<Linear> = constraints.into_iter().map(Linear::normalized_nonpositive).filter(|c| seen.insert(c.clone())).collect();
    if constraints.iter().any(|c| c.coefficients.is_empty() && c.constant.is_positive()) {
        return false;
    }
    let rows: Vec<Linear> = constraints.into_iter().filter(|c| !c.coefficients.is_empty()).collect();
    integer_feasible(rows, BRANCH_DEPTH)
}

const BRANCH_DEPTH: usize = 6;

fn integer_feasible(rows: Vec<Linear>, depth: usize) -> bool {
    if rows.is_empty() {
        return true;
    }
    let mut simplex = Simplex::new(&rows);
    if !simplex.feasible() {
        return false;
    }
    if depth == 0 {
        return true;
    }
    let Some((variable, value)) = simplex.fractional() else { return true };
    let floor = value.floor().to_integer();
    let mut below = rows.clone();
    below.push(Linear::atom(variable).sub(&Linear::constant(floor.clone())));
    let mut above = rows;
    above.push(Linear::constant(floor + 1).sub(&Linear::atom(variable)));
    integer_feasible(below, depth - 1) || integer_feasible(above, depth - 1)
}

struct Simplex {
    variables: Vec<NodeId>,
    rows: Vec<BTreeMap<usize, BigRational>>,
    basic: Vec<usize>,
    position: Vec<Option<usize>>,
    value: Vec<BigRational>,
    upper: Vec<Option<BigRational>>,
}

impl Simplex {
    fn new(rows: &[Linear]) -> Self {
        let mut variables: Vec<NodeId> = rows.iter().flat_map(|r| r.coefficients.keys().copied()).collect();
        variables.sort_unstable();
        variables.dedup();
        let index = |id: &NodeId| variables.binary_search(id).unwrap();
        let originals = variables.len();
        let total = originals + rows.len();
        let mut simplex = Simplex {
            variables: variables.clone(),
            rows: Vec::new(),
            basic: Vec::new(),
            position: vec![None; total],
            value: vec![BigRational::zero(); total],
            upper: vec![None; total],
        };
        for (k, row) in rows.iter().enumerate() {
            let slack = originals + k;
            simplex.rows.push(row.coefficients.iter().map(|(id, c)| (index(id), BigRational::from_integer(c.clone()))).collect());
            simplex.basic.push(slack);
            simplex.position[slack] = Some(k);
            simplex.upper[slack] = Some(BigRational::from_integer(-row.constant.clone()));
        }
        simplex
    }

    fn fractional(&self) -> Option<(NodeId, BigRational)> {
        self.variables.iter().enumerate().find(|(k, _)| !self.value[*k].is_integer()).map(|(k, id)| (*id, self.value[k].clone()))
    }

    fn feasible(&mut self) -> bool {
        for _ in 0..10_000 {
            let Some(row) = (0..self.rows.len()).find(|r| {
                let basic = self.basic[*r];
                self.upper[basic].as_ref().is_some_and(|u| self.value[basic] > *u)
            }) else {
                return true;
            };
            let basic = self.basic[row];
            let entering = self.rows[row].iter().find(|(j, a)| {
                let decreasing = a.is_positive();
                decreasing || self.upper[**j].as_ref().is_none_or(|u| self.value[**j] < *u)
            });
            let Some((&entering, _)) = entering else { return false };
            let target = self.upper[basic].clone().unwrap();
            self.pivot_and_update(row, entering, target);
        }
        true
    }

    fn pivot_and_update(&mut self, row: usize, entering: usize, target: BigRational) {
        let leaving = self.basic[row];
        let a = self.rows[row][&entering].clone();
        let theta = (&target - &self.value[leaving]) / &a;
        self.value[leaving] = target;
        self.value[entering] += &theta;
        for r in 0..self.rows.len() {
            if r != row {
                if let Some(c) = self.rows[r].get(&entering) {
                    let delta = c * &theta;
                    let b = self.basic[r];
                    self.value[b] += delta;
                }
            }
        }
        let mut solved: BTreeMap<usize, BigRational> = self.rows[row].iter().filter(|(j, _)| **j != entering).map(|(j, c)| (*j, -(c / &a))).collect();
        solved.insert(leaving, BigRational::one() / &a);
        for r in 0..self.rows.len() {
            if r == row {
                continue;
            }
            let Some(c) = self.rows[r].remove(&entering) else { continue };
            for (j, s) in &solved {
                let entry = self.rows[r].entry(*j).or_insert_with(BigRational::zero);
                *entry += &c * s;
                if entry.is_zero() {
                    self.rows[r].remove(j);
                }
            }
        }
        self.rows[row] = solved;
        self.basic[row] = entering;
        self.position[leaving] = None;
        self.position[entering] = Some(row);
    }
}
