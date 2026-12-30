use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::ast::{Arg, Binary, Block, Body, Expr, ExprKind, FnBody, FnDecl, Item, Piece, Stmt, StmtKind, Unary};
use crate::fault::{Fault, Res, Span, fail};
use crate::lex::lex;
use crate::parse::{Target, parse};

pub type ScopeId = u32;
pub type TypeId = u32;
pub type FnId = u32;
pub type OpId = u32;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Value {
    Int(i128),
    Bool(bool),
    Unit,
    List(Rc<Vec<Value>>),
    Struct(TypeId, Rc<Vec<(String, Value)>>),
    Type(TypeId),
    Fn(FnId),
    Op(OpId),
    Module(ScopeId),
    Dir(Rc<PathBuf>),
    Builtin(Builtin),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Builtin {
    Owned,
    List,
    ArrayHead,
    Array,
    Shape,
    SizeOf,
    AlignOf,
    Fail,
    RegisterOp,
    ByteFrom,
    IntegerFrom,
    HasMember,
    NeedsDrop,
    Copyable,
    PointerFree,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kind {
    Made,
    Struct,
    Union(Vec<TypeId>),
    Ref(bool, TypeId),
    Owned(TypeId),
    ArrayHead(TypeId),
    Array(TypeId, u32),
    Shape(TypeId),
    Unit,
    Never,
    Integer,
    Boolean,
    Byte,
    Type,
    Fn,
    Item(FnId),
    List(TypeId),
}

#[derive(Debug, Clone)]
pub struct Field {
    pub name: String,
    pub ty: TypeId,
    pub offset: u32,
}

pub struct TypeInfo {
    pub kind: Kind,
    pub name: String,
    pub scope: Option<ScopeId>,
    pub origin: Option<FnId>,
    body: Option<Rc<Body>>,
    layout: Option<(u32, u32)>,
    fields: Option<Rc<Vec<Field>>>,
    busy: bool,
}

pub struct Signature {
    pub params: Vec<TypeId>,
    pub result: TypeId,
}

pub struct FnInfo {
    pub decl: Rc<FnDecl>,
    pub scope: ScopeId,
    signature: Option<Rc<Signature>>,
    op: Option<Option<OpId>>,
}

pub struct OpInfo {
    pub emit: Value,
    pub operands: Vec<Option<Value>>,
    pub result: Option<Value>,
    pub clobbers: Vec<Value>,
}

enum Binding {
    Item(Rc<Item>),
    Busy,
    Done(Value),
}

struct Glob {
    path: Vec<String>,
    span: Span,
    target: Option<ScopeId>,
}

struct Scope {
    parent: Option<ScopeId>,
    names: HashMap<String, Binding>,
    annotations: HashMap<String, Rc<Item>>,
    globs: Vec<Glob>,
    captured: bool,
    searching: bool,
}

#[derive(PartialEq)]
enum Flow {
    Next,
    Break,
    Continue,
    Return(Value),
}

pub struct Roots {
    pub home: PathBuf,
    pub machine: String,
    pub platform: String,
    pub program: PathBuf,
}

pub struct Eval {
    pub files: Vec<(String, String)>,
    pub types: Vec<TypeInfo>,
    pub fns: Vec<FnInfo>,
    pub ops: Vec<OpInfo>,
    pub hints: HashMap<Span, TypeId>,
    scopes: Vec<Scope>,
    modules: HashMap<PathBuf, ScopeId>,
    files_of: HashMap<ScopeId, (PathBuf, Vec<String>, bool)>,
    packages: HashMap<PathBuf, HashMap<String, ScopeId>>,
    interned: HashMap<Kind, TypeId>,
    fn_ids: HashMap<(usize, ScopeId), FnId>,
    memo: HashMap<(FnId, Vec<Value>), Value>,
    roots: Roots,
    target: Rc<Target>,
    chains: [Vec<PathBuf>; 2],
    flow: Flow,
}

fn chain(shelf: &Path, name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dir = shelf.join(name);
    while dir.starts_with(shelf) && dir != shelf {
        visit(shelf, dir.clone(), &mut found);
        dir.pop();
    }
    found
}

fn visit(shelf: &Path, dir: PathBuf, found: &mut Vec<PathBuf>) {
    if found.contains(&dir) {
        return;
    }
    found.push(dir.clone());
    let Ok(named) = std::fs::read_to_string(dir.join("parents")) else { return };
    for name in named.lines().map(str::trim).filter(|name| !name.is_empty()) {
        visit(shelf, shelf.join(name), found);
    }
}

fn cheap(value: &Value) -> bool {
    match value {
        Value::List(items) => items.len() <= 16 && items.iter().all(cheap),
        Value::Struct(_, fields) => fields.iter().all(|(_, value)| cheap(value)),
        _ => true,
    }
}

pub fn bytes_of(value: &Value, span: Span) -> Res<Vec<u8>> {
    let Value::List(items) = value else { return fail(span, "expected a list of bytes") };
    items
        .iter()
        .map(|item| match item {
            Value::Int(byte) if (0..256).contains(byte) => Ok(*byte as u8),
            _ => fail(span, "expected a list of bytes"),
        })
        .collect()
}

pub fn list_of(bytes: &[u8]) -> Value {
    Value::List(Rc::new(bytes.iter().map(|byte| Value::Int(*byte as i128)).collect()))
}

impl Eval {
    pub fn new(roots: Roots) -> Eval {
        let chains = [chain(&roots.home.join("machines"), &roots.machine), chain(&roots.home.join("platforms"), &roots.platform)];
        Eval {
            files: Vec::new(),
            types: Vec::new(),
            fns: Vec::new(),
            ops: Vec::new(),
            hints: HashMap::new(),
            scopes: Vec::new(),
            modules: HashMap::new(),
            files_of: HashMap::new(),
            packages: HashMap::new(),
            interned: HashMap::new(),
            fn_ids: HashMap::new(),
            memo: HashMap::new(),
            target: Rc::new(Target { machine: roots.machine.clone(), platform: roots.platform.clone() }),
            roots,
            chains,
            flow: Flow::Next,
        }
    }

    pub fn load(&mut self, path: PathBuf, span: Span) -> Res<ScopeId> {
        if let Some(scope) = self.modules.get(&path) {
            return Ok(*scope);
        }
        let text = std::fs::read_to_string(&path).map_err(|error| Fault::new(span, format!("cannot read {}: {error}", path.display())))?;
        let file = self.files.len() as u32;
        self.files.push((path.display().to_string(), text));
        let items = parse(lex(file, &self.files[file as usize].1)?, self.target.clone())?;
        let scope = self.scope(None, &items);
        let declared = items.iter().filter(|item| !matches!(&***item, Item::Use { .. })).filter_map(|item| item.name().map(str::to_owned)).collect();
        let program = items.iter().any(|item| matches!(&**item, Item::Fn(decl) if decl.name == "main"));
        self.files_of.insert(scope, (path.clone(), declared, program));
        self.modules.insert(path, scope);
        Ok(scope)
    }

    pub fn package(&mut self, dir: &Path, span: Span) -> Res<()> {
        if self.packages.contains_key(dir) {
            return Ok(());
        }
        self.packages.insert(dir.to_owned(), HashMap::new());
        let mut files: Vec<PathBuf> = Vec::new();
        for dir in self.chain(dir) {
            let listed = if dir.as_os_str().is_empty() { Path::new(".") } else { &dir };
            let mut found: Vec<PathBuf> = match std::fs::read_dir(listed) {
                Ok(entries) => entries.filter_map(|entry| entry.ok().map(|entry| dir.join(entry.file_name()))).filter(|path| path.extension().is_some_and(|ending| ending == "evg") && listed.join(path.file_name().unwrap_or_default()).is_file()).collect(),
                Err(_) => Vec::new(),
            };
            found.sort();
            for file in found {
                if !files.iter().any(|known| known.file_name() == file.file_name()) {
                    files.push(file);
                }
            }
        }
        let mut names: HashMap<String, ScopeId> = HashMap::new();
        for file in files {
            let Ok(scope) = self.load(file.clone(), span) else { continue };
            let (_, declared, program) = &self.files_of[&scope];
            if *program {
                continue;
            }
            for name in declared.clone() {
                if let Some(earlier) = names.get(&name) {
                    let first = self.files_of[earlier].0.display().to_string();
                    let here = Span { file: self.files.iter().position(|(path, _)| *path == file.display().to_string()).unwrap_or(0) as u32, at: 0 };
                    return fail(here, format!("`{name}` is declared in {first} and again here; the files of a directory are one module, with one item of each name"));
                }
                names.insert(name, scope);
            }
        }
        self.packages.insert(dir.to_owned(), names);
        Ok(())
    }

    fn package_member(&mut self, dir: &Path, name: &str, besides: Option<ScopeId>, span: Span) -> Res<Option<Value>> {
        let dir = &self.package_home(dir);
        self.package(dir, span)?;
        match self.packages[dir].get(name).copied() {
            Some(scope) if Some(scope) != besides && !self.is_method(scope, name) => self.member(scope, name, span),
            _ => Ok(None),
        }
    }

    pub fn home(&self, scope: ScopeId) -> Option<PathBuf> {
        self.files_of.get(&scope).and_then(|(path, _, _)| path.parent().map(Path::to_owned))
    }

    fn scope(&mut self, parent: Option<ScopeId>, items: &[Rc<Item>]) -> ScopeId {
        let mut names = HashMap::new();
        let mut annotations = HashMap::new();
        let mut globs = Vec::new();
        for item in items {
            if let Item::Const { name, annotation: Some(_), .. } = &**item {
                annotations.insert(name.clone(), item.clone());
            }
            match (&**item, item.name()) {
                (_, Some(name)) => {
                    names.insert(name.to_owned(), Binding::Item(item.clone()));
                }
                (Item::Use { path, span, .. }, None) => globs.push(Glob { path: path.clone(), span: *span, target: None }),
                _ => {}
            }
        }
        self.scopes.push(Scope { parent, names, annotations, globs, captured: false, searching: false });
        self.scopes.len() as ScopeId - 1
    }

    pub fn annotation(&mut self, scope: ScopeId, name: &str) -> Res<Option<TypeId>> {
        let mut at = Some(scope);
        while let Some(id) = at {
            if self.scopes[id as usize].names.contains_key(name) {
                let Some(item) = self.scopes[id as usize].annotations.get(name).cloned() else { return Ok(None) };
                let Item::Const { annotation: Some(annotation), .. } = &*item else { return Ok(None) };
                return match self.eval(annotation, id)? {
                    Value::Type(ty) => Ok(Some(ty)),
                    _ => Ok(None),
                };
            }
            at = self.scopes[id as usize].parent;
        }
        Ok(None)
    }

    pub fn member(&mut self, scope: ScopeId, name: &str, span: Span) -> Res<Option<Value>> {
        let found = match self.scopes[scope as usize].names.get(name) {
            Some(Binding::Done(value)) => return Ok(Some(value.clone())),
            Some(Binding::Busy) => return fail(span, format!("`{name}` is defined in terms of itself")),
            Some(Binding::Item(item)) => Some(item.clone()),
            None => None,
        };
        if let Some(item) = found {
            self.scopes[scope as usize].names.insert(name.to_owned(), Binding::Busy);
            let value = self.item(&item, scope, name);
            let binding = value.as_ref().map_or(Binding::Item(item), |value| Binding::Done(value.clone()));
            self.scopes[scope as usize].names.insert(name.to_owned(), binding);
            return value.map(Some);
        }
        if self.scopes[scope as usize].searching {
            return Ok(None);
        }
        self.scopes[scope as usize].searching = true;
        let found = self.search_globs(scope, name, span);
        self.scopes[scope as usize].searching = false;
        found
    }

    fn search_globs(&mut self, scope: ScopeId, name: &str, span: Span) -> Res<Option<Value>> {
        for index in 0..self.scopes[scope as usize].globs.len() {
            let glob = &self.scopes[scope as usize].globs[index];
            let target = match glob.target {
                Some(target) => target,
                None => {
                    let (path, at) = (glob.path.clone(), glob.span);
                    let target = match self.resolve_use(&path, at)? {
                        Value::Module(target) => target,
                        Value::Type(target) => self.types[target as usize].scope.ok_or_else(|| Fault::new(at, "this type has no members".to_owned()))?,
                        _ => return fail(at, "`use ...::*` needs a module"),
                    };
                    self.scopes[scope as usize].globs[index].target = Some(target);
                    target
                }
            };
            if let Some(value) = self.member(target, name, span)? {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    fn item(&mut self, item: &Item, scope: ScopeId, name: &str) -> Res<Value> {
        match item {
            Item::Const { value, .. } => {
                let value = self.eval(value, scope)?;
                self.name_type(&value, || name.to_owned());
                Ok(value)
            }
            Item::Fn(decl) => Ok(Value::Fn(self.function(decl, scope))),
            Item::Use { path, span, .. } => self.resolve_use(path, *span),
        }
    }

    fn name_type(&mut self, value: &Value, name: impl Fn() -> String) {
        if let Value::Type(id) = value {
            if self.types[*id as usize].name.is_empty() || (self.types[*id as usize].name.ends_with(')') && !name().ends_with(')')) {
                self.types[*id as usize].name = name();
            }
        }
    }

    fn resolve_use(&mut self, path: &[String], span: Span) -> Res<Value> {
        self.resolve(&path.iter().map(String::as_str).collect::<Vec<_>>(), span)
    }

    pub fn resolve(&mut self, path: &[&str], span: Span) -> Res<Value> {
        let mut value = self.root(path[0], span)?.ok_or_else(|| Fault::new(span, format!("there is no module `{}`", path[0])))?;
        for name in &path[1..] {
            value = self.step(value, name, span)?;
        }
        Ok(value)
    }

    fn root(&mut self, name: &str, span: Span) -> Res<Option<Value>> {
        let home = &self.roots.home;
        let dir = match name {
            "core" => home.join("core"),
            "std" => home.join("std"),
            "machine" => home.join("machines").join(&self.roots.machine),
            "platform" => home.join("platforms").join(&self.roots.platform),
            "main" => self.roots.program.clone(),
            _ => return self.enter(&self.roots.program.clone(), name, span),
        };
        Ok(Some(Value::Dir(Rc::new(dir))))
    }

    fn enter(&mut self, dir: &PathBuf, name: &str, span: Span) -> Res<Option<Value>> {
        for dir in self.chain(dir) {
            let file = dir.join(format!("{name}.evg"));
            if file.is_file() {
                return self.load(file, span).map(|scope| Some(Value::Module(scope)));
            }
            let inner = dir.join(name);
            if inner.is_dir() {
                return Ok(Some(Value::Dir(Rc::new(inner))));
            }
        }
        Ok(None)
    }

    fn chain(&self, dir: &Path) -> Vec<PathBuf> {
        for chain in &self.chains {
            if let Some(at) = chain.iter().position(|each| each == dir) {
                return chain[at..].to_vec();
            }
        }
        vec![dir.to_owned()]
    }

    fn package_home(&self, dir: &Path) -> PathBuf {
        for chain in &self.chains {
            if chain.iter().any(|each| each == dir) {
                return chain[0].clone();
            }
        }
        dir.to_owned()
    }

    fn step(&mut self, value: Value, name: &str, span: Span) -> Res<Value> {
        let missing = || Fault::new(span, format!("there is no `{name}` here"));
        match value {
            Value::Dir(dir) => match self.enter(&dir, name, span)? {
                Some(value) => Ok(value),
                None => self.package_member(&dir, name, None, span)?.ok_or_else(missing),
            },
            Value::Module(scope) => self.member(scope, name, span)?.ok_or_else(missing),
            Value::Type(id) => self.type_member(id, name, span)?.ok_or_else(|| Fault::new(span, format!("`{}` has no member `{name}`", self.show(id)))),
            Value::Fn(id) if self.bare(id) => {
                let made = self.call(id, Vec::new(), span)?;
                self.step(made, name, span)
            }
            Value::Fn(id) => match self.hints.get(&span) {
                Some(&ty) if self.types[ty as usize].origin == Some(id) => self.type_member(ty, name, span)?.ok_or_else(missing),
                _ => fail(span, format!("`{name}` takes its type from where it goes, and nothing there says it")),
            },
            _ => Err(missing()),
        }
    }

    pub fn type_member(&mut self, id: TypeId, name: &str, span: Span) -> Res<Option<Value>> {
        match (&self.types[id as usize].kind, name) {
            (Kind::Byte, "from") => return Ok(Some(Value::Builtin(Builtin::ByteFrom))),
            (Kind::Integer, "from") => return Ok(Some(Value::Builtin(Builtin::IntegerFrom))),
            _ => {}
        }
        match self.types[id as usize].scope {
            Some(scope) => self.member(scope, name, span),
            None => Ok(None),
        }
    }

    pub fn lookup(&mut self, scope: ScopeId, name: &str, span: Span) -> Res<Value> {
        let mut at = Some(scope);
        let mut file = scope;
        while let Some(id) = at {
            if !self.is_method(id, name) {
                if let Some(value) = self.member(id, name, span)? {
                    return Ok(value);
                }
            }
            file = id;
            at = self.scopes[id as usize].parent;
        }
        if let Some(dir) = self.home(file) {
            if let Some(value) = self.package_member(&dir, name, Some(file), span)? {
                return Ok(value);
            }
        }
        if let Some(value) = self.builtin(name) {
            return Ok(value);
        }
        let prelude = self.prelude(span)?;
        if let Some(value) = self.member(prelude, name, span)? {
            return Ok(value);
        }
        self.root(name, span)?.ok_or_else(|| Fault::new(span, format!("there is no `{name}` in scope")))
    }

    fn is_method(&self, scope: ScopeId, name: &str) -> bool {
        let decl = match self.scopes[scope as usize].names.get(name) {
            Some(Binding::Item(item)) => match &**item {
                Item::Fn(decl) => decl,
                _ => return false,
            },
            Some(Binding::Done(Value::Fn(id))) => &self.fns[*id as usize].decl,
            _ => return false,
        };
        decl.params.first().is_some_and(|(name, _)| name == "self")
    }

    pub fn prelude(&mut self, span: Span) -> Res<ScopeId> {
        self.load(self.roots.home.join("core").join("prelude.evg"), span)
    }

    fn builtin(&mut self, name: &str) -> Option<Value> {
        let kind = match name {
            "Integer" => Kind::Integer,
            "Boolean" => Kind::Boolean,
            "Byte" => Kind::Byte,
            "type" => Kind::Type,
            "fn" => Kind::Fn,
            "never" => Kind::Never,
            "owned" => return Some(Value::Builtin(Builtin::Owned)),
            "list" => return Some(Value::Builtin(Builtin::List)),
            "array_head" => return Some(Value::Builtin(Builtin::ArrayHead)),
            "array" => return Some(Value::Builtin(Builtin::Array)),
            "shape" => return Some(Value::Builtin(Builtin::Shape)),
            "size_of" => return Some(Value::Builtin(Builtin::SizeOf)),
            "align_of" => return Some(Value::Builtin(Builtin::AlignOf)),
            "fail" => return Some(Value::Builtin(Builtin::Fail)),
            "register_op" => return Some(Value::Builtin(Builtin::RegisterOp)),
            "has_member" => return Some(Value::Builtin(Builtin::HasMember)),
            "needs_drop" => return Some(Value::Builtin(Builtin::NeedsDrop)),
            "copyable" => return Some(Value::Builtin(Builtin::Copyable)),
            "pointer_free" => return Some(Value::Builtin(Builtin::PointerFree)),
            _ => return None,
        };
        Some(Value::Type(self.intern(kind)))
    }

    fn shown_bytes(&self, value: &Value, span: Span) -> Vec<u8> {
        bytes_of(value, span).unwrap_or_else(|_| self.show_value(value).into_bytes())
    }

    pub fn intern(&mut self, kind: Kind) -> TypeId {
        if let Some(id) = self.interned.get(&kind) {
            return *id;
        }
        let layout = match &kind {
            Kind::Ref(..) | Kind::Owned(_) => Some((8, 8)),
            Kind::Unit | Kind::Never | Kind::Item(_) => Some((0, 1)),
            _ => None,
        };
        self.types.push(TypeInfo { kind: kind.clone(), name: String::new(), scope: None, origin: None, body: None, layout, fields: None, busy: false });
        let id = self.types.len() as TypeId - 1;
        self.interned.insert(kind, id);
        id
    }

    pub fn unit(&mut self) -> TypeId {
        self.intern(Kind::Unit)
    }

    fn nominal(&mut self, kind: Kind, body: &Rc<Body>, layout: Option<(u32, u32)>, scope: ScopeId) -> TypeId {
        let id = self.types.len() as TypeId;
        let inner = self.scope(Some(scope), &body.items);
        self.scopes[scope as usize].captured = true;
        self.scopes[inner as usize].names.insert("Self".to_owned(), Binding::Done(Value::Type(id)));
        self.types.push(TypeInfo { kind, name: String::new(), scope: Some(inner), origin: None, body: Some(body.clone()), layout, fields: None, busy: false });
        id
    }

    pub fn settle(&mut self) {
        self.flow = Flow::Next;
    }

    pub fn kind(&self, id: TypeId) -> &Kind {
        &self.types[id as usize].kind
    }

    pub fn show(&self, id: TypeId) -> String {
        let info = &self.types[id as usize];
        if !info.name.is_empty() {
            return info.name.clone();
        }
        match &info.kind {
            Kind::Made => "make_type".to_owned(),
            Kind::Struct => "struct".to_owned(),
            Kind::Union(members) => members.iter().map(|member| self.show(*member)).collect::<Vec<_>>().join(" | "),
            Kind::Ref(false, to) => format!("&{}", self.show(*to)),
            Kind::Ref(true, to) => format!("&mut {}", self.show(*to)),
            Kind::Owned(to) => format!("owned({})", self.show(*to)),
            Kind::ArrayHead(of) => format!("array_head({})", self.show(*of)),
            Kind::Array(of, count) => format!("array({}, {count})", self.show(*of)),
            Kind::Shape(of) => format!("shape({})", self.show(*of)),
            Kind::Unit => "()".to_owned(),
            Kind::Item(_) => "fn".to_owned(),
            Kind::Never => "never".to_owned(),
            Kind::Integer => "Integer".to_owned(),
            Kind::Boolean => "Boolean".to_owned(),
            Kind::Byte => "Byte".to_owned(),
            Kind::Type => "type".to_owned(),
            Kind::Fn => "fn".to_owned(),
            Kind::List(of) => format!("list({})", self.show(*of)),
        }
    }

    pub fn show_value(&self, value: &Value) -> String {
        match value {
            Value::Int(value) => value.to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Unit => "()".to_owned(),
            Value::List(items) => format!("[{}]", items.iter().map(|item| self.show_value(item)).collect::<Vec<_>>().join(", ")),
            Value::Struct(id, _) => format!("{} {{..}}", self.show(*id)),
            Value::Type(id) => self.show(*id),
            Value::Fn(id) => self.fns[*id as usize].decl.name.clone(),
            _ => "_".to_owned(),
        }
    }

    pub fn fields(&mut self, id: TypeId, span: Span) -> Res<Rc<Vec<Field>>> {
        if let Some(fields) = &self.types[id as usize].fields {
            return Ok(fields.clone());
        }
        let info = &self.types[id as usize];
        let (Some(body), Some(scope), false) = (info.body.clone(), info.scope, info.busy) else {
            return fail(span, format!("`{}` has no fields, or contains itself", self.show(id)));
        };
        self.types[id as usize].busy = true;
        let mut fields = Vec::new();
        let mut size = 0;
        let mut alignment = 1;
        let mut sized = true;
        for (name, ty) in &body.fields {
            let value = self.eval(ty, scope)?;
            let ty = self.as_type(&value, ty.span)?;
            let (field_size, field_alignment) = self.layout(ty, span).unwrap_or_else(|_| {
                sized = false;
                (0, 1)
            });
            let offset = (size + field_alignment - 1) / field_alignment * field_alignment;
            size = offset + field_size;
            alignment = alignment.max(field_alignment);
            fields.push(Field { name: name.clone(), ty, offset });
        }
        let fields = Rc::new(fields);
        let info = &mut self.types[id as usize];
        info.busy = false;
        info.fields = Some(fields.clone());
        if sized && info.kind == Kind::Struct {
            info.layout = Some(((size + alignment - 1) / alignment * alignment, alignment));
        }
        Ok(fields)
    }

    fn pointer_free(&mut self, id: TypeId, span: Span) -> Res<bool> {
        Ok(match self.types[id as usize].kind.clone() {
            Kind::Made | Kind::Unit | Kind::Item(_) | Kind::Boolean | Kind::Integer | Kind::Byte => true,
            Kind::Array(of, _) => self.pointer_free(of, span)?,
            Kind::Struct => {
                for field in self.fields(id, span)?.iter() {
                    if !self.pointer_free(field.ty, span)? {
                        return Ok(false);
                    }
                }
                true
            }
            Kind::Union(members) => {
                for member in members {
                    if !self.pointer_free(member, span)? {
                        return Ok(false);
                    }
                }
                true
            }
            _ => false,
        })
    }

    pub fn layout(&mut self, id: TypeId, span: Span) -> Res<(u32, u32)> {
        if let Some(layout) = self.types[id as usize].layout {
            return Ok(layout);
        }
        let layout = match self.types[id as usize].kind.clone() {
            Kind::Struct => {
                self.fields(id, span)?;
                self.types[id as usize].layout
            }
            Kind::Union(members) => {
                let mut layout = (1, 1);
                for member in members {
                    let (size, alignment) = self.layout(member, span)?;
                    layout = (layout.0.max(size), layout.1.max(alignment));
                }
                Some(((layout.0 + layout.1 - 1) / layout.1 * layout.1, layout.1))
            }
            Kind::Array(of, count) => {
                let (size, alignment) = self.layout(of, span)?;
                Some((size * count, alignment))
            }
            Kind::Shape(of) => Some(self.layout(of, span)?),
            _ => None,
        };
        self.types[id as usize].layout = layout;
        layout.ok_or_else(|| Fault::new(span, format!("`{}` has no size", self.show(id))))
    }

    pub fn function(&mut self, decl: &Rc<FnDecl>, scope: ScopeId) -> FnId {
        let key = (Rc::as_ptr(decl) as usize, scope);
        if let Some(id) = self.fn_ids.get(&key) {
            return *id;
        }
        self.scopes[scope as usize].captured = true;
        self.fns.push(FnInfo { decl: decl.clone(), scope, signature: None, op: None });
        let id = self.fns.len() as FnId - 1;
        self.fn_ids.insert(key, id);
        id
    }

    pub fn signature(&mut self, id: FnId) -> Res<Rc<Signature>> {
        if let Some(signature) = &self.fns[id as usize].signature {
            return Ok(signature.clone());
        }
        let decl = self.fns[id as usize].decl.clone();
        let scope = self.fns[id as usize].scope;
        let mut params = Vec::new();
        for (_, ty) in &decl.params {
            let value = self.eval(ty, scope)?;
            params.push(self.as_type(&value, ty.span)?);
        }
        let result = match &decl.result {
            Some(ty) => {
                let value = self.eval(ty, scope)?;
                self.as_type(&value, ty.span)?
            }
            None => self.unit(),
        };
        let signature = Rc::new(Signature { params, result });
        self.fns[id as usize].signature = Some(signature.clone());
        Ok(signature)
    }

    pub fn op_of(&mut self, id: FnId) -> Res<Option<OpId>> {
        if let Some(op) = self.fns[id as usize].op {
            return Ok(op);
        }
        let decl = self.fns[id as usize].decl.clone();
        let op = match &decl.body {
            FnBody::Op(body) => match self.eval(body, self.fns[id as usize].scope)? {
                Value::Op(op) => Some(op),
                _ => return fail(body.span, "expected `register_op(...)`"),
            },
            FnBody::Block(_) => None,
        };
        self.fns[id as usize].op = Some(op);
        Ok(op)
    }

    pub fn as_type(&mut self, value: &Value, span: Span) -> Res<TypeId> {
        match value {
            Value::Type(id) => Ok(*id),
            Value::Unit => Ok(self.unit()),
            Value::Fn(id) if self.bare(*id) => {
                let made = self.call(*id, Vec::new(), span)?;
                self.as_type(&made, span)
            }
            _ => fail(span, format!("expected a type, found `{}`", self.show_value(value))),
        }
    }

    fn plain(&mut self, expr: &Expr, scope: ScopeId) -> Res<Value> {
        match self.eval(expr, scope)? {
            Value::Fn(id) if self.bare(id) => self.call(id, Vec::new(), expr.span),
            value => Ok(value),
        }
    }

    fn bare(&self, id: FnId) -> bool {
        let decl = &self.fns[id as usize].decl;
        !decl.defaults.is_empty() && decl.defaults.len() == decl.params.len()
    }

    pub fn call(&mut self, id: FnId, mut arguments: Vec<Value>, span: Span) -> Res<Value> {
        let decl = self.fns[id as usize].decl.clone();
        if !decl.ideal {
            return Err(Fault::actual(span));
        }
        for argument in arguments.iter_mut() {
            if let Value::Fn(inner) = argument {
                if self.bare(*inner) {
                    *argument = self.call(*inner, Vec::new(), span)?;
                }
            }
        }
        let missing = decl.params.len().saturating_sub(arguments.len());
        if missing <= decl.defaults.len() {
            for default in &decl.defaults[decl.defaults.len() - missing..] {
                arguments.push(self.eval(default, self.fns[id as usize].scope)?);
            }
        }
        if decl.params.len() != arguments.len() {
            return fail(span, format!("`{}` takes {} arguments, found {}", decl.name, decl.params.len(), arguments.len()));
        }
        let key = arguments.iter().all(cheap).then(|| (id, arguments.clone()));
        if let Some(value) = key.as_ref().and_then(|key| self.memo.get(key)) {
            return Ok(value.clone());
        }
        let FnBody::Block(body) = &decl.body else { return fail(span, "an ideal function needs a body") };
        let before = self.types.len() as TypeId;
        let shown = |eval: &Eval| format!("{}({})", decl.name, arguments.iter().map(|argument| eval.show_value(argument)).collect::<Vec<_>>().join(", "));
        let names = decl.params.iter().zip(&arguments).map(|((name, _), value)| (name.clone(), Binding::Done(value.clone()))).collect();
        self.scopes.push(Scope { parent: Some(self.fns[id as usize].scope), names, annotations: HashMap::new(), globs: Vec::new(), captured: false, searching: false });
        let scope = self.scopes.len() as ScopeId - 1;
        let value = self.block(body, scope)?;
        let value = match std::mem::replace(&mut self.flow, Flow::Next) {
            Flow::Return(value) => value,
            Flow::Next => value,
            _ => return fail(span, "`break` outside of a loop"),
        };
        if self.scopes.len() as ScopeId == scope + 1 && !self.scopes[scope as usize].captured {
            self.scopes.pop();
        }
        if let Value::Type(made) = value
            && made >= before
            && self.types[made as usize].origin.is_none()
        {
            self.types[made as usize].origin = Some(id);
        }
        let shown = shown(self);
        self.name_type(&value, || shown.clone());
        if let Some(key) = key {
            self.memo.insert(key, value.clone());
        }
        Ok(value)
    }

    fn block(&mut self, block: &Block, scope: ScopeId) -> Res<Value> {
        for stmt in &block.stmts {
            self.stmt(stmt, scope)?;
            if self.flow != Flow::Next {
                return Ok(Value::Unit);
            }
        }
        block.tail.as_ref().map_or(Ok(Value::Unit), |tail| self.eval(tail, scope))
    }

    fn bind(&mut self, scope: ScopeId, name: &str, value: Value) {
        self.scopes[scope as usize].names.insert(name.to_owned(), Binding::Done(value));
    }

    fn truth(&mut self, expr: &Expr, scope: ScopeId) -> Res<bool> {
        match self.eval(expr, scope)? {
            Value::Bool(value) => Ok(value),
            other => fail(expr.span, format!("expected a Boolean, found `{}`", self.show_value(&other))),
        }
    }

    fn integer(&mut self, expr: &Expr, scope: ScopeId) -> Res<i128> {
        match self.eval(expr, scope)? {
            Value::Int(value) => Ok(value),
            other => fail(expr.span, format!("expected an Integer, found `{}`", self.show_value(&other))),
        }
    }

    fn stmt(&mut self, stmt: &Stmt, scope: ScopeId) -> Res<()> {
        match &stmt.kind {
            StmtKind::Let(name, _, value) => {
                let value = self.eval(value, scope)?;
                self.bind(scope, name, value);
            }
            StmtKind::Assign(target, value) => {
                let ExprKind::Name(name) = &target.kind else { return fail(target.span, "ideal code can only assign to a name") };
                let value = self.eval(value, scope)?;
                let mut at = Some(scope);
                while let Some(id) = at {
                    if let Some(Binding::Done(slot)) = self.scopes[id as usize].names.get_mut(name) {
                        *slot = value;
                        return Ok(());
                    }
                    at = self.scopes[id as usize].parent;
                }
                return fail(target.span, format!("there is no `{name}` to assign to"));
            }
            StmtKind::Expr(expr) => {
                self.eval(expr, scope)?;
            }
            StmtKind::While(condition, body) => {
                while self.truth(condition, scope)? && self.turn(body, scope)? {}
            }
            StmtKind::For(name, from, to, body) => {
                let (from, to) = (self.integer(from, scope)?, self.integer(to, scope)?);
                for index in from..to {
                    self.bind(scope, name, Value::Int(index));
                    if !self.turn(body, scope)? {
                        break;
                    }
                }
            }
            StmtKind::Each(name, items, body) => {
                let Value::List(items) = self.eval(items, scope)? else { return fail(items.span, "ideal code can only loop over a list") };
                for item in items.iter() {
                    self.bind(scope, name, item.clone());
                    if !self.turn(body, scope)? {
                        break;
                    }
                }
            }
            StmtKind::Break => self.flow = Flow::Break,
            StmtKind::Continue => self.flow = Flow::Continue,
            StmtKind::Return(value) => {
                let value = value.as_ref().map_or(Ok(Value::Unit), |value| self.eval(value, scope))?;
                self.flow = Flow::Return(value);
            }
        }
        Ok(())
    }

    fn turn(&mut self, body: &Block, scope: ScopeId) -> Res<bool> {
        self.block(body, scope)?;
        let again = matches!(self.flow, Flow::Next | Flow::Continue);
        if !matches!(self.flow, Flow::Return(_)) {
            self.flow = Flow::Next;
        }
        Ok(again)
    }

    fn arguments(&mut self, arguments: &[Arg], scope: ScopeId) -> Res<Vec<Value>> {
        arguments.iter().map(|argument| self.eval(&argument.value, scope)).collect()
    }

    pub fn eval(&mut self, expr: &Expr, scope: ScopeId) -> Res<Value> {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Int(value) => Ok(Value::Int(*value)),
            ExprKind::Str(bytes) => Ok(list_of(bytes)),
            ExprKind::Format(pieces) => {
                let mut text = Vec::new();
                for piece in pieces {
                    match piece {
                        Piece::Text(bytes) => text.extend_from_slice(bytes),
                        Piece::Hole(hole) => {
                            let value = self.eval(hole, scope)?;
                            text.extend(self.shown_bytes(&value, span));
                        }
                    }
                }
                Ok(list_of(&text))
            }
            ExprKind::Bool(value) => Ok(Value::Bool(*value)),
            ExprKind::Unit => Ok(Value::Unit),
            ExprKind::Name(name) => self.lookup(scope, name, span),
            ExprKind::Path(base, name) if name == "uninit" => self.eval(base, scope),
            ExprKind::Path(base, name) => {
                let base = self.eval(base, scope)?;
                self.step(base, name, span)
            }
            ExprKind::Field(base, name) => match self.eval(base, scope)? {
                Value::Struct(_, fields) => fields.iter().find(|(field, _)| field == name).map(|(_, value)| value.clone()).ok_or_else(|| Fault::new(span, format!("there is no field `{name}`"))),
                Value::List(_) => Err(Fault::actual(span)),
                other => fail(span, format!("`{}` has no field `{name}`", self.show_value(&other))),
            },
            ExprKind::Call(callee, _) if matches!(&callee.kind, ExprKind::Path(_, name) if name == "uninit") => self.eval(callee, scope),
            ExprKind::Call(callee, arguments) => self.eval_call(callee, arguments, scope, span),
            ExprKind::Index(base, index) => {
                let Value::List(items) = self.eval(base, scope)? else { return fail(span, "only a list can be indexed here") };
                let index = self.integer(index, scope)?;
                usize::try_from(index).ok().and_then(|index| items.get(index).cloned()).ok_or_else(|| Fault::new(span, format!("index {index} is outside a list of {}", items.len())))
            }
            ExprKind::Unary(Unary::Deref, _) | ExprKind::Slice(..) => Err(Fault::actual(span)),
            ExprKind::Unary(operator, inner) => match (operator, self.eval(inner, scope)?) {
                (Unary::Neg, Value::Int(value)) => Ok(Value::Int(-value)),
                (Unary::Not, Value::Bool(value)) => Ok(Value::Bool(!value)),
                (_, other) => fail(span, format!("this operator does not apply to `{}`", self.show_value(&other))),
            },
            ExprKind::Ref(mutable, inner) => match self.plain(inner, scope)? {
                value @ (Value::Type(_) | Value::Unit) => {
                    let to = self.as_type(&value, span)?;
                    Ok(Value::Type(self.intern(Kind::Ref(*mutable, to))))
                }
                _ => Err(Fault::actual(span)),
            },
            ExprKind::Binary(operator, left, right) => self.binary(*operator, left, right, scope, span),
            ExprKind::As(value, target) => {
                let target = self.eval(target, scope)?;
                let target = self.as_type(&target, span)?;
                let value = self.eval(value, scope)?;
                match (self.kind(target).clone(), value) {
                    (Kind::Byte, Value::Int(byte)) if !(0..256).contains(&byte) => fail(span, format!("{byte} is not a Byte")),
                    (Kind::Byte | Kind::Integer | Kind::Boolean | Kind::List(_) | Kind::Type | Kind::Fn, value) => Ok(value),
                    _ => Err(Fault::actual(span)),
                }
            }
            ExprKind::Literal(ty, fields) => {
                let ty = self.eval(ty, scope)?;
                let ty = self.as_type(&ty, span)?;
                let mut values = Vec::new();
                for (name, value) in fields {
                    values.push((name.clone(), self.eval(value, scope)?));
                }
                Ok(Value::Struct(ty, Rc::new(values)))
            }
            ExprKind::List(items) => Ok(Value::List(Rc::new(items.iter().map(|item| self.eval(item, scope)).collect::<Res<_>>()?))),
            ExprKind::Repeat(item, count) => {
                let item = self.eval(item, scope)?;
                let count = self.integer(count, scope)?;
                Ok(Value::List(Rc::new(vec![item; count.max(0) as usize])))
            }
            ExprKind::If(condition, then, otherwise) => {
                if self.truth(condition, scope)? {
                    self.block(then, scope)
                } else {
                    otherwise.as_ref().map_or(Ok(Value::Unit), |otherwise| self.eval(otherwise, scope))
                }
            }
            ExprKind::Block(block) => self.block(block, scope),
            ExprKind::Struct(body) => Ok(Value::Type(self.nominal(Kind::Struct, body, None, scope))),
            ExprKind::MakeType(arguments, body) => {
                let mut size = 0;
                let mut alignment = 1;
                for argument in arguments {
                    if argument.name.as_deref() == Some("float") {
                        continue;
                    }
                    let value = self.integer(&argument.value, scope)? as u32;
                    match argument.name.as_deref() {
                        Some("size") => size = value,
                        Some("alignment") => alignment = value,
                        _ => return fail(span, "`make_type` takes `size:` and `alignment:`"),
                    }
                }
                Ok(Value::Type(self.nominal(Kind::Made, body, Some((size, alignment)), scope)))
            }
            ExprKind::Fn(decl) => Ok(Value::Fn(self.function(decl, scope))),
            ExprKind::Forall => Ok(Value::Bool(true)),
            ExprKind::Try(_) => Err(Fault::actual(span)),
        }
    }

    fn eval_call(&mut self, callee: &Expr, arguments: &[Arg], scope: ScopeId, span: Span) -> Res<Value> {
        if let ExprKind::Field(receiver, name) = &callee.kind {
            let receiver = self.eval(receiver, scope)?;
            return match (&receiver, name.as_str()) {
                (Value::List(items), "len") => Ok(Value::Int(items.len() as i128)),
                (Value::Struct(ty, _), _) => {
                    let Some(Value::Fn(method)) = self.type_member(*ty, name, span)? else { return fail(span, format!("`{}` has no method `{name}`", self.show(*ty))) };
                    let mut values = vec![receiver.clone()];
                    values.extend(self.arguments(arguments, scope)?);
                    self.call(method, values, span)
                }
                (Value::List(_), _) => Err(Fault::actual(span)),
                _ => fail(span, format!("`{}` has no method `{name}`", self.show_value(&receiver))),
            };
        }
        match self.eval(callee, scope)? {
            Value::Fn(id) => {
                if !self.fns[id as usize].decl.ideal {
                    return Err(Fault::actual(span));
                }
                let values = self.arguments(arguments, scope)?;
                self.call(id, values, span)
            }
            Value::Builtin(builtin) => self.builtin_call(builtin, arguments, scope, span),
            Value::Type(_) if arguments.len() == 1 => Err(Fault::actual(span)),
            other => fail(span, format!("`{}` cannot be called", self.show_value(&other))),
        }
    }

    fn type_argument(&mut self, arguments: &[Arg], scope: ScopeId, span: Span) -> Res<TypeId> {
        let first = arguments.first().ok_or_else(|| Fault::new(span, "expected a type argument".to_owned()))?;
        let value = self.eval(&first.value, scope)?;
        self.as_type(&value, first.value.span)
    }

    fn builtin_call(&mut self, builtin: Builtin, arguments: &[Arg], scope: ScopeId, span: Span) -> Res<Value> {
        match builtin {
            Builtin::Owned => {
                let to = self.type_argument(arguments, scope, span)?;
                Ok(Value::Type(self.intern(Kind::Owned(to))))
            }
            Builtin::List => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Type(self.intern(Kind::List(of))))
            }
            Builtin::ArrayHead => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Type(self.intern(Kind::ArrayHead(of))))
            }
            Builtin::Array => {
                let of = self.type_argument(arguments, scope, span)?;
                let count = arguments.get(1).ok_or_else(|| Fault::new(span, "`array` takes a type and a count".to_owned()))?;
                let count = self.integer(&count.value, scope)?;
                Ok(Value::Type(self.intern(Kind::Array(of, count as u32))))
            }
            Builtin::Shape => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Type(if matches!(self.kind(of), Kind::Shape(_)) { of } else { self.intern(Kind::Shape(of)) }))
            }
            Builtin::SizeOf => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Int(self.layout(of, span)?.0 as i128))
            }
            Builtin::AlignOf => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Int(self.layout(of, span)?.1 as i128))
            }
            Builtin::HasMember => {
                let of = self.type_argument(arguments, scope, span)?;
                let name = arguments.get(1).ok_or_else(|| Fault::new(span, "`has_member` takes a type and a name".to_owned()))?;
                let name = self.eval(&name.value, scope)?;
                let name = String::from_utf8_lossy(&bytes_of(&name, span)?).into_owned();
                Ok(Value::Bool(self.type_member(of, &name, span)?.is_some()))
            }
            Builtin::NeedsDrop => {
                self.type_argument(arguments, scope, span)?;
                Ok(Value::Bool(false))
            }
            Builtin::Copyable => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Bool(self.type_member(of, "clone", span)?.is_none()))
            }
            Builtin::PointerFree => {
                let of = self.type_argument(arguments, scope, span)?;
                Ok(Value::Bool(self.pointer_free(of, span)?))
            }
            Builtin::Fail => {
                let values = self.arguments(arguments, scope)?;
                let message = values.iter().flat_map(|value| self.shown_bytes(value, span)).collect::<Vec<_>>();
                fail(span, String::from_utf8_lossy(&message))
            }
            Builtin::ByteFrom => match self.arguments(arguments, scope)?.as_slice() {
                [Value::Int(byte)] if (0..256).contains(byte) => Ok(Value::Int(*byte)),
                _ => fail(span, "expected an Integer between 0 and 255"),
            },
            Builtin::IntegerFrom => match self.arguments(arguments, scope)?.as_slice() {
                [Value::Int(value)] => Ok(Value::Int(*value)),
                _ => fail(span, "expected an Integer"),
            },
            Builtin::RegisterOp => {
                let mut op = OpInfo { emit: Value::Unit, operands: Vec::new(), result: None, clobbers: Vec::new() };
                for argument in arguments {
                    if matches!(argument.name.as_deref(), Some("fold" | "corners")) {
                        continue;
                    }
                    let value = self.eval(&argument.value, scope)?;
                    let pinned = |value: &Value| (*value != Value::Unit).then(|| value.clone());
                    match (argument.name.as_deref(), value) {
                        (None, emit @ (Value::Fn(_) | Value::List(_))) => op.emit = emit,
                        (Some("operands"), Value::List(operands)) => op.operands = operands.iter().map(pinned).collect(),
                        (Some("result"), value) => op.result = pinned(&value),
                        (Some("clobbers"), Value::List(clobbers)) => op.clobbers = clobbers.to_vec(),
                        (Some("branch" | "immediate" | "branch_immediate"), Value::Fn(_)) => {}
                        _ => return fail(span, "`register_op` takes an emitter or bytes, `operands:`, `result:`, `clobbers:`, `branch:` and `immediate:`"),
                    }
                }
                self.ops.push(op);
                Ok(Value::Op(self.ops.len() as OpId - 1))
            }
        }
    }

    fn binary(&mut self, operator: Binary, left: &Expr, right: &Expr, scope: ScopeId, span: Span) -> Res<Value> {
        match operator {
            Binary::And => return Ok(Value::Bool(self.truth(left, scope)? && self.truth(right, scope)?)),
            Binary::Or => return Ok(Value::Bool(self.truth(left, scope)? || self.truth(right, scope)?)),
            Binary::Implies => return Ok(Value::Bool(!self.truth(left, scope)? || self.truth(right, scope)?)),
            _ => {}
        }
        let left = self.plain(left, scope)?;
        let right = self.plain(right, scope)?;
        let overflow = || Fault::new(span, "this does not fit the seed's 128-bit integers".to_owned());
        let value = match (operator, &left, &right) {
            (Binary::Eq | Binary::Iff, _, _) => Value::Bool(left == right),
            (Binary::Ne, _, _) => Value::Bool(left != right),
            (Binary::Concat, Value::List(left), Value::List(right)) => Value::List(Rc::new(left.iter().chain(right.iter()).cloned().collect())),
            (Binary::BitOr, Value::Type(_) | Value::Unit, Value::Type(_) | Value::Unit) => {
                let mut members = Vec::new();
                for side in [&left, &right] {
                    let id = self.as_type(side, span)?;
                    match self.kind(id).clone() {
                        Kind::Union(inner) => members.extend(inner),
                        _ => members.push(id),
                    }
                }
                Value::Type(self.intern(Kind::Union(members)))
            }
            (_, Value::Int(left), Value::Int(right)) => {
                let (left, right) = (*left, *right);
                match operator {
                    Binary::Add => Value::Int(left.checked_add(right).ok_or_else(overflow)?),
                    Binary::Sub => Value::Int(left.checked_sub(right).ok_or_else(overflow)?),
                    Binary::Mul => Value::Int(left.checked_mul(right).ok_or_else(overflow)?),
                    Binary::Div => Value::Int(left.checked_div(right).ok_or_else(|| Fault::new(span, "division by zero".to_owned()))?),
                    Binary::Rem => Value::Int(left.checked_rem(right).ok_or_else(|| Fault::new(span, "division by zero".to_owned()))?),
                    Binary::Lt => Value::Bool(left < right),
                    Binary::Le => Value::Bool(left <= right),
                    Binary::Gt => Value::Bool(left > right),
                    Binary::Ge => Value::Bool(left >= right),
                    Binary::BitAnd => Value::Int(left & right),
                    Binary::BitOr => Value::Int(left | right),
                    Binary::BitXor => Value::Int(left ^ right),
                    Binary::Shl => Value::Int(u32::try_from(right).ok().and_then(|right| left.checked_shl(right)).ok_or_else(overflow)?),
                    Binary::Shr => Value::Int(left >> right.clamp(0, 127)),
                    _ => return fail(span, "this operator does not apply to Integers"),
                }
            }
            (Binary::BitAnd, Value::Bool(left), Value::Bool(right)) => Value::Bool(*left && *right),
            (Binary::BitOr, Value::Bool(left), Value::Bool(right)) => Value::Bool(*left || *right),
            (Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge, Value::List(_), Value::List(_)) => {
                let order = bytes_of(&left, span)?.cmp(&bytes_of(&right, span)?);
                Value::Bool(match operator {
                    Binary::Lt => order.is_lt(),
                    Binary::Le => order.is_le(),
                    Binary::Gt => order.is_gt(),
                    _ => order.is_ge(),
                })
            }
            _ => return fail(span, format!("this operator does not apply to `{}` and `{}`", self.show_value(&left), self.show_value(&right))),
        };
        Ok(value)
    }

    pub fn encode(&mut self, value: &Value, ty: TypeId, span: Span) -> Res<Vec<u8>> {
        let (size, _) = self.layout(ty, span)?;
        let bytes = match (self.kind(ty).clone(), value) {
            (Kind::Made, _) | (Kind::Struct, Value::Int(_) | Value::Bool(_) | Value::List(_)) => {
                let Some(Value::Fn(convert)) = self.type_member(ty, "from_literal", span)? else { return fail(span, format!("`{}` cannot be written as a literal", self.show(ty))) };
                let bytes = self.call(convert, vec![value.clone()], span).map_err(|fault| Fault { span, ..fault })?;
                bytes_of(&bytes, span)?
            }
            (Kind::Struct, Value::Struct(of, values)) if *of == ty => {
                let fields = self.fields(ty, span)?;
                let mut bytes = vec![0; size as usize];
                for field in fields.iter() {
                    let (_, value) = values.iter().find(|(name, _)| *name == field.name).ok_or_else(|| Fault::new(span, format!("the field `{}` is missing", field.name)))?;
                    let encoded = self.encode(value, field.ty, span)?;
                    bytes[field.offset as usize..field.offset as usize + encoded.len()].copy_from_slice(&encoded);
                }
                bytes
            }
            (Kind::Array(of, count), Value::List(items)) if items.len() == count as usize => {
                let mut bytes = Vec::new();
                for item in items.iter() {
                    bytes.extend(self.encode(item, of, span)?);
                }
                bytes
            }
            (Kind::Unit, Value::Unit) => Vec::new(),
            _ => return fail(span, format!("`{}` is not a `{}`", self.show_value(value), self.show(ty))),
        };
        if bytes.len() != size as usize {
            return fail(span, format!("a `{}` literal must be {size} bytes", self.show(ty)));
        }
        Ok(bytes)
    }
}
