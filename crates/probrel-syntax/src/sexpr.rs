//! Compact S-expression rendering of the AST, used by `probrel dump --stage ast`
//! and by the parser snapshot tests. Spans are omitted.

use crate::ast::*;

pub fn program_to_sexpr(program: &Program) -> String {
    crate::with_big_stack(|| program_to_sexpr_inner(program))
}

fn program_to_sexpr_inner(program: &Program) -> String {
    program
        .items
        .iter()
        .map(top_level)
        .collect::<Vec<_>>()
        .join("\n")
}

fn top_level(item: &TopLevel) -> String {
    match item {
        TopLevel::Enum(e) => enum_decl(e),
        TopLevel::Record(r) => record_decl(r),
        TopLevel::Fn(f) => fn_decl(f),
        TopLevel::Stmt(s) => stmt(s),
    }
}

fn record_decl(r: &RecordDecl) -> String {
    let fields = r
        .fields
        .iter()
        .map(|f| format!("({} {})", f.name.name, ty(&f.ty)))
        .collect::<Vec<_>>();
    paren(
        "record",
        &std::iter::once(r.name.name.clone())
            .chain(fields)
            .collect::<Vec<_>>(),
    )
}

fn enum_decl(e: &EnumDecl) -> String {
    let variants = e.variants.iter().map(|v| {
        let fields: Vec<String> = v.fields.iter().map(ty).collect();
        paren(&v.name.name, &fields)
    });
    let parts: Vec<String> = std::iter::once(e.name.name.clone())
        .chain(variants)
        .collect();
    paren("enum", &parts)
}

fn fn_decl(f: &FnDecl) -> String {
    let head = match f.kind {
        FnKind::Fn => "fn",
        FnKind::Model => "model",
    };
    let mut parts = vec![f.name.name.clone()];
    if !f.generics.is_empty() {
        let g: Vec<&str> = f.generics.iter().map(|g| g.name.as_str()).collect();
        parts.push(format!("<{}>", g.join(" ")));
    }
    let params: Vec<String> = f
        .params
        .iter()
        .map(|p| format!("({} {})", p.name.name, ty(&p.ty)))
        .collect();
    parts.push(format!("({})", params.join(" ")));
    parts.push("->".into());
    parts.push(ty(&f.ret));
    parts.push(block(&f.body));
    paren(head, &parts)
}

fn ty(t: &TypeExpr) -> String {
    match &t.kind {
        TypeKind::Named { name, args } if args.is_empty() => name.name.clone(),
        TypeKind::Named { name, args } => {
            paren(&name.name, &args.iter().map(ty).collect::<Vec<_>>())
        }
        TypeKind::Unit => "()".into(),
        TypeKind::Tuple(ts) => paren("tuple", &ts.iter().map(ty).collect::<Vec<_>>()),
        TypeKind::Fn { params, ret } => {
            let ps: Vec<String> = params.iter().map(ty).collect();
            format!("(-> ({}) {})", ps.join(" "), ty(ret))
        }
    }
}

fn block(b: &Block) -> String {
    paren("block", &b.stmts.iter().map(stmt).collect::<Vec<_>>())
}

fn stmt(s: &Stmt) -> String {
    match &s.kind {
        StmtKind::Let {
            pat,
            ty: None,
            value,
        } => paren("let", &[pattern(pat), expr(value)]),
        StmtKind::Let {
            pat,
            ty: Some(t),
            value,
        } => paren("let", &[pattern(pat), ":".into(), ty(t), expr(value)]),
        StmtKind::For { pat, iter, body } => paren("for", &[pattern(pat), expr(iter), block(body)]),
        StmtKind::Expr(e) => expr(e),
    }
}

pub fn expr(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Lit(l) => lit(l),
        ExprKind::Var(n) | ExprKind::UName(n) => n.clone(),
        ExprKind::Tuple(es) => paren("tuple", &exprs(es)),
        ExprKind::List(es) => paren("list", &exprs(es)),
        ExprKind::RecordLit { name, fields, base } => {
            let mut parts = vec![name.name.clone()];
            parts.extend(
                fields
                    .iter()
                    .map(|f| format!("({} {})", f.name.name, expr(&f.value))),
            );
            if let Some(base) = base {
                parts.push(format!("(.. {})", expr(base)));
            }
            paren("record", &parts)
        }
        ExprKind::Block(b) => block(b),
        ExprKind::Call { callee, args } => {
            let parts: Vec<String> = std::iter::once(expr(callee))
                .chain(args.iter().map(arg))
                .collect();
            paren("call", &parts)
        }
        ExprKind::Method {
            receiver,
            name,
            args: None,
        } => paren("get", &[expr(receiver), name.name.clone()]),
        ExprKind::Method {
            receiver,
            name,
            args: Some(args),
        } => {
            let parts: Vec<String> = [expr(receiver), name.name.clone()]
                .into_iter()
                .chain(args.iter().map(arg))
                .collect();
            paren("mcall", &parts)
        }
        ExprKind::Unary { op, expr: inner } => {
            let sym = match op {
                UnOp::Neg => "-",
                UnOp::Not => "!",
            };
            paren(sym, &[expr(inner)])
        }
        ExprKind::Binary { op, lhs, rhs } => paren(op.symbol(), &[expr(lhs), expr(rhs)]),
        ExprKind::Lambda { params, body } => {
            let ps: Vec<String> = params
                .iter()
                .map(|p| match &p.ty {
                    None => p.name.name.clone(),
                    Some(t) => format!("({} {})", p.name.name, ty(t)),
                })
                .collect();
            paren("lambda", &[format!("({})", ps.join(" ")), expr(body)])
        }
        ExprKind::If { cond, then, else_ } => {
            let mut parts = vec![expr(cond), block(then)];
            if let Some(e) = else_ {
                parts.push(expr(e));
            }
            paren("if", &parts)
        }
        ExprKind::Match { scrutinee, arms } => {
            let parts: Vec<String> = std::iter::once(expr(scrutinee))
                .chain(
                    arms.iter()
                        .map(|a| format!("({} => {})", pattern(&a.pat), expr(&a.body))),
                )
                .collect();
            paren("match", &parts)
        }
    }
}

fn exprs(es: &[Expr]) -> Vec<String> {
    es.iter().map(expr).collect()
}

fn arg(a: &Arg) -> String {
    match &a.name {
        Some(name) => format!("({} {})", name.name, expr(&a.value)),
        None => expr(&a.value),
    }
}

fn lit(l: &Lit) -> String {
    match l {
        Lit::Int(n) => n.to_string(),
        Lit::Float(x) => format!("{x:?}"),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => format!("{s:?}"),
        Lit::Unit => "()".into(),
    }
}

fn pattern(p: &Pattern) -> String {
    match &p.kind {
        PatternKind::Wildcard => "_".into(),
        PatternKind::Var(n) => n.clone(),
        PatternKind::Lit(l) => lit(l),
        PatternKind::Ctor { name, args } if args.is_empty() => name.name.clone(),
        PatternKind::Ctor { name, args } => {
            paren(&name.name, &args.iter().map(pattern).collect::<Vec<_>>())
        }
        PatternKind::Tuple(ps) => paren("tuple", &ps.iter().map(pattern).collect::<Vec<_>>()),
    }
}

fn paren(head: &str, parts: &[String]) -> String {
    if parts.is_empty() {
        format!("({head})")
    } else {
        format!("({head} {})", parts.join(" "))
    }
}
