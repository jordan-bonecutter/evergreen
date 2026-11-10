use std::fmt;

use num_bigint::BigInt;

use crate::syntax::ast::RefKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FnId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TraitId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImplId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TagId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PropId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MachineType {
    pub size: u32,
    pub align: u32,
    pub repr: Repr,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Repr {
    Integral { min: BigInt, max: BigInt },
    Boolean,
    Float,
}

impl MachineType {
    pub fn min(&self) -> BigInt {
        match &self.repr {
            Repr::Integral { min, .. } => min.clone(),
            Repr::Boolean | Repr::Float => BigInt::from(0),
        }
    }

    pub fn max(&self) -> BigInt {
        match &self.repr {
            Repr::Integral { max, .. } => max.clone(),
            Repr::Boolean => BigInt::from(1),
            Repr::Float => (BigInt::from(1) << (8 * self.size)) - 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    Machine(TypeId),
    Integer,
    Rational,
    Null,
    Unit,
    Never,
    Named(TypeId, Vec<GenericArg>),
    Union(Vec<Type>),
    Shape(Box<Type>),
    Ref(RefKind, Box<Type>),
    Unique(Box<Type>, Place),
    Shared(Box<Type>, Place),
    ArrayHead { element: Box<Type>, length: Place },
    Param(ParamId),
    SelfType,
    Fn { params: Vec<Type>, ret: Box<Type> },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GenericArg {
    Type(Type),
    Ideal(Place),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub root: PlaceRoot,
    pub projections: Vec<Projection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PlaceRoot {
    SelfValue,
    Param(String),
    Result,
    Plane(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Projection {
    Field(String),
    Deref,
}

impl Place {
    pub fn self_value() -> Self {
        Place { root: PlaceRoot::SelfValue, projections: Vec::new() }
    }

    pub fn field(mut self, name: &str) -> Self {
        self.projections.push(Projection::Field(name.to_owned()));
        self
    }

    pub fn deref(mut self) -> Self {
        self.projections.push(Projection::Deref);
        self
    }
}

impl Type {
    pub fn is_literal(&self) -> bool {
        matches!(self, Type::Integer | Type::Rational)
    }

    pub fn shape(self) -> Type {
        match self {
            Type::Shape(_) => self,
            other => Type::Shape(Box::new(other)),
        }
    }

    pub fn reference(kind: RefKind, inner: Type) -> Type {
        Type::Ref(kind, Box::new(inner))
    }

    pub fn is_shape(&self) -> bool {
        matches!(self, Type::Shape(_))
    }

    pub fn members(&self) -> Vec<Type> {
        match self {
            Type::Union(members) => members.clone(),
            other => vec![other.clone()],
        }
    }

    pub fn map(&self, f: &dyn Fn(&Type) -> Option<Type>) -> Type {
        if let Some(replaced) = f(self) {
            return replaced;
        }
        match self {
            Type::Named(id, args) => Type::Named(
                *id,
                args.iter()
                    .map(|arg| match arg {
                        GenericArg::Type(ty) => GenericArg::Type(ty.map(f)),
                        other => other.clone(),
                    })
                    .collect(),
            ),
            Type::Union(members) => Type::Union(members.iter().map(|m| m.map(f)).collect()),
            Type::Shape(inner) => Type::Shape(Box::new(inner.map(f))),
            Type::Ref(kind, inner) => Type::Ref(*kind, Box::new(inner.map(f))),
            Type::Unique(inner, place) => Type::Unique(Box::new(inner.map(f)), place.clone()),
            Type::Shared(inner, place) => Type::Shared(Box::new(inner.map(f)), place.clone()),
            Type::ArrayHead { element, length } => Type::ArrayHead { element: Box::new(element.map(f)), length: length.clone() },
            Type::Fn { params, ret } => Type::Fn { params: params.iter().map(|p| p.map(f)).collect(), ret: Box::new(ret.map(f)) },
            other => other.clone(),
        }
    }

    pub fn substitute_params(&self, bindings: &[(ParamId, GenericArg)]) -> Type {
        let mut current = self.clone();
        for _ in 0..4 {
            let next = current.map(&|ty| match ty {
                Type::Param(id) => bindings.iter().find(|(p, _)| p == id).and_then(|(_, arg)| match arg {
                    GenericArg::Type(t) if t != ty => Some(t.clone()),
                    _ => None,
                }),
                _ => None,
            });
            if next == current {
                break;
            }
            current = next;
        }
        current
    }

    pub fn substitute_self(&self, self_type: &Type) -> Type {
        self.map(&|ty| matches!(ty, Type::SelfType).then(|| self_type.clone()))
    }

    pub fn mentions_params(&self, ids: &[ParamId]) -> bool {
        match self {
            Type::Param(id) => ids.contains(id),
            Type::Named(_, args) => args.iter().any(|a| matches!(a, GenericArg::Type(t) if t.mentions_params(ids))),
            Type::Union(members) => members.iter().any(|m| m.mentions_params(ids)),
            Type::Shape(inner) | Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => inner.mentions_params(ids),
            Type::ArrayHead { element, .. } => element.mentions_params(ids),
            Type::Fn { params, ret } => params.iter().any(|p| p.mentions_params(ids)) || ret.mentions_params(ids),
            _ => false,
        }
    }

    pub fn has_params(&self) -> bool {
        match self {
            Type::Param(_) | Type::SelfType => true,
            Type::Named(_, args) => args.iter().any(|a| matches!(a, GenericArg::Type(t) if t.has_params())),
            Type::Union(members) => members.iter().any(Type::has_params),
            Type::Shape(inner) | Type::Ref(_, inner) | Type::Unique(inner, _) | Type::Shared(inner, _) => inner.has_params(),
            Type::ArrayHead { element, .. } => element.has_params(),
            Type::Fn { params, ret } => params.iter().any(Type::has_params) || ret.has_params(),
            _ => false,
        }
    }

    pub fn plane_roots(&self) -> Vec<u32> {
        let out = std::cell::RefCell::new(Vec::new());
        let note = |place: &Place| {
            if let PlaceRoot::Plane(id) = place.root {
                out.borrow_mut().push(id);
            }
        };
        self.map(&|inner| {
            match inner {
                Type::Unique(_, place) | Type::Shared(_, place) => note(place),
                Type::ArrayHead { length, .. } => note(length),
                Type::Named(_, args) => args.iter().for_each(|arg| {
                    if let GenericArg::Ideal(place) = arg {
                        note(place);
                    }
                }),
                _ => {}
            }
            None
        });
        out.into_inner()
    }

    pub fn erase_places(&self) -> Type {
        let erased = Place { root: PlaceRoot::Result, projections: Vec::new() };
        self.map(&|inner| match inner {
            Type::Unique(pointee, _) => Some(Type::Unique(Box::new(pointee.erase_places()), erased.clone())),
            Type::Shared(pointee, _) => Some(Type::Shared(Box::new(pointee.erase_places()), erased.clone())),
            Type::ArrayHead { element, .. } => Some(Type::ArrayHead { element: Box::new(element.erase_places()), length: erased.clone() }),
            Type::Named(id, args) => Some(Type::Named(
                *id,
                args.iter()
                    .map(|arg| match arg {
                        GenericArg::Type(t) => GenericArg::Type(t.erase_places()),
                        GenericArg::Ideal(_) => GenericArg::Ideal(erased.clone()),
                    })
                    .collect(),
            )),
            _ => None,
        })
    }

    pub fn substitute_place(&self, from: &Place, to: &Place) -> Type {
        let rewrite = |place: &Place| -> Place {
            if place.root == from.root && place.projections.starts_with(&from.projections) {
                Place { root: to.root.clone(), projections: to.projections.iter().cloned().chain(place.projections[from.projections.len()..].iter().cloned()).collect() }
            } else {
                place.clone()
            }
        };
        self.map(&|ty| match ty {
            Type::Unique(inner, place) => Some(Type::Unique(Box::new(inner.substitute_place(from, to)), rewrite(place))),
            Type::Shared(inner, place) => Some(Type::Shared(Box::new(inner.substitute_place(from, to)), rewrite(place))),
            Type::ArrayHead { element, length } => Some(Type::ArrayHead { element: Box::new(element.substitute_place(from, to)), length: rewrite(length) }),
            Type::Named(id, args) => Some(Type::Named(
                *id,
                args.iter()
                    .map(|arg| match arg {
                        GenericArg::Type(t) => GenericArg::Type(t.substitute_place(from, to)),
                        GenericArg::Ideal(place) => GenericArg::Ideal(rewrite(place)),
                    })
                    .collect(),
            )),
            _ => None,
        })
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.root {
            PlaceRoot::SelfValue => write!(f, "self")?,
            PlaceRoot::Param(name) => write!(f, "{name}")?,
            PlaceRoot::Result => write!(f, "result")?,
            PlaceRoot::Plane(id) => write!(f, "plane#{id}")?,
        }
        for projection in &self.projections {
            match projection {
                Projection::Field(name) => write!(f, ".{name}")?,
                Projection::Deref => write!(f, ".*")?,
            }
        }
        Ok(())
    }
}
