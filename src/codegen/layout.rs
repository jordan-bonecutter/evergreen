use crate::check::types::Types;
use crate::model::decls::*;
use crate::model::types::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub size: u32,
    pub align: u32,
}

impl Layout {
    pub const fn new(size: u32, align: u32) -> Self {
        Layout { size, align }
    }

    pub fn padded(self) -> u32 {
        align_up(self.size, 8)
    }
}

pub fn align_up(value: u32, align: u32) -> u32 {
    if align <= 1 { value } else { value.div_ceil(align) * align }
}

pub const POINTER: Layout = Layout::new(8, 8);
pub const TAG: Layout = Layout::new(8, 8);

pub fn layout(types: &Types, ty: &Type) -> Layout {
    match ty {
        Type::Machine(_) => {
            let machine = types.program.machine(ty).expect("machine type");
            Layout::new(machine.size, machine.align)
        }
        Type::Integer => Layout::new(8, 8),
        Type::Null | Type::Ref(..) | Type::Unique(..) | Type::Shared(..) | Type::Fn { .. } => POINTER,
        Type::Unit | Type::Never | Type::ArrayHead { .. } => Layout::new(0, 1),
        Type::Str => Layout::new(16, 8),
        Type::Shape(inner) => layout(types, inner),
        Type::Union(members) => members.iter().map(|m| layout(types, m)).fold(Layout::new(0, 1), |acc, l| Layout::new(acc.size.max(l.size), acc.align.max(l.align))),
        Type::Named(..) => {
            if let Some(inner) = types.underlying(ty) {
                return layout(types, &inner);
            }
            if let Some(fields) = types.struct_fields(ty) {
                let mut offset = 0;
                let mut align = 1;
                for (_, field_ty, _) in &fields {
                    let field = layout(types, field_ty);
                    offset = align_up(offset, field.align) + field.size;
                    align = align.max(field.align);
                }
                return Layout::new(align_up(offset, align), align);
            }
            if let Some(variants) = types.variants(ty) {
                let payload = variants.iter().filter_map(|(_, p)| p.as_ref()).map(|p| layout(types, p)).fold(Layout::new(0, 1), |acc, l| Layout::new(acc.size.max(l.size), acc.align.max(l.align)));
                let align = TAG.align.max(payload.align);
                return Layout::new(align_up(TAG.size + payload.size, align), align);
            }
            Layout::new(0, 1)
        }
        Type::Param(_) | Type::SelfType => panic!("codegen requires monomorphic types, found {ty:?}"),
    }
}

pub fn field_offset(types: &Types, ty: &Type, field: &str) -> Option<(u32, Type)> {
    if *ty == Type::Str {
        return match field {
            "data" => Some((0, Type::Ref(crate::syntax::ast::RefKind::Const, Box::new(Type::Unit)))),
            "len" => Some((8, types.program.prelude.get("usize").and_then(|item| match item {
                ItemRef::Type(id) => Some(Type::Machine(*id)),
                _ => None,
            })?)),
            _ => None,
        };
    }
    let fields = types.struct_fields(ty)?;
    let mut offset = 0;
    for (name, field_ty, _) in fields {
        let field_layout = layout(types, &field_ty);
        offset = align_up(offset, field_layout.align);
        if name == field {
            return Some((offset, field_ty));
        }
        offset += field_layout.size;
    }
    None
}

pub fn variant_index(types: &Types, ty: &Type, variant: &str) -> Option<(usize, Option<Type>)> {
    types.variants(ty)?.into_iter().enumerate().find(|(_, (name, _))| name == variant).map(|(k, (_, payload))| (k, payload))
}

pub fn payload_offset() -> u32 {
    TAG.size
}

pub fn element_layout(types: &Types, pointee: &Type) -> Option<Layout> {
    match pointee {
        Type::ArrayHead { element, .. } => Some(layout(types, element)),
        Type::Named(..) => types.underlying(pointee).and_then(|inner| element_layout(types, &inner)),
        _ => None,
    }
}
