use crate::ast::*;
use crate::lexer::{SpannedToken, Token};

pub struct Parser {
    tokens: Vec<SpannedToken>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<SpannedToken>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek_spanned(&self) -> Option<&SpannedToken> {
        self.tokens.get(self.pos)
    }

    fn peek(&self) -> Option<&Token> {
        self.peek_spanned().map(|st| &st.token)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset).map(|st| &st.token)
    }

    fn advance(&mut self) -> Option<SpannedToken> {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn skip_comments(&mut self) {
        while matches!(
            self.peek(),
            Some(Token::LineComment(_) | Token::BlockComment(_))
        ) {
            self.advance();
        }
    }

    fn take_comment(&mut self) -> Option<Comment> {
        match self.peek() {
            Some(Token::LineComment(_)) => {
                if let Some(Token::LineComment(text)) = self.advance().map(|s| s.token) {
                    Some(Comment::Line(text))
                } else {
                    None
                }
            }
            Some(Token::BlockComment(_)) => {
                if let Some(Token::BlockComment(text)) = self.advance().map(|s| s.token) {
                    Some(Comment::Block(text))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn current_location(&self) -> String {
        match self.peek_spanned() {
            Some(st) => format!("{}:{}", st.line, st.col),
            None => "end of input".to_string(),
        }
    }

    fn expect(&mut self, expected: &Token, desc: &str) -> Result<SpannedToken, String> {
        self.skip_comments();
        match self.peek_spanned() {
            Some(st) if &st.token == expected => Ok(self.advance().unwrap()),
            Some(st) => Err(format!(
                "Expected {} at {}:{}, found {:?}",
                desc, st.line, st.col, st.token
            )),
            None => Err(format!("Expected {}, found end of input", desc)),
        }
    }

    fn expect_identifier(&mut self) -> Result<String, String> {
        self.skip_comments();
        match self.peek_spanned() {
            Some(st) => match &st.token {
                Token::Identifier(_) => {
                    if let Token::Identifier(name) = self.advance().unwrap().token {
                        Ok(name)
                    } else {
                        unreachable!()
                    }
                }
                _ => Err(format!(
                    "Expected identifier at {}:{}, found {:?}",
                    st.line, st.col, st.token
                )),
            },
            None => Err("Expected identifier, found end of input".to_string()),
        }
    }

    fn peek_type(&self) -> Option<Type> {
        match self.peek()? {
            Token::IntKeyword => Some(Type::Int),
            Token::FloatKeyword => Some(Type::Float),
            Token::DoubleKeyword => Some(Type::Double),
            Token::CharKeyword => Some(Type::Char),
            Token::BoolKeyword => Some(Type::Bool),
            Token::VoidKeyword => Some(Type::Void),
            _ => None,
        }
    }

    fn parse_type(&mut self) -> Result<Type, String> {
        self.skip_comments();
        match self.peek_type() {
            Some(ty) => {
                self.advance();
                Ok(ty)
            }
            None => Err(format!(
                "Expected type at {}, found {:?}",
                self.current_location(),
                self.peek()
            )),
        }
    }

    fn parse_declarator_type(&mut self, base: Type) -> Result<Type, String> {
        self.skip_comments();
        if self.peek() != Some(&Token::Star) {
            return Ok(base);
        }
        self.advance();
        let pointer = match base {
            Type::Int => Type::IntPointer,
            Type::Float => Type::FloatPointer,
            Type::Double => Type::DoublePointer,
            Type::Char => Type::CharPointer,
            Type::Bool => Type::BoolPointer,
            _ => {
                return Err(format!(
                    "Pointers to this type are unsupported at {}",
                    self.current_location()
                ))
            }
        };
        if self.peek() == Some(&Token::Star) {
            return Err(format!(
                "Pointer-to-pointer types are not supported at {}",
                self.current_location()
            ));
        }
        Ok(pointer)
    }

    pub fn parse_program(&mut self) -> Result<Program, String> {
        let mut items = Vec::new();

        while self.pos < self.tokens.len() {
            if let Some(comment) = self.take_comment() {
                items.push(Item::Comment(comment));
                continue;
            }

            let ty = self.parse_type()?;
            let ty = self.parse_declarator_type(ty)?;
            let name = self.expect_identifier()?;

            // Peek past any comments to distinguish function definition from global variable
            let mut look = 0;
            while matches!(
                self.peek_at(look),
                Some(Token::LineComment(_) | Token::BlockComment(_))
            ) {
                look += 1;
            }

            if self.peek_at(look) == Some(&Token::OpenParenthesis) {
                items.push(Item::Function(self.parse_function(ty, name)?));
            } else {
                let decls = self.parse_var_decl_rest(ty, name)?;
                for decl in decls {
                    items.push(Item::VarDecl(decl));
                }
            }
        }

        Ok(Program { items })
    }

    fn parse_function(&mut self, return_type: Type, name: String) -> Result<Function, String> {
        self.expect(&Token::OpenParenthesis, "'('")?;
        let mut params = Vec::new();

        self.skip_comments();
        if self.peek() == Some(&Token::VoidKeyword)
            && self.peek_at(1) == Some(&Token::CloseParenthesis)
        {
            self.advance(); // consume `void` in `f(void)`
        } else if self.peek() != Some(&Token::CloseParenthesis) {
            loop {
                let param_type = self.parse_type()?;
                let param_type = self.parse_declarator_type(param_type)?;
                if param_type == Type::Void {
                    return Err(format!(
                        "Parameter cannot have type 'void' at {}",
                        self.current_location()
                    ));
                }
                let param_name = self.expect_identifier()?;
                params.push(Param {
                    param_type,
                    name: param_name,
                });

                self.skip_comments();
                if self.peek() == Some(&Token::Comma) {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        self.expect(&Token::CloseParenthesis, "')'")?;
        let body = self.parse_block()?;

        Ok(Function {
            return_type,
            name,
            params,
            body,
        })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Token::OpenBrace, "'{'")?;
        let mut stmts = Vec::new();

        loop {
            while let Some(comment) = self.take_comment() {
                stmts.push(Stmt::Comment(comment));
            }

            match self.peek() {
                Some(Token::CloseBrace) => {
                    self.advance();
                    return Ok(stmts);
                }
                None => {
                    return Err("Expected '}' before end of input".to_string());
                }
                _ => {
                    stmts.extend(self.parse_stmt()?);
                }
            }
        }
    }

    fn parse_stmt_or_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.skip_comments();
        if self.peek() == Some(&Token::OpenBrace) {
            self.parse_block()
        } else {
            self.parse_stmt()
        }
    }

    fn parse_stmt(&mut self) -> Result<Vec<Stmt>, String> {
        if let Some(comment) = self.take_comment() {
            return Ok(vec![Stmt::Comment(comment)]);
        }

        if let Some(ty) = self.peek_type() {
            if ty == Type::Void {
                return Err(format!(
                    "Variable cannot have type 'void' at {}",
                    self.current_location()
                ));
            }
            self.advance();
            let ty = self.parse_declarator_type(ty)?;
            let name = self.expect_identifier()?;
            let decls = self.parse_var_decl_rest(ty, name)?;
            return Ok(decls.into_iter().map(Stmt::VarDecl).collect());
        }

        match self.peek() {
            Some(Token::Semicolon) => {
                self.advance();
                Ok(vec![])
            }
            Some(Token::OpenBrace) => {
                let block = self.parse_block()?;
                Ok(vec![Stmt::Block(block)])
            }
            Some(Token::ReturnKeyword) => {
                self.advance();
                self.skip_comments();
                let value = if self.peek() == Some(&Token::Semicolon) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&Token::Semicolon, "';'")?;
                Ok(vec![Stmt::Return(value)])
            }
            Some(Token::IfKeyword) => {
                let if_stmt = self.parse_if()?;
                Ok(vec![Stmt::If(if_stmt)])
            }
            Some(Token::WhileKeyword) => {
                self.advance();
                self.expect(&Token::OpenParenthesis, "'('")?;
                let condition = self.parse_expr()?;
                self.expect(&Token::CloseParenthesis, "')'")?;
                let body = self.parse_stmt_or_block()?;
                Ok(vec![Stmt::While { condition, body }])
            }
            Some(Token::ForKeyword) => self.parse_for(),
            Some(Token::BreakKeyword) => {
                self.advance();
                self.expect(&Token::Semicolon, "';'")?;
                Ok(vec![Stmt::Break])
            }
            Some(Token::ContinueKeyword) => {
                self.advance();
                self.expect(&Token::Semicolon, "';'")?;
                Ok(vec![Stmt::Continue])
            }
            Some(_) => {
                let expr = self.parse_expr()?;
                self.expect(&Token::Semicolon, "';'")?;
                Ok(vec![Stmt::Expr(expr)])
            }
            None => Err("Unexpected end of input while parsing statement".to_string()),
        }
    }

    fn parse_var_decl_rest(
        &mut self,
        var_type: Type,
        first_name: String,
    ) -> Result<Vec<VarDecl>, String> {
        let mut decls = Vec::new();
        let mut current_name = first_name;
        let mut current_type = var_type;

        loop {
            self.skip_comments();
            let init = if self.peek() == Some(&Token::Equal) {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };

            decls.push(VarDecl {
                var_type: current_type,
                name: current_name,
                init,
            });

            self.skip_comments();
            if self.peek() == Some(&Token::Comma) {
                self.advance();
                current_name = self.expect_identifier()?;
                current_type = var_type;
            } else {
                break;
            }
        }

        self.expect(&Token::Semicolon, "';'")?;
        Ok(decls)
    }

    fn parse_if(&mut self) -> Result<IfStmt, String> {
        self.expect(&Token::IfKeyword, "'if'")?;
        self.expect(&Token::OpenParenthesis, "'('")?;
        let condition = self.parse_expr()?;
        self.expect(&Token::CloseParenthesis, "')'")?;
        let then_branch = self.parse_stmt_or_block()?;

        self.skip_comments();
        let else_branch = if self.peek() == Some(&Token::ElseKeyword) {
            self.advance();
            self.skip_comments();
            if self.peek() == Some(&Token::IfKeyword) {
                Some(ElseBranch::ElseIf(Box::new(self.parse_if()?)))
            } else {
                Some(ElseBranch::Block(self.parse_stmt_or_block()?))
            }
        } else {
            None
        };

        Ok(IfStmt {
            condition,
            then_branch,
            else_branch,
        })
    }

    fn parse_for(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Token::ForKeyword, "'for'")?;
        self.expect(&Token::OpenParenthesis, "'('")?;

        self.skip_comments();
        let init = if self.peek() == Some(&Token::Semicolon) {
            self.advance();
            None
        } else if let Some(var_type) = self.peek_type() {
            if var_type == Type::Void {
                return Err(format!(
                    "Variable cannot have type 'void' at {}",
                    self.current_location()
                ));
            }
            self.advance();
            let var_type = self.parse_declarator_type(var_type)?;
            let name = self.expect_identifier()?;
            self.skip_comments();
            let init_expr = if self.peek() == Some(&Token::Equal) {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };
            self.expect(&Token::Semicolon, "';'")?;
            Some(ForInit::VarDecl(VarDecl {
                var_type,
                name,
                init: init_expr,
            }))
        } else {
            let expr = self.parse_expr()?;
            self.expect(&Token::Semicolon, "';'")?;
            Some(ForInit::Expr(expr))
        };

        self.skip_comments();
        let condition = if self.peek() == Some(&Token::Semicolon) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&Token::Semicolon, "';'")?;

        self.skip_comments();
        let update = if self.peek() == Some(&Token::CloseParenthesis) {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&Token::CloseParenthesis, "')'")?;

        let body = self.parse_stmt_or_block()?;
        Ok(vec![Stmt::For {
            init,
            condition,
            update,
            body,
        }])
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_assignment()
    }

    fn parse_assignment(&mut self) -> Result<Expr, String> {
        self.skip_comments();
        let expr = self.parse_logical_or()?;

        self.skip_comments();
        let op = match self.peek() {
            Some(Token::Equal) => Some(AssignOp::Assign),
            Some(Token::PlusEqual) => Some(AssignOp::AddAssign),
            Some(Token::MinusEqual) => Some(AssignOp::SubAssign),
            Some(Token::StarEqual) => Some(AssignOp::MulAssign),
            Some(Token::SlashEqual) => Some(AssignOp::DivAssign),
            _ => None,
        };

        if let Some(op) = op {
            match expr {
                Expr::Identifier(target) => {
                    self.advance();
                    let value = self.parse_assignment()?;
                    Ok(Expr::Assign {
                        target: Box::new(Expr::Identifier(target)),
                        op,
                        value: Box::new(value),
                    })
                }
                target @ Expr::Unary {
                    op: UnaryOp::Deref, ..
                } => {
                    self.advance();
                    let value = self.parse_assignment()?;
                    Ok(Expr::Assign {
                        target: Box::new(target),
                        op,
                        value: Box::new(value),
                    })
                }
                _ => Err(format!(
                    "Invalid assignment target at {}",
                    self.current_location()
                )),
            }
        } else {
            Ok(expr)
        }
    }

    fn parse_logical_or(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_logical_and()?;
        loop {
            self.skip_comments();
            if self.peek() == Some(&Token::OrOr) {
                self.advance();
                let right = self.parse_logical_and()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op: BinaryOp::Or,
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_logical_and(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_equality()?;
        loop {
            self.skip_comments();
            if self.peek() == Some(&Token::AndAnd) {
                self.advance();
                let right = self.parse_equality()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op: BinaryOp::And,
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_comparison()?;
        loop {
            self.skip_comments();
            let op = match self.peek() {
                Some(Token::EqualEqual) => Some(BinaryOp::Eq),
                Some(Token::BangEqual) => Some(BinaryOp::Ne),
                _ => None,
            };
            if let Some(op) = op {
                self.advance();
                let right = self.parse_comparison()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_additive()?;
        loop {
            self.skip_comments();
            let op = match self.peek() {
                Some(Token::Less) => Some(BinaryOp::Lt),
                Some(Token::LessEqual) => Some(BinaryOp::Le),
                Some(Token::Greater) => Some(BinaryOp::Gt),
                Some(Token::GreaterEqual) => Some(BinaryOp::Ge),
                _ => None,
            };
            if let Some(op) = op {
                self.advance();
                let right = self.parse_additive()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_additive(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_multiplicative()?;
        loop {
            self.skip_comments();
            let op = match self.peek() {
                Some(Token::Plus) => Some(BinaryOp::Add),
                Some(Token::Minus) => Some(BinaryOp::Sub),
                _ => None,
            };
            if let Some(op) = op {
                self.advance();
                let right = self.parse_multiplicative()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_unary()?;
        loop {
            self.skip_comments();
            let op = match self.peek() {
                Some(Token::Star) => Some(BinaryOp::Mul),
                Some(Token::Slash) => Some(BinaryOp::Div),
                Some(Token::Percent) => Some(BinaryOp::Mod),
                _ => None,
            };
            if let Some(op) = op {
                self.advance();
                let right = self.parse_unary()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        self.skip_comments();
        match self.peek() {
            Some(Token::Minus) => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                })
            }
            Some(Token::Plus) => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Pos,
                    expr: Box::new(expr),
                })
            }
            Some(Token::Bang) => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(expr),
                })
            }
            Some(Token::Star) | Some(Token::Ampersand) => {
                let op = if self.peek() == Some(&Token::Star) {
                    UnaryOp::Deref
                } else {
                    UnaryOp::AddressOf
                };
                self.advance();
                let expr = self.parse_unary()?;
                Ok(Expr::Unary {
                    op,
                    expr: Box::new(expr),
                })
            }
            Some(Token::PlusPlus) => {
                self.advance();
                let target = self.expect_identifier()?;
                Ok(Expr::Update {
                    target,
                    op: UpdateOp::Inc,
                    prefix: true,
                })
            }
            Some(Token::MinusMinus) => {
                self.advance();
                let target = self.expect_identifier()?;
                Ok(Expr::Update {
                    target,
                    op: UpdateOp::Dec,
                    prefix: true,
                })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;

        loop {
            self.skip_comments();
            match self.peek() {
                Some(Token::OpenParenthesis) => {
                    if let Expr::Identifier(name) = expr {
                        self.advance();
                        let mut args = Vec::new();
                        self.skip_comments();
                        if self.peek() != Some(&Token::CloseParenthesis) {
                            loop {
                                args.push(self.parse_expr()?);
                                self.skip_comments();
                                if self.peek() == Some(&Token::Comma) {
                                    self.advance();
                                } else {
                                    break;
                                }
                            }
                        }
                        self.expect(&Token::CloseParenthesis, "')'")?;
                        expr = Expr::Call { name, args };
                    } else {
                        return Err(format!(
                            "Only named function calls are supported at {}",
                            self.current_location()
                        ));
                    }
                }
                Some(Token::PlusPlus) => {
                    if let Expr::Identifier(target) = expr {
                        self.advance();
                        expr = Expr::Update {
                            target,
                            op: UpdateOp::Inc,
                            prefix: false,
                        };
                    } else {
                        return Err(format!(
                            "Invalid target for '++' at {}",
                            self.current_location()
                        ));
                    }
                }
                Some(Token::MinusMinus) => {
                    if let Expr::Identifier(target) = expr {
                        self.advance();
                        expr = Expr::Update {
                            target,
                            op: UpdateOp::Dec,
                            prefix: false,
                        };
                    } else {
                        return Err(format!(
                            "Invalid target for '--' at {}",
                            self.current_location()
                        ));
                    }
                }
                _ => break,
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        self.skip_comments();
        let st = self
            .peek_spanned()
            .ok_or_else(|| "Expected expression, found end of input".to_string())?
            .clone();

        match st.token {
            Token::IntLiteral(n) => {
                self.advance();
                Ok(Expr::IntLiteral(n))
            }
            Token::FloatLiteral(f) => {
                self.advance();
                Ok(Expr::FloatLiteral(f))
            }
            Token::StringLiteral(s) => {
                self.advance();
                Ok(Expr::StringLiteral(s))
            }
            Token::CharLiteral(c) => {
                self.advance();
                Ok(Expr::CharLiteral(c))
            }
            Token::BoolLiteral(b) => {
                self.advance();
                Ok(Expr::BoolLiteral(b))
            }
            Token::Identifier(name) => {
                self.advance();
                Ok(Expr::Identifier(name))
            }
            Token::OpenParenthesis => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(&Token::CloseParenthesis, "')'")?;
                Ok(expr)
            }
            other => Err(format!(
                "Unexpected token {:?} at {}:{}",
                other, st.line, st.col
            )),
        }
    }
}
