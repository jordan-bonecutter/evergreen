use super::Parser;
use crate::diagnostics::Result;
use crate::syntax::ast::*;
use crate::syntax::lexer::Token;

impl Parser {
    pub(super) fn module(&mut self) -> Result<Module> {
        let mut items = Vec::new();
        while self.peek().is_some() {
            items.push(self.item()?);
        }
        Ok(Module { items })
    }

    fn item(&mut self) -> Result<Item> {
        let start = self.span();
        let visibility = self.visibility();
        let kind = if self.eat_keyword("use") {
            let path = self.path_in_type_position()?;
            self.expect(&Token::Semi, "`;`")?;
            ItemKind::Use(path)
        } else if self.at_keyword("type") || self.at_keyword("opaque") {
            ItemKind::Type(self.type_decl()?)
        } else if self.eat_keyword("tag") {
            let name = self.ident()?;
            self.expect(&Token::Semi, "`;`")?;
            ItemKind::Tag(name)
        } else if self.at_keyword("ideal") && self.keyword_at(1, "trait") {
            self.advance();
            self.advance();
            ItemKind::Trait(self.trait_decl(true)?)
        } else if self.at_keyword("ideal") && self.keyword_at(1, "impl") {
            self.advance();
            self.advance();
            ItemKind::Impl(self.impl_decl(true)?)
        } else if self.eat_keyword("trait") {
            ItemKind::Trait(self.trait_decl(false)?)
        } else if self.eat_keyword("impl") {
            ItemKind::Impl(self.impl_decl(false)?)
        } else if self.at_keyword("const") && !self.keyword_at(1, "method") {
            ItemKind::Const(self.const_decl()?)
        } else if self.at_function_header() {
            ItemKind::Fn(self.fn_decl()?)
        } else if self.eat_keyword("prop") {
            ItemKind::Prop(self.prop_decl()?)
        } else {
            return Err(self.error("expected item"));
        };
        Ok(Item { visibility, span: start.to(self.previous_span()), kind })
    }

    fn visibility(&mut self) -> Visibility {
        if self.eat_keyword("pub") { Visibility::Public } else { Visibility::Private }
    }

    fn at_function_header(&self) -> bool {
        self.at_keyword("fn")
            || self.at_keyword("ideal") && self.keyword_at(1, "fn")
            || self.at_keyword("lemma")
            || self.at_keyword("extern")
            || self.at_keyword("method")
            || (self.at_keyword("mut") || self.at_keyword("const")) && self.keyword_at(1, "method")
    }

    pub(super) fn type_decl(&mut self) -> Result<TypeDecl> {
        let opaque = self.eat_keyword("opaque");
        self.expect_keyword("type")?;
        let name = self.ident()?;
        let generics = self.generics()?;
        self.expect(&Token::Eq, "`=`")?;
        let body = self.type_expr()?;
        let constraints = self.where_clause()?;
        let braced_body = matches!(body.kind, TypeKind::Struct { .. } | TypeKind::Pattern { .. });
        let braced_constraints = constraints.len() > 1 || self.previous_span_is_brace();
        if !(braced_body && constraints.is_empty()) && !braced_constraints {
            self.expect(&Token::Semi, "`;`")?;
        } else {
            self.eat(&Token::Semi);
        }
        Ok(TypeDecl { opaque, name, generics, body, constraints })
    }

    fn previous_span_is_brace(&self) -> bool {
        self.tokens.get(self.position.wrapping_sub(1)).is_some_and(|lexed| lexed.token == Token::RBrace)
    }

    pub(super) fn generics(&mut self) -> Result<Generics> {
        if !self.eat(&Token::Lt) {
            return Ok(Generics::default());
        }
        let params = self.comma_separated(&Token::Gt, |parser| parser.generic_param())?;
        Ok(Generics { params })
    }

    fn generic_param(&mut self) -> Result<GenericParam> {
        let name = self.ident()?;
        let kind = if self.eat(&Token::Colon) {
            if self.eat_keyword("ideal") {
                if self.eat_keyword("type") { GenericKind::IdealType } else { GenericKind::IdealValue(self.type_expr()?) }
            } else {
                let mut bounds = vec![self.path_in_type_position()?];
                while self.eat(&Token::Plus) {
                    bounds.push(self.path_in_type_position()?);
                }
                GenericKind::Type { bounds }
            }
        } else {
            GenericKind::Type { bounds: Vec::new() }
        };
        let default = if self.eat(&Token::Eq) { Some(self.type_expr()?) } else { None };
        Ok(GenericParam { name, kind, default })
    }

