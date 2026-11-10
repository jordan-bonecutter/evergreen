use num_bigint::BigInt;

use super::Parser;
use crate::diagnostics::Result;
use crate::syntax::ast::*;
use crate::source::Span;
use crate::syntax::lexer::{Token, lex_from, unescape};

impl Parser {
    pub(super) fn expr(&mut self) -> Result<Expr> {
        self.iff()
    }

    fn iff(&mut self) -> Result<Expr> {
        let left = self.implies()?;
        if self.eat(&Token::Iff) {
            let right = self.implies()?;
            return Ok(binary(BinaryOp::Iff, left, right));
        }
        Ok(left)
    }

    fn implies(&mut self) -> Result<Expr> {
        let left = self.or()?;
        if self.eat(&Token::Implies) {
            let right = self.implies()?;
            return Ok(binary(BinaryOp::Implies, left, right));
        }
        Ok(left)
    }

    fn or(&mut self) -> Result<Expr> {
        let mut left = self.and()?;
        while self.eat(&Token::OrOr) {
            left = binary(BinaryOp::Or, left, self.and()?);
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Expr> {
        let mut left = self.comparison()?;
        while self.eat(&Token::AndAnd) {
            left = binary(BinaryOp::And, left, self.comparison()?);
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Expr> {
        let left = self.bit_or()?;
        let op = match self.peek() {
            Some(Token::EqEq) => BinaryOp::Eq,
            Some(Token::Ne) => BinaryOp::Ne,
            Some(Token::Lt) => BinaryOp::Lt,
            Some(Token::Le) => BinaryOp::Le,
            Some(Token::Gt) => BinaryOp::Gt,
            Some(Token::Ge) => BinaryOp::Ge,
            _ => return Ok(left),
        };
        self.advance();
        let right = self.bit_or()?;
        Ok(binary(op, left, right))
    }

    pub(super) fn generic_expr(&mut self) -> Result<Expr> {
        self.bit_or()
    }

    fn bit_or(&mut self) -> Result<Expr> {
        let mut left = self.bit_xor()?;
        while self.at(&Token::Pipe) {
            self.advance();
            left = binary(BinaryOp::BitOr, left, self.bit_xor()?);
        }
        Ok(left)
    }

    fn bit_xor(&mut self) -> Result<Expr> {
        let mut left = self.bit_and()?;
        while self.at(&Token::Caret) {
            self.advance();
            left = binary(BinaryOp::BitXor, left, self.bit_and()?);
        }
        Ok(left)
    }

    fn bit_and(&mut self) -> Result<Expr> {
        let mut left = self.shift()?;
        while self.at(&Token::Amp) && !matches!(self.peek_at(1), Some(Token::Amp)) {
            self.advance();
            left = binary(BinaryOp::BitAnd, left, self.shift()?);
        }
        Ok(left)
    }

    fn shift(&mut self) -> Result<Expr> {
        let mut left = self.additive()?;
        loop {
            let op = match (self.peek(), self.peek_at(1)) {
                (Some(Token::Lt), Some(Token::Lt)) if self.adjacent() => BinaryOp::Shl,
                (Some(Token::Gt), Some(Token::Gt)) if self.adjacent() => BinaryOp::Shr,
                _ => return Ok(left),
            };
            self.advance();
            self.advance();
            left = binary(op, left, self.additive()?);
        }
    }

    fn additive(&mut self) -> Result<Expr> {
        let mut left = self.multiplicative()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => BinaryOp::Add,
                Some(Token::PlusPlus) => BinaryOp::Concat,
                Some(Token::Minus) => BinaryOp::Sub,
                _ => return Ok(left),
            };
            self.advance();
            left = binary(op, left, self.multiplicative()?);
        }
    }

    fn multiplicative(&mut self) -> Result<Expr> {
        let mut left = self.cast()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => BinaryOp::Mul,
                Some(Token::Slash) => BinaryOp::Div,
                Some(Token::Percent) => BinaryOp::Rem,
                _ => return Ok(left),
            };
            self.advance();
            left = binary(op, left, self.cast()?);
        }
    }

