use std::collections::{HashMap, HashSet};

use crate::ast::*;

pub struct Codegen {
    out: String,
    indent: usize,
    scopes: Vec<HashMap<String, Type>>,
    in_main: bool,
    pending_for_update: Option<Expr>,
}

impl Codegen {
    pub fn new() -> Self {
        Self {
            out: String::new(),
            indent: 0,
            scopes: vec![HashMap::new()],
            in_main: false,
            pending_for_update: None,
        }
    }

    pub fn generate(mut self, program: &Program) -> String {
        let mut prev_was_item = false;

        for item in &program.items {
            match item {
                Item::Function(func) => {
                    if prev_was_item {
                        self.out.push('\n');
                    }
                    self.emit_function(func);
                    prev_was_item = true;
                }
                Item::VarDecl(decl) => {
                    self.emit_global_var(decl);
                    prev_was_item = true;
                }
                Item::Comment(comment) => {
                    self.emit_comment(comment);
                    prev_was_item = false;
                }
            }
        }

        self.out
    }

    fn push_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
    }

    fn push_line(&mut self, line: &str) {
        self.push_indent();
        self.out.push_str(line);
        self.out.push('\n');
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn record_var(&mut self, name: &str, ty: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), ty);
        }
    }

    fn lookup_var(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(*ty);
            }
        }
        None
    }

    fn rust_type(ty: Type) -> &'static str {
        match ty {
            Type::Int => "i32",
            Type::Float => "f32",
            Type::Double => "f64",
            Type::Char => "char",
            Type::Bool => "bool",
            Type::Void => "()",
            Type::IntPointer => "*mut i32",
            Type::FloatPointer => "*mut f32",
            Type::DoublePointer => "*mut f64",
            // C commonly uses `char *` for strings; represent those as Rust string slices.
            Type::CharPointer => "&'static str",
            Type::BoolPointer => "*mut bool",
        }
    }

    fn emit_comment(&mut self, comment: &Comment) {
        match comment {
            Comment::Line(text) => {
                self.push_indent();
                self.out.push_str("//");
                self.out.push_str(text);
                self.out.push('\n');
            }
            Comment::Block(text) => {
                if text.contains('\n') {
                    self.push_indent();
                    self.out.push_str("/*");
                    let lines: Vec<&str> = text.split('\n').collect();
                    for (i, line) in lines.iter().enumerate() {
                        if i > 0 {
                            self.out.push('\n');
                            if !line.trim().is_empty() {
                                self.push_indent();
                            }
                            self.out.push_str(line);
                        } else {
                            self.out.push_str(line);
                        }
                    }
                    self.out.push_str("*/\n");
                } else {
                    self.push_indent();
                    self.out.push_str("/*");
                    self.out.push_str(text);
                    self.out.push_str("*/\n");
                }
            }
        }
    }

    fn emit_global_var(&mut self, decl: &VarDecl) {
        self.record_var(&decl.name, decl.var_type);
        let ty = Self::rust_type(decl.var_type);
        if let Some(init) = &decl.init {
            let val = self.format_init_expr(decl.var_type, init);
            self.push_line(&format!("const {}: {} = {};", decl.name, ty, val));
        } else {
            let default = match decl.var_type {
                Type::Int => "0",
                Type::Float | Type::Double => "0.0",
                Type::Char => "'\\0'",
                Type::Bool => "false",
                Type::Void => "()",
                Type::IntPointer | Type::FloatPointer | Type::DoublePointer | Type::BoolPointer => {
                    "std::ptr::null_mut()"
                }
                Type::CharPointer => "\"\"",
            };
            self.push_line(&format!("const {}: {} = {};", decl.name, ty, default));
        }
    }

    fn emit_function(&mut self, func: &Function) {
        self.push_scope();
        let is_main = func.name == "main";
        self.in_main = is_main;

        let mut params_str = Vec::new();
        for p in &func.params {
            self.record_var(&p.name, p.param_type);
            let is_mut = is_var_mutated_in_stmts(&p.name, &func.body);
            let mut_kw = if is_mut { "mut " } else { "" };
            params_str.push(format!(
                "{}{}: {}",
                mut_kw,
                p.name,
                Self::rust_type(p.param_type)
            ));
        }

        let ret_str = if is_main || func.return_type == Type::Void {
            String::new()
        } else {
            format!(" -> {}", Self::rust_type(func.return_type))
        };

        self.push_line(&format!(
            "fn {}({}){} {{",
            func.name,
            params_str.join(", "),
            ret_str
        ));
        self.indent += 1;
        self.emit_stmt_list(&func.body, is_main);
        self.indent -= 1;
        self.push_line("}");

        self.in_main = false;
        self.pop_scope();
    }

    fn emit_stmt_list(&mut self, stmts: &[Stmt], trim_final_main_return_zero: bool) {
        let len = stmts.len();
        for (i, stmt) in stmts.iter().enumerate() {
            let is_last = i + 1 == len;
            if trim_final_main_return_zero && is_last {
                if let Stmt::Return(None) | Stmt::Return(Some(Expr::IntLiteral(0))) = stmt {
                    continue;
                }
            }
            let remaining = &stmts[i + 1..];
            self.emit_stmt(stmt, remaining);
        }
    }

    fn emit_stmt(&mut self, stmt: &Stmt, remaining: &[Stmt]) {
        match stmt {
            Stmt::Comment(comment) => self.emit_comment(comment),
            Stmt::VarDecl(decl) => {
                let is_mut = is_var_mutated_in_stmts(&decl.name, remaining);
                self.record_var(&decl.name, decl.var_type);
                let mut_kw = if is_mut { "mut " } else { "" };
                let ty = Self::rust_type(decl.var_type);
                if let Some(init) = &decl.init {
                    let val = self.format_init_expr(decl.var_type, init);
                    self.push_line(&format!("let {}{}: {} = {};", mut_kw, decl.name, ty, val));
                } else {
                    self.push_line(&format!("let {}{}: {};", mut_kw, decl.name, ty));
                }
            }
            Stmt::Expr(expr) => self.emit_expr_stmt(expr),
            Stmt::Return(opt_expr) => {
                if self.in_main {
                    match opt_expr {
                        None | Some(Expr::IntLiteral(0)) => self.push_line("return;"),
                        Some(expr) => {
                            let val = self.format_expr(expr, 0);
                            self.push_line(&format!("std::process::exit({});", val));
                        }
                    }
                } else {
                    match opt_expr {
                        None => self.push_line("return;"),
                        Some(expr) => {
                            let val = self.format_expr(expr, 0);
                            self.push_line(&format!("return {};", val));
                        }
                    }
                }
            }
            Stmt::If(if_stmt) => self.emit_if(if_stmt, false),
            Stmt::While { condition, body } => {
                let cond = self.format_condition(condition);
                self.push_line(&format!("while {} {{", cond));
                self.indent += 1;
                self.push_scope();
                let prev_update = self.pending_for_update.take();
                self.emit_stmt_list(body, false);
                self.pending_for_update = prev_update;
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}");
            }
            Stmt::For {
                init,
                condition,
                update,
                body,
            } => self.emit_for(init.as_ref(), condition.as_ref(), update.as_ref(), body),
            Stmt::Block(stmts) => {
                self.push_line("{");
                self.indent += 1;
                self.push_scope();
                self.emit_stmt_list(stmts, false);
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}");
            }
            Stmt::Break => self.push_line("break;"),
            Stmt::Continue => {
                if let Some(update) = self.pending_for_update.clone() {
                    self.emit_expr_stmt(&update);
                }
                self.push_line("continue;");
            }
        }
    }

    fn emit_if(&mut self, if_stmt: &IfStmt, is_else_if: bool) {
        let cond = self.format_condition(&if_stmt.condition);
        if is_else_if {
            self.push_line(&format!("}} else if {} {{", cond));
        } else {
            self.push_line(&format!("if {} {{", cond));
        }

        self.indent += 1;
        self.push_scope();
        self.emit_stmt_list(&if_stmt.then_branch, false);
        self.pop_scope();
        self.indent -= 1;

        match &if_stmt.else_branch {
            Some(ElseBranch::ElseIf(next)) => {
                self.emit_if(next, true);
            }
            Some(ElseBranch::Block(else_body)) => {
                self.push_line("} else {");
                self.indent += 1;
                self.push_scope();
                self.emit_stmt_list(else_body, false);
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}");
            }
            None => {
                self.push_line("}");
            }
        }
    }

    fn try_emit_range_for(
        &mut self,
        init: Option<&ForInit>,
        condition: Option<&Expr>,
        update: Option<&Expr>,
        body: &[Stmt],
    ) -> bool {
        let Some(ForInit::VarDecl(VarDecl {
            var_type: Type::Int,
            name,
            init: Some(start),
        })) = init
        else {
            return false;
        };

        let Some(Expr::Binary {
            left,
            op: cmp_op @ (BinaryOp::Lt | BinaryOp::Le),
            right: end,
        }) = condition
        else {
            return false;
        };

        if !matches!(left.as_ref(), Expr::Identifier(id) if id == name) {
            return false;
        }

        let is_unit_increment = matches!(
            update,
            Some(Expr::Update { target, op: UpdateOp::Inc, .. }) if target == name
        ) || update.is_some_and(|expr| {
            matches!(expr,
                Expr::Assign { target, op: AssignOp::AddAssign, value }
                    if matches!(target.as_ref(), Expr::Identifier(target) if target == name)
                        && matches!(value.as_ref(), Expr::IntLiteral(1))
            )
        });

        if !is_unit_increment {
            return false;
        }

        // Only lower to Rust range when neither the loop var nor the bound is mutated in the body.
        if is_var_mutated_in_stmts(name, body) {
            return false;
        }
        let mut end_vars = HashSet::new();
        collect_identifiers(end, &mut end_vars);
        if end_vars.iter().any(|v| is_var_mutated_in_stmts(v, body)) {
            return false;
        }

        let range_op = if *cmp_op == BinaryOp::Le { "..=" } else { ".." };
        let start_str = self.format_expr(start, 0);
        let end_str = self.format_expr(end, 0);

        self.push_line(&format!(
            "for {} in {}{}{} {{",
            name, start_str, range_op, end_str
        ));
        self.indent += 1;
        self.push_scope();
        self.record_var(name, Type::Int);
        let prev_update = self.pending_for_update.take();
        self.emit_stmt_list(body, false);
        self.pending_for_update = prev_update;
        self.pop_scope();
        self.indent -= 1;
        self.push_line("}");
        true
    }

    fn emit_for(
        &mut self,
        init: Option<&ForInit>,
        condition: Option<&Expr>,
        update: Option<&Expr>,
        body: &[Stmt],
    ) {
        if self.try_emit_range_for(init, condition, update, body) {
            return;
        }

        let wrap_scope = matches!(init, Some(ForInit::VarDecl(_)));
        if wrap_scope {
            self.push_line("{");
            self.indent += 1;
            self.push_scope();
        }

        if let Some(init_clause) = init {
            match init_clause {
                ForInit::VarDecl(decl) => {
                    let mut_in_loop = is_var_mutated_in_stmts(&decl.name, body)
                        || update.is_some_and(|u| is_var_mutated_in_expr(&decl.name, u));
                    self.record_var(&decl.name, decl.var_type);
                    let mut_kw = if mut_in_loop { "mut " } else { "" };
                    let ty = Self::rust_type(decl.var_type);
                    if let Some(val_expr) = &decl.init {
                        let val = self.format_init_expr(decl.var_type, val_expr);
                        self.push_line(&format!("let {}{}: {} = {};", mut_kw, decl.name, ty, val));
                    } else {
                        self.push_line(&format!("let {}{}: {};", mut_kw, decl.name, ty));
                    }
                }
                ForInit::Expr(expr) => self.emit_expr_stmt(expr),
            }
        }

        match condition {
            Some(cond) => {
                let cond_str = self.format_condition(cond);
                self.push_line(&format!("while {} {{", cond_str));
            }
            None => {
                self.push_line("loop {");
            }
        }

        self.indent += 1;
        self.push_scope();
        let prev_update = std::mem::replace(&mut self.pending_for_update, update.cloned());
        self.emit_stmt_list(body, false);
        self.pending_for_update = prev_update;
        if let Some(update_expr) = update {
            self.emit_expr_stmt(update_expr);
        }
        self.pop_scope();
        self.indent -= 1;
        self.push_line("}");

        if wrap_scope {
            self.pop_scope();
            self.indent -= 1;
            self.push_line("}");
        }
    }

    fn emit_expr_stmt(&mut self, expr: &Expr) {
        match expr {
            Expr::Assign { target, value, .. }
                if matches!(
                    target.as_ref(),
                    Expr::Unary {
                        op: UnaryOp::Deref,
                        ..
                    }
                ) =>
            {
                let Expr::Unary { expr: pointer, .. } = target.as_ref() else {
                    unreachable!()
                };
                let rhs = self.format_expr(value, 0);
                let op = match expr {
                    Expr::Assign {
                        op: AssignOp::Assign,
                        ..
                    } => "=",
                    Expr::Assign {
                        op: AssignOp::AddAssign,
                        ..
                    } => "+=",
                    Expr::Assign {
                        op: AssignOp::SubAssign,
                        ..
                    } => "-=",
                    Expr::Assign {
                        op: AssignOp::MulAssign,
                        ..
                    } => "*=",
                    Expr::Assign {
                        op: AssignOp::DivAssign,
                        ..
                    } => "/=",
                    _ => unreachable!(),
                };
                self.push_line(&format!(
                    "unsafe {{ *{} {} {}; }}",
                    self.format_expr(pointer, 0),
                    op,
                    rhs
                ));
            }
            Expr::Update {
                target,
                op,
                prefix: _,
            } => {
                let sym = match op {
                    UpdateOp::Inc => "+=",
                    UpdateOp::Dec => "-=",
                };
                self.push_line(&format!("{} {} 1;", target, sym));
            }
            Expr::Call { name, args } if name == "printf" => {
                self.emit_printf(args);
            }
            Expr::Call { name, args } if name == "puts" && args.len() == 1 => {
                let arg = self.format_expr(&args[0], 0);
                self.push_line(&format!("println!(\"{{}}\", {});", arg));
            }
            Expr::Call { name, args } if name == "putchar" && args.len() == 1 => {
                let arg = self.format_expr(&args[0], 0);
                self.push_line(&format!("print!(\"{{}}\", {});", arg));
            }
            _ => {
                let s = self.format_expr(expr, 0);
                self.push_line(&format!("{};", s));
            }
        }
    }

    fn emit_printf(&mut self, args: &[Expr]) {
        let Some(first) = args.first() else {
            return;
        };

        if let Expr::StringLiteral(fmt) = first {
            let (rust_fmt, use_println) = convert_printf_format(fmt);
            let macro_name = if use_println { "println!" } else { "print!" };
            let escaped = escape_rust_string(&rust_fmt);
            if args.len() == 1 {
                self.push_line(&format!("{}(\"{}\");", macro_name, escaped));
            } else {
                let rest: Vec<String> = args[1..].iter().map(|a| self.format_expr(a, 0)).collect();
                self.push_line(&format!(
                    "{}(\"{}\", {});",
                    macro_name,
                    escaped,
                    rest.join(", ")
                ));
            }
        } else {
            let arg = self.format_expr(first, 0);
            self.push_line(&format!("print!(\"{{}}\", {});", arg));
        }
    }

    fn infer_expr_type(&self, expr: &Expr) -> Option<Type> {
        match expr {
            Expr::IntLiteral(_) => Some(Type::Int),
            Expr::FloatLiteral(_) => Some(Type::Double),
            Expr::CharLiteral(_) => Some(Type::Char),
            Expr::BoolLiteral(_) => Some(Type::Bool),
            Expr::Identifier(name) => self.lookup_var(name),
            Expr::Unary {
                op: UnaryOp::Not, ..
            } => Some(Type::Bool),
            Expr::Unary {
                op: UnaryOp::AddressOf,
                expr,
            } => match self.infer_expr_type(expr) {
                Some(Type::Int) => Some(Type::IntPointer),
                Some(Type::Float) => Some(Type::FloatPointer),
                Some(Type::Double) => Some(Type::DoublePointer),
                Some(Type::Char) => Some(Type::CharPointer),
                Some(Type::Bool) => Some(Type::BoolPointer),
                _ => None,
            },
            Expr::Unary {
                op: UnaryOp::Deref,
                expr,
            } => match self.infer_expr_type(expr) {
                Some(Type::IntPointer) => Some(Type::Int),
                Some(Type::FloatPointer) => Some(Type::Float),
                Some(Type::DoublePointer) => Some(Type::Double),
                Some(Type::CharPointer) => Some(Type::Char),
                Some(Type::BoolPointer) => Some(Type::Bool),
                _ => None,
            },
            Expr::Unary { expr, .. } => self.infer_expr_type(expr),
            Expr::Binary { op, left, right } => match op {
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::And
                | BinaryOp::Or => Some(Type::Bool),
                _ => {
                    let lt = self.infer_expr_type(left);
                    let rt = self.infer_expr_type(right);
                    match (lt, rt) {
                        (Some(Type::Double), _) | (_, Some(Type::Double)) => Some(Type::Double),
                        (Some(Type::Float), _) | (_, Some(Type::Float)) => Some(Type::Float),
                        (Some(t), _) => Some(t),
                        _ => rt,
                    }
                }
            },
            _ => None,
        }
    }

    fn format_condition(&self, expr: &Expr) -> String {
        if self.infer_expr_type(expr) == Some(Type::Int) {
            format!("{} != 0", self.format_expr(expr, 6))
        } else {
            self.format_expr(expr, 0)
        }
    }

    fn format_init_expr(&self, target_type: Type, expr: &Expr) -> String {
        if matches!(target_type, Type::Float | Type::Double) {
            if let Expr::IntLiteral(n) = expr {
                return format!("{}.0", n);
            }
        }
        self.format_expr(expr, 0)
    }

    fn format_expr(&self, expr: &Expr, parent_prec: u8) -> String {
        match expr {
            Expr::IntLiteral(n) => n.to_string(),
            Expr::FloatLiteral(f) => format_float(*f),
            Expr::StringLiteral(s) => format!("\"{}\"", escape_rust_string(s)),
            Expr::CharLiteral(c) => format!("'{}'", escape_rust_char(*c)),
            Expr::BoolLiteral(b) => b.to_string(),
            Expr::Identifier(name) => name.clone(),
            Expr::Unary { op, expr: inner } => {
                if matches!(op, UnaryOp::AddressOf) {
                    let inner = self.format_expr(inner, 0);
                    return format!("&mut {} as *mut _", inner);
                }
                if matches!(op, UnaryOp::Deref) {
                    let inner = self.format_expr(inner, 0);
                    return format!("unsafe {{ *{} }}", inner);
                }
                let sym = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Pos => "",
                    UnaryOp::Not => "!",
                    UnaryOp::AddressOf | UnaryOp::Deref => unreachable!(),
                };
                if matches!(op, UnaryOp::Not) && self.infer_expr_type(inner) == Some(Type::Int) {
                    let s = format!("{} == 0", self.format_expr(inner, 6));
                    if parent_prec > 6 {
                        format!("({})", s)
                    } else {
                        s
                    }
                } else {
                    format!("{}{}", sym, self.format_expr(inner, 10))
                }
            }
            Expr::Binary { left, op, right } => {
                let prec = binary_precedence(*op);
                let sym = binary_symbol(*op);
                let l = self.format_expr(left, prec);
                let right_prec = match op {
                    BinaryOp::Sub
                    | BinaryOp::Div
                    | BinaryOp::Mod
                    | BinaryOp::Lt
                    | BinaryOp::Le
                    | BinaryOp::Gt
                    | BinaryOp::Ge
                    | BinaryOp::Eq
                    | BinaryOp::Ne => prec + 1,
                    _ => prec,
                };
                let r = self.format_expr(right, right_prec);
                let combined = format!("{} {} {}", l, sym, r);
                if prec < parent_prec {
                    format!("({})", combined)
                } else {
                    combined
                }
            }
            Expr::Assign { target, op, value } => {
                let sym = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                };
                if matches!(
                    target.as_ref(),
                    Expr::Unary {
                        op: UnaryOp::Deref,
                        ..
                    }
                ) {
                    let target = self.format_expr(target, 0);
                    let rhs = self.format_expr(value, 0);
                    if *op == AssignOp::Assign {
                        format!("{} = {}", target, rhs)
                    } else {
                        format!("{} {} {}", target, sym, rhs)
                    }
                } else {
                    format!(
                        "{} {} {}",
                        self.format_expr(target, 0),
                        sym,
                        self.format_expr(value, 0)
                    )
                }
            }
            Expr::Update { target, op, prefix } => {
                let sym = match op {
                    UpdateOp::Inc => "+=",
                    UpdateOp::Dec => "-=",
                };
                if *prefix {
                    format!("{{ {} {} 1; {} }}", target, sym, target)
                } else {
                    format!("{{ let _tmp = {}; {} {} 1; _tmp }}", target, target, sym)
                }
            }
            Expr::Call { name, args } => {
                if name == "printf" {
                    if let Some(Expr::StringLiteral(fmt)) = args.first() {
                        let (rust_fmt, use_println) = convert_printf_format(fmt);
                        let macro_name = if use_println { "println!" } else { "print!" };
                        let escaped = escape_rust_string(&rust_fmt);
                        if args.len() == 1 {
                            return format!("{}(\"{}\")", macro_name, escaped);
                        }
                        let rest: Vec<String> =
                            args[1..].iter().map(|a| self.format_expr(a, 0)).collect();
                        return format!("{}(\"{}\", {})", macro_name, escaped, rest.join(", "));
                    }
                }
                let args_str: Vec<String> = args.iter().map(|a| self.format_expr(a, 0)).collect();
                format!("{}({})", name, args_str.join(", "))
            }
        }
    }
}

