use super::Parser;
use crate::diagnostics::Result;
use crate::syntax::ast::*;
use crate::syntax::lexer::Token;

impl Parser {
    pub(super) fn block(&mut self) -> Result<Block> {
        let start = self.expect(&Token::LBrace, "`{`")?;
        let mut stmts = Vec::new();
        let mut tail = None;
        self.with_struct_literals(true, |parser| {
            while !parser.at(&Token::RBrace) {
                let stmt = parser.stmt()?;
                match stmt.kind {
                    StmtKind::Expr { expr, terminated: false } if parser.at(&Token::RBrace) => tail = Some(Box::new(expr)),
                    StmtKind::Expr { expr, terminated: false } if !is_block_like(&expr) => {
                        return Err(parser.error("expected `;` after expression"));
                    }
                    kind => stmts.push(Stmt { span: stmt.span, kind }),
                }
            }
            Ok(())
        })?;
        let end = self.expect(&Token::RBrace, "`}`")?;
        Ok(Block { stmts, tail, span: start.to(end) })
    }

    fn stmt(&mut self) -> Result<Stmt> {
        let start = self.span();
        let kind = if self.at_keyword("let") || (self.at_keyword("ideal") && self.keyword_at(1, "let")) {
            self.let_stmt()?
        } else if self.eat_keyword("fact") {
            StmtKind::Fact(self.fact_stmt()?)
        } else if self.eat_keyword("prop") {
            let name = self.ident()?;
            self.expect(&Token::Eq, "`=`")?;
            let proposition = self.expr()?;
            self.expect(&Token::Semi, "`;`")?;
            StmtKind::Prop { name, proposition }
        } else if self.at_keyword("update") {
            let expr = self.update_expr()?;
            let terminated = self.eat(&Token::Semi);
            StmtKind::Expr { expr, terminated }
        } else if self.eat_keyword("while") {
            let condition = self.with_struct_literals(false, |parser| parser.expr())?;
            let body = self.block()?;
            StmtKind::While { condition, body }
        } else if self.eat_keyword("return") {
            let value = if self.at(&Token::Semi) { None } else { Some(self.expr()?) };
            self.expect(&Token::Semi, "`;`")?;
            StmtKind::Return(value)
        } else if self.eat_keyword("break") {
            self.expect(&Token::Semi, "`;`")?;
            StmtKind::Break
        } else if self.eat_keyword("continue") {
            self.expect(&Token::Semi, "`;`")?;
            StmtKind::Continue
        } else if self.at_keyword("if") {
            let expr = self.if_expr()?;
            let terminated = self.eat(&Token::Semi);
            StmtKind::Expr { expr, terminated }
        } else {
            let expr = self.expr()?;
            if self.eat(&Token::Eq) {
                let value = self.expr()?;
                self.expect(&Token::Semi, "`;`")?;
                StmtKind::Assign { target: expr, value }
            } else {
                let terminated = self.eat(&Token::Semi);
                StmtKind::Expr { expr, terminated }
            }
        };
        Ok(Stmt { span: start.to(self.previous_span()), kind })
    }

    fn let_stmt(&mut self) -> Result<StmtKind> {
        let ideal = self.eat_keyword("ideal");
        self.expect_keyword("let")?;
        let pattern = if self.eat(&Token::LBrace) {
            Pattern::Destructure(self.comma_separated(&Token::RBrace, |parser| parser.ident())?)
        } else {
            Pattern::Binding(self.ident()?)
        };
        let ty = if self.eat(&Token::Colon) { Some(self.type_expr()?) } else { None };
        self.expect(&Token::Eq, "`=`")?;
        let init = self.expr()?;
        self.expect(&Token::Semi, "`;`")?;
        Ok(StmtKind::Let { ideal, pattern, ty, init })
    }

    fn fact_stmt(&mut self) -> Result<FactStmt> {
        let name = match (self.peek(), self.peek_at(1)) {
            (Some(Token::Ident(_)), Some(Token::Eq)) => {
                let name = self.ident()?;
                self.advance();
                Some(name)
            }
            _ => None,
        };
        let proposition = self.expr()?;
        let proposition = match proposition.kind {
            ExprKind::Call { callee, mut args } if is_named(&callee, "prove") && args.len() == 1 => args.remove(0),
            kind => Expr { span: proposition.span, kind },
        };
        let proof = if self.eat_keyword("by") { Some(self.proof()?) } else { None };
        self.expect(&Token::Semi, "`;`")?;
        Ok(FactStmt { name, proposition, proof })
    }

    pub(super) fn proof(&mut self) -> Result<Proof> {
        let start = self.expect(&Token::LBrace, "`{`")?;
        let mut steps = Vec::new();
        while !self.at(&Token::RBrace) {
            steps.push(self.expr()?);
            if !self.eat(&Token::Semi) {
                break;
            }
        }
        let end = self.expect(&Token::RBrace, "`}`")?;
        Ok(Proof { steps, span: start.to(end) })
    }

    pub(super) fn update_expr(&mut self) -> Result<Expr> {
        let start = self.expect_keyword("update")?;
        let mut facts = vec![self.with_struct_literals(false, |parser| parser.expr())?];
        while self.eat(&Token::Comma) {
            facts.push(self.with_struct_literals(false, |parser| parser.expr())?);
        }
        self.expect_keyword("with")?;
        let with = self.proposition_block()?;
        self.expect_keyword("by")?;
        let body = self.block()?;
        Ok(Expr { span: start.to(self.previous_span()), kind: ExprKind::Update { facts, with, body } })
    }

    fn proposition_block(&mut self) -> Result<Vec<Expr>> {
        self.expect(&Token::LBrace, "`{`")?;
        let mut propositions = Vec::new();
        while !self.at(&Token::RBrace) {
            propositions.push(self.expr()?);
            if !self.eat(&Token::Semi) {
                break;
            }
        }
        self.expect(&Token::RBrace, "`}`")?;
        Ok(propositions)
    }
}

fn is_block_like(expr: &Expr) -> bool {
    matches!(expr.kind, ExprKind::Block(_) | ExprKind::If { .. } | ExprKind::Update { .. })
}

fn is_named(callee: &Expr, name: &str) -> bool {
    matches!(&callee.kind, ExprKind::Path(path) if path.segments.len() == 1 && path.segments[0].name.name == name)
}