    fn cast(&mut self) -> Result<Expr> {
        let mut operand = self.unary()?;
        loop {
            if self.eat_keyword("as") {
                let ty = self.type_expr()?;
                let span = operand.span.to(ty.span);
                operand = Expr { span, kind: ExprKind::Cast(Box::new(operand), ty) };
            } else if self.eat_keyword("is") {
                let tag = self.path_in_type_position()?;
                let span = operand.span.to(tag.span);
                operand = Expr { span, kind: ExprKind::Is(Box::new(operand), tag) };
            } else {
                return Ok(operand);
            }
        }
    }

    fn unary(&mut self) -> Result<Expr> {
        let start = self.span();
        let op = match self.peek() {
            Some(Token::Star) => UnaryOp::Deref,
            Some(Token::Bang) => UnaryOp::Not,
            Some(Token::Minus) => UnaryOp::Negate,
            Some(Token::Amp) => {
                self.advance();
                let kind = if self.eat_keyword("mut") {
                    RefKind::Mutable
                } else if self.eat_keyword("const") {
                    RefKind::Const
                } else {
                    RefKind::Perfect
                };
                let operand = self.unary()?;
                return Ok(Expr { span: start.to(operand.span), kind: ExprKind::Unary(UnaryOp::Ref(kind), Box::new(operand)) });
            }
            _ => return self.postfix(),
        };
        self.advance();
        let operand = self.unary()?;
        Ok(Expr { span: start.to(operand.span), kind: ExprKind::Unary(op, Box::new(operand)) })
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut expr = self.primary()?;
        loop {
            if self.eat(&Token::Dot) {
                let name = self.ident()?;
                let generics = if self.at(&Token::ColonColon) && self.peek_at(1) == Some(&Token::Lt) {
                    self.advance();
                    self.advance();
                    self.comma_separated(&Token::Gt, |parser| parser.generic_arg())?
                } else {
                    Vec::new()
                };
                if self.eat(&Token::LParen) {
                    let args = self.with_struct_literals(true, |parser| parser.comma_separated(&Token::RParen, |parser| parser.expr()))?;
                    let span = expr.span.to(self.previous_span());
                    expr = Expr { span, kind: ExprKind::MethodCall { receiver: Box::new(expr), method: name, generics, args } };
                } else {
                    let span = expr.span.to(name.span);
                    expr = Expr { span, kind: ExprKind::Field(Box::new(expr), name) };
                }
            } else if self.eat(&Token::LBracket) {
                let index = self.with_struct_literals(true, |parser| parser.expr())?;
                let sliced = self.eat(&Token::DotDot);
                let high = if sliced && !self.at(&Token::RBracket) { Some(Box::new(self.with_struct_literals(true, |parser| parser.expr())?)) } else { None };
                self.expect(&Token::RBracket, "`]`")?;
                let span = expr.span.to(self.previous_span());
                expr = if sliced {
                    Expr { span, kind: ExprKind::Slice { base: Box::new(expr), low: Box::new(index), high } }
                } else {
                    Expr { span, kind: ExprKind::Index(Box::new(expr), Box::new(index)) }
                };
            } else if self.eat(&Token::LParen) {
                let args = self.with_struct_literals(true, |parser| parser.comma_separated(&Token::RParen, |parser| parser.expr()))?;
                let span = expr.span.to(self.previous_span());
                expr = Expr { span, kind: ExprKind::Call { callee: Box::new(expr), args } };
            } else {
                return Ok(expr);
            }
        }
    }