    pub(super) fn where_clause(&mut self) -> Result<Vec<FactDecl>> {
        if !self.eat_keyword("where") {
            return Ok(Vec::new());
        }
        if self.eat(&Token::LBrace) {
            let mut facts = Vec::new();
            while !self.eat(&Token::RBrace) {
                facts.push(self.fact_decl()?);
                self.expect(&Token::Semi, "`;`")?;
            }
            return Ok(facts);
        }
        Ok(vec![self.fact_decl()?])
    }

    fn fact_decl(&mut self) -> Result<FactDecl> {
        let start = self.span();
        let name = if self.eat_keyword("fact") {
            let name = self.ident()?;
            self.expect(&Token::Eq, "`=`")?;
            Some(name)
        } else {
            None
        };
        let proposition = self.with_struct_literals(false, |parser| parser.expr())?;
        Ok(FactDecl { name, proposition, span: start.to(self.previous_span()) })
    }

    fn trait_decl(&mut self, ideal: bool) -> Result<TraitDecl> {
        let name = self.ident()?;
        let generics = self.generics()?;
        let constraints = self.where_clause()?;
        let members = self.members()?;
        Ok(TraitDecl { ideal, name, generics, constraints, members })
    }

    fn impl_decl(&mut self, ideal: bool) -> Result<ImplDecl> {
        let generics = self.generics()?;
        let first = self.type_expr()?;
        let (trait_path, target) = match (self.eat_keyword("for"), first.kind, ideal) {
            (true, TypeKind::Path(path), _) => (Some(path), Some(self.type_expr()?)),
            (true, ..) => return Err(self.error("expected trait path before `for`")),
            (false, TypeKind::Path(path), true) => (Some(path), None),
            (false, kind, _) => (None, Some(TypeExpr { span: first.span, kind })),
        };
        let members = self.members()?;
        Ok(ImplDecl { ideal, generics, trait_path, target, members })
    }

    fn members(&mut self) -> Result<Vec<Member>> {
        self.expect(&Token::LBrace, "`{`")?;
        let mut members = Vec::new();
        while !self.eat(&Token::RBrace) {
            let start = self.span();
            let visibility = self.visibility();
            let kind = if self.at_keyword("type") {
                MemberKind::Type(self.type_decl()?)
            } else if self.at_keyword("const") && !self.keyword_at(1, "method") {
                MemberKind::Const(self.const_decl()?)
            } else if self.at_keyword("fact") {
                let fact = self.fact_decl()?;
                self.expect(&Token::Semi, "`;`")?;
                MemberKind::Fact(fact)
            } else if self.at_function_header() {
                MemberKind::Fn(self.fn_decl()?)
            } else {
                return Err(self.error("expected impl member"));
            };
            members.push(Member { visibility, span: start.to(self.previous_span()), kind });
        }
        Ok(members)
    }

    fn prop_decl(&mut self) -> Result<PropDecl> {
        let name = self.ident()?;
        self.expect(&Token::LParen, "`(`")?;
        let mut params = Vec::new();
        while !self.eat(&Token::RParen) {
            params.push(self.ident()?);
            if !self.eat(&Token::Comma) {
                self.expect(&Token::RParen, "`)`")?;
                break;
            }
        }
        self.expect(&Token::Eq, "`=`")?;
        let body = self.expr()?;
        self.expect(&Token::Semi, "`;`")?;
        Ok(PropDecl { name, params, body })
    }

    fn const_decl(&mut self) -> Result<ConstDecl> {
        self.expect_keyword("const")?;
        let name = self.ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let ty = self.type_expr()?;
        self.expect(&Token::Eq, "`=`")?;
        let value = self.expr()?;
        self.expect(&Token::Semi, "`;`")?;
        Ok(ConstDecl { name, ty, value })
    }

