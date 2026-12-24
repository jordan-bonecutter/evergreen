use std::rc::Rc;

use crate::ast::{Arg, Binary, Block, Body, Expr, ExprKind, FnBody, FnDecl, Item, Piece, Stmt, StmtKind, Unary};
use crate::fault::{Res, Span, fail};
use crate::lex::{Part, Tok, Token};

pub struct Parser {
    tokens: Vec<Token>,
    at: usize,
    angled: bool,
    erased: Vec<String>,
}

const LEVELS: [&[(&str, Binary)]; 10] = [
    &[("<=>", Binary::Iff)],
    &[("=>", Binary::Implies)],
    &[("||", Binary::Or)],
    &[("&&", Binary::And)],
    &[("==", Binary::Eq), ("!=", Binary::Ne), ("<=", Binary::Le), (">=", Binary::Ge), ("<", Binary::Lt), (">", Binary::Gt)],
    &[("|", Binary::BitOr)],
    &[("^", Binary::BitXor)],
    &[("&", Binary::BitAnd)],
    &[("<<", Binary::Shl), (">>", Binary::Shr)],
    &[("+", Binary::Add), ("-", Binary::Sub), ("++", Binary::Concat)],
];

const UNION: usize = 5;

const FACTORS: &[(&str, Binary)] = &[("*", Binary::Mul), ("/", Binary::Div), ("%", Binary::Rem)];

const COMPOUND: [(&str, Binary); 5] = [("+=", Binary::Add), ("-=", Binary::Sub), ("*=", Binary::Mul), ("/=", Binary::Div), ("%=", Binary::Rem)];