    fn primary(&mut self) -> Result<Expr> {
        let start = self.span();
        let kind = match self.peek() {
            Some(Token::Integer(digits)) => {
                let value: BigInt = digits.parse().expect("lexer guarantees digits");
                self.advance();
                ExprKind::Integer(value)
            }
            Some(Token::Decimal(digits)) => {
                let value = decimal(digits);
                self.advance();
                ExprKind::Rational(value)
            }
            Some(Token::Char(value)) => {
                let value = *value;
                self.advance();
                ExprKind::Char(value)
            }
            Some(Token::Str(text)) => {
                let text = text.clone();
                self.advance();
                ExprKind::Str(text)
            }
            Some(Token::Interpolated(raw)) => {
                let raw = raw.clone();
                let start = self.span().start + 2;
                self.advance();
                ExprKind::Interpolated(self.interpolation(&raw, start)?)
            }
            Some(Token::LBracket) => {
                self.advance();
                ExprKind::List(self.with_struct_literals(true, |parser| parser.comma_separated(&Token::RBracket, |parser| parser.expr()))?)
            }
            Some(Token::LParen) => {
                self.advance();
                if self.eat(&Token::RParen) {
                    ExprKind::Unit
                } else {
                    let inner = self.with_struct_literals(true, |parser| parser.expr())?;
                    self.expect(&Token::RParen, "`)`")?;
                    return Ok(inner);
                }
            }
            Some(Token::LBrace) => ExprKind::Block(self.block()?),
            Some(Token::Amp | Token::Ident(_)) if self.at_type_literal() => {
                let ty = self.type_expr()?;
                if self.at(&Token::ColonColon) {
                    return self.associated_path(ty);
                }
                ExprKind::Type(ty)
            }
            Some(Token::Ident(name)) => match name.as_str() {
                "true" => { self.advance(); ExprKind::Bool(true) }
                "false" => { self.advance(); ExprKind::Bool(false) }
                "self" => { self.advance(); ExprKind::SelfValue }
                "if" => return self.if_expr(),
                "match" => return self.match_expr(),
                "update" => return self.update_expr(),
                "forall" => return self.forall(),
                "typeof" => ExprKind::TypeOf(Box::new(self.keyword_call("typeof")?)),
                "old" => ExprKind::Old(Box::new(self.keyword_call("old")?)),
                "plane" => ExprKind::Plane(Box::new(self.keyword_call("plane")?)),
                _ => return self.path_expr(),
            },
            _ => return Err(self.error("expected expression")),
        };
        Ok(Expr { span: start.to(self.previous_span()), kind })
    }

    fn at_type_literal(&self) -> bool {
        match self.peek() {
            Some(Token::Amp) => false,
            Some(Token::Ident(name)) => matches!(name.as_str(), "shape" | "struct" | "never") || name == "list" && matches!(self.peek_at(1), Some(Token::Lt)),
            _ => false,
        }
    }

    fn interpolation(&mut self, raw: &str, start: u32) -> Result<Vec<Part>> {
        let mut parts = Vec::new();
        let mut rest = raw;
        while !rest.is_empty() {
            let open = find_open(rest);
            if open > 0 {
                parts.push(Part::Text(unescape(&rest[..open])));
            }
            rest = &rest[open..];
            if rest.is_empty() {
                break;
            }
            let offset = start + (raw.len() - rest.len()) as u32 + 1;
            let close = rest.find('}').ok_or_else(|| self.error("unterminated `{` in text"))?;
            let tokens = lex_from(self.file, &rest[1..close], offset).map_err(|span| crate::diagnostics::Diagnostic::new(span, "unrecognized character"))?;
            let end = Span::new(self.file, offset + close as u32 - 1, offset + close as u32 - 1);
            let mut inner = Parser { tokens, position: 0, end, struct_literals_allowed: true, file: self.file };
            parts.push(Part::Code(inner.expr()?));
            if inner.peek().is_some() {
                return Err(inner.error("expected `}`"));
            }
            rest = &rest[close + 1..];
        }
        Ok(parts)
    }

    fn associated_path(&mut self, ty: TypeExpr) -> Result<Expr> {
        let mut segments = Vec::new();
        while self.eat(&Token::ColonColon) {
            segments.push(self.expr_path_segment()?);
        }
        Ok(Expr { span: ty.span.to(self.previous_span()), kind: ExprKind::Associated(ty, segments) })
    }

    fn keyword_call(&mut self, keyword: &str) -> Result<Expr> {
        self.expect_keyword(keyword)?;
        self.expect(&Token::LParen, "`(`")?;
        let inner = self.with_struct_literals(true, |parser| parser.expr())?;
        self.expect(&Token::RParen, "`)`")?;
        Ok(inner)
    }

    fn path_expr(&mut self) -> Result<Expr> {
        let start = self.span();
        let mut segments = vec![self.expr_path_segment()?];
        while self.eat(&Token::ColonColon) {
            segments.push(self.expr_path_segment()?);
        }
        let path = Path { segments, span: start.to(self.previous_span()) };
        if self.struct_literals_allowed && self.at(&Token::LBrace) {
            return self.struct_literal(TypeExpr { span: path.span, kind: TypeKind::Path(path) });
        }
        Ok(Expr { span: path.span, kind: ExprKind::Path(path) })
    }