fn binary_precedence(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Or => 1,
        BinaryOp::And => 2,
        BinaryOp::Eq | BinaryOp::Ne => 3,
        BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => 4,
        BinaryOp::Add | BinaryOp::Sub => 5,
        BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => 6,
    }
}

fn binary_symbol(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::Ne => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Le => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Ge => ">=",
        BinaryOp::And => "&&",
        BinaryOp::Or => "||",
    }
}

fn format_float(f: f64) -> String {
    let s = f.to_string();
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{}.0", s)
    }
}

fn escape_rust_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out
}

fn escape_rust_char(c: char) -> String {
    match c {
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        '\\' => "\\\\".to_string(),
        '\'' => "\\'".to_string(),
        '\0' => "\\0".to_string(),
        other => other.to_string(),
    }
}

fn convert_printf_format(fmt: &str) -> (String, bool) {
    let (body, ends_with_newline) = match fmt.strip_suffix('\n') {
        Some(stripped) => (stripped, true),
        None => (fmt, false),
    };

    let chars: Vec<char> = body.chars().collect();
    let mut out = String::new();
    let mut i = 0;

    while i < chars.len() {
        match chars[i] {
            '{' => {
                out.push_str("{{");
                i += 1;
            }
            '}' => {
                out.push_str("}}");
                i += 1;
            }
            '%' => {
                if i + 1 < chars.len() && chars[i + 1] == '%' {
                    out.push('%');
                    i += 2;
                    continue;
                }

                let start = i;
                i += 1;

                // Optional flags
                let mut left_align = false;
                let mut zero_pad = false;
                while i < chars.len() {
                    match chars[i] {
                        '-' => left_align = true,
                        '0' => zero_pad = true,
                        '+' | ' ' | '#' => {}
                        _ => break,
                    }
                    i += 1;
                }

                // Optional width
                let mut width = String::new();
                while i < chars.len() && chars[i].is_ascii_digit() {
                    width.push(chars[i]);
                    i += 1;
                }

                // Optional precision
                let mut precision = None;
                if i < chars.len() && chars[i] == '.' {
                    i += 1;
                    let mut p = String::new();
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        p.push(chars[i]);
                        i += 1;
                    }
                    precision = Some(p);
                }

                // Optional length modifier
                while i < chars.len() && matches!(chars[i], 'h' | 'l' | 'z' | 't') {
                    i += 1;
                }

                if i < chars.len() {
                    let spec = chars[i];
                    let type_fmt = match spec {
                        'x' => Some("x"),
                        'X' => Some("X"),
                        'o' => Some("o"),
                        'p' => Some("p"),
                        'd' | 'i' | 'u' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G' | 'c' | 's' => Some(""),
                        _ => None,
                    };

                    if let Some(tf) = type_fmt {
                        i += 1;
                        let mut spec_str = String::new();
                        if left_align {
                            spec_str.push('<');
                        }
                        if zero_pad && !left_align && !width.is_empty() {
                            spec_str.push('0');
                        }
                        spec_str.push_str(&width);
                        if let Some(p) = precision {
                            spec_str.push('.');
                            spec_str.push_str(&p);
                        }
                        spec_str.push_str(tf);

                        if spec_str.is_empty() {
                            out.push_str("{}");
                        } else {
                            out.push_str("{:");
                            out.push_str(&spec_str);
                            out.push('}');
                        }
                    } else {
                        for ch in &chars[start..=i] {
                            out.push(*ch);
                        }
                        i += 1;
                    }
                } else {
                    for ch in &chars[start..] {
                        out.push(*ch);
                    }
                }
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }

    (out, ends_with_newline)
}

fn is_var_mutated_in_stmts(name: &str, stmts: &[Stmt]) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::VarDecl(decl) => {
                if decl
                    .init
                    .as_ref()
                    .is_some_and(|e| is_var_mutated_in_expr(name, e))
                {
                    return true;
                }
                if decl.name == name {
                    // Shadowed in the remainder of this block.
                    return false;
                }
            }
            Stmt::Expr(expr) => {
                if is_var_mutated_in_expr(name, expr) {
                    return true;
                }
            }
            Stmt::Return(Some(expr)) => {
                if is_var_mutated_in_expr(name, expr) {
                    return true;
                }
            }
            Stmt::If(if_stmt) => {
                if is_var_mutated_in_if(name, if_stmt) {
                    return true;
                }
            }
            Stmt::While { condition, body } => {
                if is_var_mutated_in_expr(name, condition) || is_var_mutated_in_stmts(name, body) {
                    return true;
                }
            }
            Stmt::For {
                init,
                condition,
                update,
                body,
            } => {
                let shadowed = matches!(init, Some(ForInit::VarDecl(d)) if d.name == name);
                if let Some(ForInit::VarDecl(d)) = init {
                    if d.init
                        .as_ref()
                        .is_some_and(|e| is_var_mutated_in_expr(name, e))
                    {
                        return true;
                    }
                } else if let Some(ForInit::Expr(e)) = init {
                    if is_var_mutated_in_expr(name, e) {
                        return true;
                    }
                }
                if !shadowed {
                    if condition
                        .as_ref()
                        .is_some_and(|e| is_var_mutated_in_expr(name, e))
                        || update
                            .as_ref()
                            .is_some_and(|e| is_var_mutated_in_expr(name, e))
                        || is_var_mutated_in_stmts(name, body)
                    {
                        return true;
                    }
                }
            }
            Stmt::Block(inner) => {
                if is_var_mutated_in_stmts(name, inner) {
                    return true;
                }
            }
            Stmt::Return(None) | Stmt::Break | Stmt::Continue | Stmt::Comment(_) => {}
        }
    }
    false
}