    fn fn_decl(&mut self) -> Result<FnDecl> {
        let is_extern = self.eat_keyword("extern");
        let is_lemma = self.eat_keyword("lemma");
        let kind = if self.eat_keyword("ideal") { FnKind::Ideal } else { FnKind::Actual };
        let receiver = if is_lemma { Receiver::None } else { self.receiver()? };
        let name = self.ident()?;
        let generics = self.generics()?;
        self.expect(&Token::LParen, "`(`")?;
        let params = self.comma_separated(&Token::RParen, |parser| {
            let name = parser.ident()?;
            parser.expect(&Token::Colon, "`:`")?;
            Ok(Param { name, ty: parser.type_expr()? })
        })?;
        let ret = if self.eat(&Token::Arrow) { Some(self.type_expr()?) } else { None };
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        let mut modifies = Vec::new();
        loop {
            if self.eat_keyword("where") {
                requires.push(self.with_struct_literals(false, |parser| parser.expr())?);
            } else if self.eat_keyword("ensures") {
                ensures.push(self.with_struct_literals(false, |parser| parser.expr())?);
            } else if self.eat_keyword("modifies") {
                loop {
                    let place = self.with_struct_literals(false, |parser| parser.expr())?;
                    let when = if self.eat_keyword("if") { Some(self.with_struct_literals(false, |parser| parser.expr())?) } else { None };
                    modifies.push(Modified { place, when });
                    if !self.eat(&Token::Comma) {
                        break;
                    }
                }
            } else {
                break;
            }
        }
        let body = if is_extern {
            self.expect_keyword("by")?;
            let proof = self.proof()?;
            self.expect(&Token::Semi, "`;`")?;
            FnBody::Extern(proof)
        } else if self.eat(&Token::Semi) {
            FnBody::Abstract
        } else if self.eat(&Token::Eq) {
            FnBody::Op(self.registration()?)
        } else if is_lemma {
            FnBody::Lemma(self.block()?)
        } else {
            FnBody::Block(self.block()?)
        };
        Ok(FnDecl { kind, name, generics, receiver, params, ret, requires, ensures, modifies, body })
    }

    fn registration(&mut self) -> Result<Registration> {
        let start = self.expect_keyword("register_op")?;
        self.expect(&Token::LParen, "`(`")?;
        let emitter = match self.expr()?.kind {
            ExprKind::Path(path) => path,
            _ => return Err(self.error("expected the name of the ideal function that emits this op")),
        };
        let (mut operands, mut result, mut clobbers, mut atomic) = (None, None, None, None);
        while self.eat(&Token::Comma) && !self.at(&Token::RParen) {
            let name = self.ident()?;
            self.expect(&Token::Colon, "`:`")?;
            let value = self.expr()?;
            match (name.name.as_str(), &value.kind) {
                ("operands", _) => operands = Some(value),
                ("result", _) => result = Some(value),
                ("clobbers", _) => clobbers = Some(value),
                ("atomic", ExprKind::Bool(tagged)) => atomic = Some(*tagged),
                ("atomic", _) => return Err(crate::diagnostics::Diagnostic::new(value.span, "`atomic` is `true` or `false`")),
                _ => return Err(crate::diagnostics::Diagnostic::new(name.span, "`register_op` takes `operands`, `result`, `clobbers` and `atomic`")),
            }
        }
        self.expect(&Token::RParen, "`)`")?;
        let end = self.expect(&Token::Semi, "`;`")?;
        let atomic = atomic.ok_or_else(|| crate::diagnostics::Diagnostic::new(start, "`register_op` must say whether the op is `atomic`"))?;
        Ok(Registration { emitter, operands, result, clobbers, atomic, span: start.to(end) })
    }

    fn receiver(&mut self) -> Result<Receiver> {
        if self.eat_keyword("fn") {
            return Ok(Receiver::None);
        }
        let qualifier = if self.eat_keyword("mut") {
            Some(Receiver::Mutable)
        } else if self.eat_keyword("const") {
            Some(Receiver::Const)
        } else {
            None
        };
        self.expect_keyword("method")?;
        if self.eat(&Token::Amp) {
            Ok(qualifier.unwrap_or(Receiver::Perfect))
        } else if qualifier.is_some() {
            Err(self.error("expected `&` after qualified `method`"))
        } else {
            Ok(Receiver::Value)
        }
    }
}
