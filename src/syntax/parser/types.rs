use super::Parser;
use crate::diagnostics::{Diagnostic, Result};
use crate::syntax::ast::*;
use crate::syntax::lexer::Token;

impl Parser {
    pub(super) fn type_expr(&mut self) -> Result<TypeExpr> {
        let first = self.type_primary()?;
        if !self.at(&Token::Pipe) {
            return Ok(first);
        }
        let mut members = vec![first];
        while self.eat(&Token::Pipe) {
            members.push(self.type_primary()?);
        }
        let span = members[0].span.to(self.previous_span());
        Ok(TypeExpr { span, kind: TypeKind::Union(members) })
    }

    fn type_primary(&mut self) -> Result<TypeExpr> {
        let start = self.span();
        let kind = if self.eat(&Token::Amp) {
            let kind = if self.eat_keyword("mut") {
                RefKind::Mutable
            } else if self.eat_keyword("const") {
                RefKind::Const
            } else {
                RefKind::Perfect
            };
            TypeKind::Ref { kind, inner: Box::new(self.type_primary()?) }
        } else if self.eat_keyword("shape") {
            self.expect(&Token::LParen, "`(`")?;
            let inner = self.type_expr()?;
            self.expect(&Token::RParen, "`)`")?;
            TypeKind::Shape(Box::new(inner))
        } else if self.eat_keyword("ideal") {
            TypeKind::Ideal(Box::new(self.type_primary()?))
        } else if self.eat_keyword("never") {
            TypeKind::Never
        } else if self.eat(&Token::LParen) {
            self.expect(&Token::RParen, "`)`")?;
            TypeKind::Unit
        } else if self.eat_keyword("struct") {
            self.struct_body()?
        } else if self.eat_keyword("pattern") {
            self.pattern_body()?
        } else if self.eat_keyword("fn") {
            self.expect(&Token::LParen, "`(`")?;
            let params = self.comma_separated(&Token::RParen, |parser| parser.type_expr())?;
            let ret = if self.eat(&Token::Arrow) { Some(Box::new(self.type_expr()?)) } else { None };
            TypeKind::Fn { params, ret }
        } else if self.at_keyword("array") && (matches!(self.peek_at(1), Some(Token::LParen)) || (self.keyword_at(1, "mut") && matches!(self.peek_at(2), Some(Token::LParen)))) {
            self.advance();
            let mutable = self.eat_keyword("mut");
            self.array_type(mutable)?
        } else if self.at_keyword("Self") && !matches!(self.peek_at(1), Some(Token::ColonColon)) {
            self.advance();
            TypeKind::SelfType
        } else {
            TypeKind::Path(self.path_in_type_position()?)
        };
        Ok(TypeExpr { span: start.to(self.previous_span()), kind })
    }

    fn array_type(&mut self, mutable: bool) -> Result<TypeKind> {
        let span = self.previous_span();
        self.expect(&Token::LParen, "`(`")?;
        let args = self.comma_separated(&Token::RParen, |parser| parser.generic_arg())?;
        let named = |name: &str| args.iter().find(|a| a.name.as_ref().is_some_and(|n| n.name == name)).map(|a| &a.value);
        match (named("type"), named("n")) {
            (Some(GenericValue::Type(element)), Some(GenericValue::Ideal(length))) => Ok(TypeKind::Array { mutable, element: Box::new(element.clone()), length: Box::new(length.clone()) }),
            _ => Err(Diagnostic::new(span, "`array` takes `type: T` and `n: ideal <length>`")),
        }
    }

    fn struct_body(&mut self) -> Result<TypeKind> {
        self.expect(&Token::LBrace, "`{`")?;
        let mut fields = Vec::new();
        let mut inner_types = Vec::new();
        while !self.eat(&Token::RBrace) {
            if self.at_keyword("type") {
                inner_types.push(self.type_decl()?);
                continue;
            }
            let name = self.ident()?;
            self.expect(&Token::Colon, "`:`")?;
            let ty = self.type_expr()?;
            let constraints = self.where_clause()?;
            self.expect(&Token::Semi, "`;`")?;
            fields.push(Field { name, ty, constraints });
        }
        Ok(TypeKind::Struct { fields, inner_types })
    }

    fn pattern_body(&mut self) -> Result<TypeKind> {
        self.expect(&Token::LBrace, "`{`")?;
        let variants = self.comma_separated(&Token::RBrace, |parser| {
            let name = parser.ident()?;
            let payload = if parser.eat(&Token::LParen) {
                let ty = parser.type_expr()?;
                parser.expect(&Token::RParen, "`)`")?;
                Some(ty)
            } else {
                None
            };
            Ok(Variant { name, payload })
        })?;
        Ok(TypeKind::Pattern { variants })
    }

    pub(super) fn path_in_type_position(&mut self) -> Result<Path> {
        let start = self.span();
        let mut segments = vec![self.type_path_segment()?];
        while self.eat(&Token::ColonColon) {
            segments.push(self.type_path_segment()?);
        }
        Ok(Path { segments, span: start.to(self.previous_span()) })
    }

    fn type_path_segment(&mut self) -> Result<PathSegment> {
        let name = self.path_segment_name()?;
        let generics = if self.eat(&Token::Lt) {
            self.comma_separated(&Token::Gt, |parser| parser.generic_arg())?
        } else if self.at(&Token::LParen) && is_builtin_type_constructor(&name.name) {
            self.advance();
            self.comma_separated(&Token::RParen, |parser| parser.generic_arg())?
        } else {
            Vec::new()
        };
        Ok(PathSegment { name, generics })
    }

    pub(super) fn path_segment_name(&mut self) -> Result<Ident> {
        if self.at_keyword("Self") {
            let span = self.advance().map(|lexed| lexed.span).unwrap_or(self.end);
            return Ok(Ident { name: "Self".to_owned(), span });
        }
        self.ident()
    }

    pub(super) fn generic_arg(&mut self) -> Result<GenericArg> {
        let name = match (self.peek(), self.peek_at(1)) {
            (Some(Token::Ident(name)), Some(Token::Colon)) => {
                let name = Ident { name: name.clone(), span: self.span() };
                self.advance();
                self.advance();
                Some(name)
            }
            _ => None,
        };
        let value = if self.eat_keyword("ideal") {
            GenericValue::Ideal(self.with_struct_literals(false, |parser| parser.generic_expr())?)
        } else if self.generic_arg_is_expression() {
            GenericValue::Expr(self.with_struct_literals(true, |parser| parser.generic_expr())?)
        } else {
            GenericValue::Type(self.type_expr()?)
        };
        Ok(GenericArg { name, value })
    }

    fn generic_arg_is_expression(&self) -> bool {
        match self.peek() {
            Some(Token::Integer(_) | Token::Str(_) | Token::Minus) => true,
            Some(Token::Ident(name)) if name == "true" || name == "false" => true,
            Some(Token::Ident(_)) => {
                let mut offset = 1;
                while matches!(self.peek_at(offset), Some(Token::ColonColon)) {
                    offset += 2;
                }
                matches!(self.peek_at(offset), Some(Token::LBrace))
            }
            _ => false,
        }
    }
}

fn is_builtin_type_constructor(name: &str) -> bool {
    matches!(name, "unique" | "shared" | "make_type")
}