fn is_var_mutated_in_if(name: &str, if_stmt: &IfStmt) -> bool {
    if is_var_mutated_in_expr(name, &if_stmt.condition)
        || is_var_mutated_in_stmts(name, &if_stmt.then_branch)
    {
        return true;
    }
    match &if_stmt.else_branch {
        Some(ElseBranch::ElseIf(next)) => is_var_mutated_in_if(name, next),
        Some(ElseBranch::Block(block)) => is_var_mutated_in_stmts(name, block),
        None => false,
    }
}

fn is_var_mutated_in_expr(name: &str, expr: &Expr) -> bool {
    match expr {
        Expr::Assign { target, value, .. } => {
            matches!(target.as_ref(), Expr::Identifier(target) if target == name)
                || is_var_mutated_in_expr(name, target)
                || is_var_mutated_in_expr(name, value)
        }
        Expr::Update { target, .. } => target == name,
        Expr::Unary {
            op: UnaryOp::AddressOf,
            expr,
        } => {
            matches!(expr.as_ref(), Expr::Identifier(id) if id == name)
                || is_var_mutated_in_expr(name, expr)
        }
        Expr::Unary { expr, .. } => is_var_mutated_in_expr(name, expr),
        Expr::Binary { left, right, .. } => {
            is_var_mutated_in_expr(name, left) || is_var_mutated_in_expr(name, right)
        }
        Expr::Call { args, .. } => args.iter().any(|a| is_var_mutated_in_expr(name, a)),
        _ => false,
    }
}

fn collect_identifiers(expr: &Expr, out: &mut HashSet<String>) {
    match expr {
        Expr::Identifier(name) => {
            out.insert(name.clone());
        }
        Expr::Unary { expr, .. } => collect_identifiers(expr, out),
        Expr::Binary { left, right, .. } => {
            collect_identifiers(left, out);
            collect_identifiers(right, out);
        }
        Expr::Assign { target, value, .. } => {
            collect_identifiers(target, out);
            collect_identifiers(value, out);
        }
        Expr::Update { target, .. } => {
            out.insert(target.clone());
        }
        Expr::Call { args, .. } => {
            for a in args {
                collect_identifiers(a, out);
            }
        }
        _ => {}
    }
}