    fn expr_path_segment(&mut self) -> Result<PathSegment> {
        let name = self.path_segment_name()?;
        let generics = if self.at(&Token::ColonColon) && self.peek_at(1) == Some(&Token::Lt) {
            self.advance();
            self.advance();
            self.comma_separated(&Token::Gt, |parser| parser.generic_arg())?
        } else {
            Vec::new()
        };
        Ok(PathSegment { name, generics })
    }

    fn struct_literal(&mut self, ty: TypeExpr) -> Result<Expr> {
        self.expect(&Token::LBrace, "`{`")?;
        let fields = self.with_struct_literals(true, |parser| {
            parser.comma_separated(&Token::RBrace, |parser| {
                let name = parser.ident()?;
                parser.expect(&Token::Colon, "`:`")?;
                Ok((name, parser.expr()?))
            })
        })?;
        Ok(Expr { span: ty.span.to(self.previous_span()), kind: ExprKind::StructLit { ty, fields } })
    }

    pub(super) fn if_expr(&mut self) -> Result<Expr> {
        let start = self.expect_keyword("if")?;
        let condition = self.with_struct_literals(false, |parser| parser.expr())?;
        let then = self.block()?;
        let otherwise = if self.eat_keyword("else") {
            Some(Box::new(if self.at_keyword("if") {
                self.if_expr()?
            } else {
                let block = self.block()?;
                Expr { span: block.span, kind: ExprKind::Block(block) }
            }))
        } else {
            None
        };
        Ok(Expr { span: start.to(self.previous_span()), kind: ExprKind::If { condition: Box::new(condition), then, otherwise } })
    }

    fn match_expr(&mut self) -> Result<Expr> {
        let start = self.expect_keyword("match")?;
        let scrutinee = self.with_struct_literals(false, |parser| parser.expr())?;
        self.expect(&Token::LBrace, "`{`")?;
        let mut arms = Vec::new();
        while !self.eat(&Token::RBrace) {
            let name = self.ident()?;
            let variant = (name.name != "_").then_some(name.clone());
            let binding = if variant.is_some() && self.eat(&Token::LParen) {
                let binding = self.ident()?;
                self.expect(&Token::RParen, "`)`")?;
                (binding.name != "_").then_some(binding)
            } else {
                None
            };
            self.expect(&Token::Implies, "`=>`")?;
            let body = self.expr()?;
            arms.push(MatchArm { variant, binding, body, span: name.span.to(self.previous_span()) });
            if !self.eat(&Token::Comma) {
                self.expect(&Token::RBrace, "`}`")?;
                break;
            }
        }
        Ok(Expr { span: start.to(self.previous_span()), kind: ExprKind::Match { scrutinee: Box::new(scrutinee), arms } })
    }

    fn forall(&mut self) -> Result<Expr> {
        let start = self.expect_keyword("forall")?;
        self.expect(&Token::LParen, "`(`")?;
        let binder = self.ident()?;
        self.expect(&Token::Colon, "`:`")?;
        let ty = self.type_expr()?;
        self.expect(&Token::RParen, "`)`")?;
        let condition = if self.eat_keyword("where") {
            Some(Box::new(self.with_struct_literals(false, |parser| parser.expr())?))
        } else {
            None
        };
        let body = self.block()?;
        let body = Expr { span: body.span, kind: ExprKind::Block(body) };
        Ok(Expr { span: start.to(self.previous_span()), kind: ExprKind::Forall { binder, ty, condition, body: Box::new(body) } })
    }
}

fn decimal(digits: &str) -> num_rational::BigRational {
    let (mantissa, exponent) = digits.split_once(['e', 'E']).unwrap_or((digits, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let numerator: BigInt = format!("{whole}{fraction}").parse().expect("lexer guarantees digits");
    let exponent: i64 = exponent.parse::<i64>().expect("lexer guarantees an exponent") - fraction.len() as i64;
    let scale = num_rational::BigRational::from_integer(num_traits::pow(BigInt::from(10), exponent.unsigned_abs() as usize));
    let value = num_rational::BigRational::from_integer(numerator);
    if exponent < 0 { value / scale } else { value * scale }
}

fn find_open(text: &str) -> usize {
    let mut escaped = false;
    text.char_indices()
        .find(|(_, c)| {
            let open = *c == '{' && !escaped;
            escaped = *c == '\\' && !escaped;
            open
        })
        .map_or(text.len(), |(index, _)| index)
}

fn binary(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr { span: left.span.to(right.span), kind: ExprKind::Binary(op, Box::new(left), Box::new(right)) }
}