pub fn parse(tokens: Vec<Token>) -> Res<Vec<Rc<Item>>> {
    let mut parser = Parser { tokens, at: 0, angled: false, erased: Vec::new() };
    let mut items = Vec::new();
    while parser.peek() != &Tok::End {
        parser.erased.clear();
        if parser.word("impl") && (matches!(parser.ahead(1), Tok::Ident(_)) || matches!(parser.ahead(1), Tok::Punct("<") | Tok::Punct("!"))) {
            parser.at += 1;
            parser.attach(&mut items)?;
        } else {
            items.extend(parser.item(false)?);
        }
    }
    Ok(items)
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.tokens[self.at].tok
    }

    fn ahead(&self, by: usize) -> &Tok {
        &self.tokens[(self.at + by).min(self.tokens.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.tokens[self.at].span
    }

    fn is(&self, punct: &str) -> bool {
        matches!(self.peek(), Tok::Punct(found) if *found == punct)
    }

    fn word(&self, word: &str) -> bool {
        matches!(self.peek(), Tok::Ident(found) if found == word)
    }

    fn eat(&mut self, punct: &str) -> bool {
        let found = self.is(punct);
        self.at += found as usize;
        found
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.word(word);
        self.at += found as usize;
        found
    }

    fn expect(&mut self, punct: &str) -> Res<()> {
        if self.eat(punct) { Ok(()) } else { fail(self.span(), format!("expected `{punct}`, found {}", self.shown())) }
    }

    fn shown(&self) -> String {
        match self.peek() {
            Tok::Ident(name) => format!("`{name}`"),
            Tok::Int(value) => format!("`{value}`"),
            Tok::Str(_) | Tok::Format(_) => "a string".to_owned(),
            Tok::Punct(punct) => format!("`{punct}`"),
            Tok::End => "the end of the file".to_owned(),
        }
    }

    fn ident(&mut self) -> Res<String> {
        match self.peek().clone() {
            Tok::Ident(name) => {
                self.at += 1;
                Ok(name)
            }
            _ => fail(self.span(), format!("expected a name, found {}", self.shown())),
        }
    }

    fn attach(&mut self, items: &mut [Rc<Item>]) -> Res<()> {
        let span = self.span();
        self.generics()?;
        let mut named = self.binary(UNION, false)?;
        if self.eat_word("for") {
            named = self.binary(UNION, false)?;
        }
        while self.eat_word("where") {
            self.bare_expr()?;
        }
        if let ExprKind::Call(callee, _) = named.kind {
            named = *callee;
        }
        let ExprKind::Name(name) = named.kind else { return fail(span, "`impl` names a type declared above it in this file") };
        let members = self.members()?;
        for item in items {
            let value = match Rc::get_mut(item) {
                Some(Item::Const { name: found, value }) if *found == name => value,
                Some(Item::Fn(decl)) if decl.name == name => match Rc::get_mut(decl).map(|decl| &mut decl.body) {
                    Some(FnBody::Block(Block { tail: Some(value), .. })) => &mut **value,
                    _ => continue,
                },
                _ => continue,
            };
            if let ExprKind::Struct(body) | ExprKind::MakeType(_, body) = &mut value.kind
                && let Some(body) = Rc::get_mut(body)
            {
                body.items.extend(members);
                return Ok(());
            }
        }
        fail(span, format!("`impl {name}` needs `type {name} = struct` above it in this file"))
    }

    fn closes(&mut self) -> bool {
        if self.eat(">") {
            return true;
        }
        if self.is(">>") {
            self.tokens[self.at].tok = Tok::Punct(">");
            return true;
        }
        false
    }

    fn generics(&mut self) -> Res<(Vec<(String, Expr)>, Vec<Expr>)> {
        let mut names = Vec::new();
        let mut defaults = Vec::new();
        if !self.eat("<") {
            return Ok((names, defaults));
        }
        let outer = std::mem::replace(&mut self.angled, true);
        while !self.closes() {
            let span = self.span();
            let name = self.ident()?;
            if self.is(":") && matches!(self.ahead(1), Tok::Ident(found) if found == "ideal") {
                self.at += 2;
                self.binary(UNION, false)?;
                self.erased.push(name);
            } else {
                names.push((name, Expr { kind: ExprKind::Name("type".to_owned()), span }));
                if self.eat(":") {
                    self.binary(UNION, false)?;
                }
            }
            if self.eat("=") {
                defaults.push(self.binary(UNION, false)?);
            } else if !defaults.is_empty() {
                return fail(span, "a type parameter with a default comes after those without");
            }
            if !self.is(">") && !self.is(">>") {
                self.expect(",")?;
            }
        }
        self.angled = outer;
        Ok((names, defaults))
    }

    fn applied(&mut self) -> Res<Vec<Arg>> {
        self.at += 1;
        let outer = std::mem::replace(&mut self.angled, true);
        let mut arguments = Vec::new();
        while !self.closes() {
            if matches!(self.peek(), Tok::Ident(_)) && matches!(self.ahead(1), Tok::Punct(":")) {
                self.at += 2;
                self.binary(UNION, false)?;
            } else if matches!(self.peek(), Tok::Ident(name) if self.erased.contains(name)) && matches!(self.ahead(1), Tok::Punct("," | ">" | ">>")) {
                self.at += 1;
            } else {
                arguments.push(Arg { name: None, value: self.binary(UNION, false)? });
            }
            if !self.is(">") && !self.is(">>") {
                self.expect(",")?;
            }
        }
        self.angled = outer;
        Ok(arguments)
    }

    fn applies(&self) -> bool {
        let mut depth = 0;
        let mut named = false;
        for (at, token) in self.tokens.iter().enumerate().skip(self.at) {
            named = named || matches!(&token.tok, Tok::Punct(":"));
            match &token.tok {
                Tok::Punct(".") if named => {}
                Tok::Punct("<") => depth += 1,
                Tok::Punct(close @ (">" | ">>")) => {
                    let closed = close.len();
                    if depth < closed {
                        return self.angled && depth == 1;
                    }
                    depth -= closed;
                    if depth == 0 {
                        return match self.tokens.get(at + 1).map(|next| &next.tok) {
                            Some(Tok::Punct(next)) => ["(", "::", "{", ")", ",", ";", "=", ">", ">>", "]", "}", "|"].contains(next),
                            Some(Tok::Ident(next)) => ["where", "ensures", "by", "as", "for"].contains(&next.as_str()),
                            _ => false,
                        };
                    }
                }
                Tok::Ident(word) if !["where", "ensures", "as", "by", "if", "else"].contains(&word.as_str()) => {}
                Tok::Int(_) | Tok::Punct("::" | "," | "&" | "|" | "(" | ")" | ":") => {}
                _ => return false,
            }
        }
        false
    }

    fn template(name: String, (params, defaults): (Vec<(String, Expr)>, Vec<Expr>), value: Expr, makes: &str, span: Span) -> FnDecl {
        let result = Some(Expr { kind: ExprKind::Name(makes.to_owned()), span });
        let body = FnBody::Block(Block { stmts: Vec::new(), tail: Some(Box::new(value)) });
        FnDecl { name, ideal: true, generic: makes == "fn", params, defaults, result, body, span }
    }

    fn members(&mut self) -> Res<Vec<Rc<Item>>> {
        self.expect("{")?;
        let mut items = Vec::new();
        while !self.eat("}") {
            items.extend(self.item(true)?);
        }
        Ok(items)
    }

    fn method(&mut self, mutable: bool, span: Span) -> Res<FnDecl> {
        let own = Expr { kind: ExprKind::Name("Self".to_owned()), span };
        let receiver = if self.eat("&") {
            Expr { kind: ExprKind::Ref(mutable, Box::new(own)), span }
        } else if mutable {
            return fail(self.span(), format!("expected `&`, found {}", self.shown()));
        } else {
            own
        };
        self.function(false, Some(receiver), span)
    }

    fn item(&mut self, member: bool) -> Res<Option<Rc<Item>>> {
        let span = self.span();
        if self.eat_word("use") {
            let mut path = vec![self.ident()?];
            let mut glob = false;
            while self.eat("::") {
                if self.eat("*") {
                    glob = true;
                } else {
                    path.push(self.ident()?);
                }
            }
            self.expect(";")?;
            return Ok(Some(Rc::new(Item::Use { path, glob, span })));
        }
        if !member && self.starts("trait") {
            self.at += 2;
            self.generics()?;
            let mut depth = 0;
            loop {
                depth += self.is("{") as usize;
                depth -= self.is("}") as usize;
                self.at += 1;
                if depth == 0 {
                    return Ok(None);
                }
            }
        }
        if !member && self.starts("prop") {
            self.at += 2;
            self.expect("(")?;
            while !self.eat(")") {
                self.ident()?;
                if !self.is(")") {
                    self.expect(",")?;
                }
            }
            self.expect("=")?;
            self.expr()?;
            self.expect(";")?;
            return Ok(None);
        }
        if self.eat_word("type") {
            let name = self.ident()?;
            let names = self.generics()?;
            self.expect("=")?;
            let value = self.expr()?;
            self.expect(";")?;
            if names.0.is_empty() {
                return Ok(Some(Rc::new(Item::Const { name, value })));
            }
            return Ok(Some(Rc::new(Item::Fn(Rc::new(Self::template(name, names, value, "type", span))))));
        }
        if self.eat_word("const") {
            let name = self.ident()?;
            if self.eat(":") {
                self.expr()?;
            }
            self.expect("=")?;
            let value = self.expr()?;
            self.expect(";")?;
            return Ok(Some(Rc::new(Item::Const { name, value })));
        }
        if self.eat("#") {
            self.expect("[")?;
            self.ident()?;
            self.expect("]")?;
        }
        let mutable = member && self.word("mut") && matches!(self.ahead(1), Tok::Ident(next) if next == "method");
        self.at += mutable as usize;
        let ideal = self.eat_word("ideal");
        let method = member && !ideal && self.eat_word("method");
        let lemma = !member && !ideal && self.word("lemma") && matches!(self.ahead(1), Tok::Ident(_));
        self.at += lemma as usize;
        if method || lemma || self.eat_word("fn") {
            let decl = if method { self.method(mutable, span)? } else { self.function(ideal, None, span)? };
            if matches!(decl.body, FnBody::Op(_)) {
                self.expect(";")?;
            }
            return Ok(Some(Rc::new(Item::Fn(Rc::new(decl)))));
        }
        fail(self.span(), format!("expected an item, found {}", self.shown()))
    }

    fn function(&mut self, ideal: bool, receiver: Option<Expr>, span: Span) -> Res<FnDecl> {
        let name = if self.is("(") { String::new() } else { self.ident()? };
        let names = self.generics()?;
        self.expect("(")?;
        let mut params = Vec::from_iter(receiver.map(|receiver| ("self".to_owned(), receiver)));
        while !self.eat(")") {
            params.push(self.param()?);
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        let result = if self.eat("->") { Some(self.bare_expr()?) } else { None };
        while self.eat_word("where") || self.eat_word("ensures") {
            self.bare_expr()?;
        }
        if self.eat_word("by") {
            self.block()?;
        }
        let body = if self.eat("=") { FnBody::Op(self.expr()?) } else { FnBody::Block(self.block()?) };
        let decl = FnDecl { name: name.clone(), ideal, generic: false, params, defaults: Vec::new(), result, body, span };
        if names.0.is_empty() {
            return Ok(decl);
        }
        Ok(Self::template(name, names, Expr { kind: ExprKind::Fn(Rc::new(decl)), span }, "fn", span))
    }

    fn param(&mut self) -> Res<(String, Expr)> {
        let name = self.ident()?;
        self.expect(":")?;
        Ok((name, self.expr()?))
    }

    fn body(&mut self) -> Res<Body> {
        self.expect("{")?;
        let mut body = Body::default();
        while !self.eat("}") {
            if self.starts("ideal") {
                self.skip_fact();
                continue;
            }
            let name = self.ident()?;
            self.expect(":")?;
            body.fields.push((name, self.expr()?));
            if self.eat_word("where") {
                self.skip_fact();
            } else {
                self.expect(";")?;
            }
        }
        if self.eat_word("where") {
            self.expect("{")?;
            while !self.eat("}") {
                self.skip_fact();
            }
        }
        if self.eat_word("impl") {
            body.items.extend(self.members()?);
        }
        Ok(body)
    }

    fn skip_fact(&mut self) {
        let mut depth = 0;
        while *self.peek() != Tok::End && (depth > 0 || !self.is(";")) {
            depth += matches!(self.peek(), Tok::Punct("(" | "[" | "{")) as i32 - matches!(self.peek(), Tok::Punct(")" | "]" | "}")) as i32;
            self.at += 1;
        }
        self.at += 1;
    }

    fn starts(&self, word: &str) -> bool {
        self.word(word) && matches!(self.ahead(1), Tok::Ident(_))
    }

    fn block(&mut self) -> Res<Block> {
        self.expect("{")?;
        let mut stmts = Vec::new();
        loop {
            let span = self.span();
            let start = self.at;
            let mut push = |kind| stmts.push(Stmt { kind, span });
            if self.eat("}") {
                return Ok(Block { stmts, tail: None });
            }
            if self.eat(";") {
                continue;
            }
            if self.starts("fact") {
                self.skip_fact();
                continue;
            }
            if self.starts("update") {
                self.at += 1;
                self.bare_expr()?;
                self.at += 1;
                self.block()?;
                self.at += 1;
                let expr = Expr { kind: ExprKind::Block(self.block()?), span };
                if self.eat("}") {
                    return Ok(Block { stmts, tail: Some(Box::new(expr)) });
                }
                push(StmtKind::Expr(expr));
                continue;
            }
            if self.eat_word("let") {
                let name = self.ident()?;
                let annotation = if self.eat(":") { Some(self.expr()?) } else { None };
                self.expect("=")?;
                let value = self.expr()?;
                self.expect(";")?;
                push(StmtKind::Let(name, annotation, value));
            } else if self.eat_word("while") {
                let condition = self.bare_expr()?;
                push(StmtKind::While(condition, self.block()?));
            } else if self.eat_word("for") {
                let name = self.ident()?;
                if !self.eat_word("in") {
                    return fail(self.span(), "expected `in`");
                }
                let from = self.bare_expr()?;
                if self.eat("..") {
                    let to = self.bare_expr()?;
                    push(StmtKind::For(name, from, to, self.block()?));
                } else {
                    push(StmtKind::Each(name, from, self.block()?));
                }
            } else if self.eat_word("break") {
                self.expect(";")?;
                push(StmtKind::Break);
            } else if self.eat_word("continue") {
                self.expect(";")?;
                push(StmtKind::Continue);
            } else if self.eat_word("return") {
                let value = if self.is(";") { None } else { Some(self.expr()?) };
                self.expect(";")?;
                push(StmtKind::Return(value));
            } else if self.word("if") || self.is("{") {
                let expr = self.primary()?;
                if self.eat("}") {
                    return Ok(Block { stmts, tail: Some(Box::new(expr)) });
                }
                self.eat(";");
                push(StmtKind::Expr(expr));
            } else {
                let expr = self.expr()?;
                if self.eat("=") {
                    let value = self.expr()?;
                    self.expect(";")?;
                    push(StmtKind::Assign(expr, value));
                } else if let Some((_, operator)) = COMPOUND.iter().find(|(punct, _)| self.is(punct)) {
                    self.at += 1;
                    let value = self.expr()?;
                    self.expect(";")?;
                    let place = self.reparse(start)?;
                    let sum = Expr { kind: ExprKind::Binary(*operator, Box::new(expr), Box::new(value)), span };
                    push(StmtKind::Assign(place, sum));
                } else if self.eat("}") {
                    return Ok(Block { stmts, tail: Some(Box::new(expr)) });
                } else if self.eat(";") {
                    push(StmtKind::Expr(expr));
                } else {
                    return fail(self.span(), format!("expected `;`, found {}", self.shown()));
                }
            }
        }
    }

    fn reparse(&mut self, start: usize) -> Res<Expr> {
        let resume = self.at;
        self.at = start;
        let place = self.expr()?;
        self.at = resume;
        Ok(place)
    }

    pub fn expr(&mut self) -> Res<Expr> {
        self.binary(0, true)
    }

    fn bare_expr(&mut self) -> Res<Expr> {
        self.binary(0, false)
    }

    fn binary(&mut self, level: usize, literals: bool) -> Res<Expr> {
        let operators = LEVELS.get(level).copied().unwrap_or(FACTORS);
        let next = |parser: &mut Parser| if level == LEVELS.len() { parser.cast(literals) } else { parser.binary(level + 1, literals) };
        let mut left = next(self)?;
        while let Some((_, operator)) = operators.iter().find(|(punct, _)| self.is(punct) && !(self.angled && *punct == ">>")) {
            let span = self.span();
            self.at += 1;
            let right = next(self)?;
            left = Expr { kind: ExprKind::Binary(*operator, Box::new(left), Box::new(right)), span };
        }
        Ok(left)
    }

    fn cast(&mut self, literals: bool) -> Res<Expr> {
        let mut value = self.unary(literals)?;
        while self.word("as") {
            let span = self.span();
            self.at += 1;
            let target = self.unary(literals)?;
            value = Expr { kind: ExprKind::As(Box::new(value), Box::new(target)), span };
        }
        Ok(value)
    }

    fn unary(&mut self, literals: bool) -> Res<Expr> {
        let span = self.span();
        let wrap = |parser: &mut Parser, make: &dyn Fn(Box<Expr>) -> ExprKind| Ok(Expr { kind: make(Box::new(parser.unary(literals)?)), span });
        if self.eat("-") {
            return wrap(self, &|inner| ExprKind::Unary(Unary::Neg, inner));
        }
        if self.eat("!") {
            return wrap(self, &|inner| ExprKind::Unary(Unary::Not, inner));
        }
        if self.eat("*") {
            return wrap(self, &|inner| ExprKind::Unary(Unary::Deref, inner));
        }
        if self.eat("&") {
            let mutable = self.eat_word("mut");
            if !mutable {
                self.eat_word("const");
            }
            return wrap(self, &|inner| ExprKind::Ref(mutable, inner));
        }
        self.postfix(literals)
    }

    fn arguments(&mut self) -> Res<Vec<Arg>> {
        let mut arguments = Vec::new();
        while !self.eat(")") {
            let named = matches!(self.peek(), Tok::Ident(_)) && matches!(self.ahead(1), Tok::Punct(":"));
            let name = if named { Some(self.ident()?) } else { None };
            self.at += named as usize;
            let ideal = named && self.word("ideal") && !matches!(self.ahead(1), Tok::Ident(word) if word == "fn");
            self.at += ideal as usize;
            let value = self.expr()?;
            if !ideal {
                arguments.push(Arg { name, value });
            }
            if !self.is(")") {
                self.expect(",")?;
            }
        }
        Ok(arguments)
    }

    fn postfix(&mut self, literals: bool) -> Res<Expr> {
        let mut value = self.primary()?;
        loop {
            let span = self.span();
            if self.eat("(") {
                let arguments = self.arguments()?;
                let makes_type = matches!(&value.kind, ExprKind::Name(name) if name == "make_type");
                value = if makes_type {
                    let items = if self.eat_word("impl") { self.members()? } else { Vec::new() };
                    let body = Body { fields: Vec::new(), items };
                    Expr { kind: ExprKind::MakeType(arguments, Rc::new(body)), span }
                } else {
                    Expr { kind: ExprKind::Call(Box::new(value), arguments), span }
                };
            } else if self.eat(".") {
                value = Expr { kind: ExprKind::Field(Box::new(value), self.ident()?), span };
            } else if self.is("<") && self.applies() {
                let arguments = self.applied()?;
                if !arguments.is_empty() {
                    value = Expr { kind: ExprKind::Call(Box::new(value), arguments), span };
                }
            } else if self.is("::") && matches!(self.ahead(1), Tok::Punct("<")) {
                self.at += 1;
            } else if self.eat("::") {
                value = Expr { kind: ExprKind::Path(Box::new(value), self.ident()?), span };
            } else if self.eat("[") {
                let index = self.expr()?;
                let slice = self.eat("..");
                if slice {
                    self.expr()?;
                }
                self.expect("]")?;
                value = Expr { kind: if slice { ExprKind::Slice(Box::new(value), Box::new(index)) } else { ExprKind::Index(Box::new(value), Box::new(index)) }, span };
            } else if literals && self.starts_literal(&value) {
                self.at += 1;
                let mut fields = Vec::new();
                while !self.eat("}") {
                    let name = self.ident()?;
                    self.expect(":")?;
                    fields.push((name, self.expr()?));
                    if !self.is("}") {
                        self.expect(",")?;
                    }
                }
                value = Expr { kind: ExprKind::Literal(Box::new(value), fields), span };
            } else {
                return Ok(value);
            }
        }
    }

    fn starts_literal(&self, value: &Expr) -> bool {
        let names_type = matches!(value.kind, ExprKind::Name(_) | ExprKind::Path(..) | ExprKind::Call(..));
        let empty = matches!(self.ahead(1), Tok::Punct("}"));
        let field = matches!(self.ahead(1), Tok::Ident(_)) && matches!(self.ahead(2), Tok::Punct(":"));
        names_type && self.is("{") && (empty || field)
    }

    fn primary(&mut self) -> Res<Expr> {
        let span = self.span();
        let own = |kind| Ok(Expr { kind, span });
        match self.peek().clone() {
            Tok::Int(value) => {
                self.at += 1;
                own(ExprKind::Int(value))
            }
            Tok::Str(value) => {
                self.at += 1;
                own(ExprKind::Str(Rc::new(value)))
            }
            Tok::Format(parts) => {
                self.at += 1;
                let piece = |part| match part {
                    Part::Text(text) => Ok(Piece::Text(Rc::new(text))),
                    Part::Hole(tokens) => {
                        let mut parser = Parser { tokens, at: 0, angled: false, erased: Vec::new() };
                        let hole = parser.expr()?;
                        if parser.peek() == &Tok::End { Ok(Piece::Hole(hole)) } else { fail(parser.span(), format!("expected `}}`, found {}", parser.shown())) }
                    }
                };
                own(ExprKind::Format(parts.into_iter().map(piece).collect::<Res<_>>()?))
            }
            Tok::Punct("(") => {
                self.at += 1;
                if self.eat(")") {
                    return own(ExprKind::Unit);
                }
                let inner = self.expr()?;
                self.expect(")")?;
                Ok(inner)
            }
            Tok::Punct("[") => {
                self.at += 1;
                let mut elements = Vec::new();
                while !self.eat("]") {
                    elements.push(self.expr()?);
                    if elements.len() == 1 && self.eat(";") {
                        let count = self.expr()?;
                        self.expect("]")?;
                        return own(ExprKind::Repeat(Box::new(elements.remove(0)), Box::new(count)));
                    }
                    if !self.is("]") {
                        self.expect(",")?;
                    }
                }
                own(ExprKind::List(elements))
            }
            Tok::Punct("{") => own(ExprKind::Block(self.block()?)),
            Tok::Ident(word) => {
                self.at += 1;
                match word.as_str() {
                    "true" => own(ExprKind::Bool(true)),
                    "false" => own(ExprKind::Bool(false)),
                    "if" => {
                        let condition = self.bare_expr()?;
                        let then = self.block()?;
                        let otherwise = if self.eat_word("else") {
                            let span = self.span();
                            Some(Box::new(if self.word("if") { self.primary()? } else { Expr { kind: ExprKind::Block(self.block()?), span } }))
                        } else {
                            None
                        };
                        own(ExprKind::If(Box::new(condition), then, otherwise))
                    }
                    "struct" => {
                        let body = self.body()?;
                        own(ExprKind::Struct(Rc::new(body)))
                    }
                    "fn" if self.is("(") => own(ExprKind::Fn(Rc::new(self.function(false, None, span)?))),
                    "ideal" if self.eat_word("fn") => own(ExprKind::Fn(Rc::new(self.function(true, None, span)?))),
                    "forall" => {
                        self.expect("(")?;
                        self.arguments()?;
                        if self.eat_word("where") {
                            self.bare_expr()?;
                        }
                        self.block()?;
                        own(ExprKind::Forall)
                    }
                    _ => own(ExprKind::Name(word)),
                }
            }
            _ => fail(span, format!("expected an expression, found {}", self.shown())),
        }
    }
}
