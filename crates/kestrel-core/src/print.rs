//! Readable Core IR for `dump --stage core` and for snapshot tests.
//!
//! Locals print by their debug name (`%n`), globals as `@name`, built-ins as
//! `#int_add`, constructors as `Name/arity`, sites as `@site3`. Closing
//! parentheses end the last line, as in Lisp.

use kestrel_syntax::ast::{FnKind, Lit};
use kestrel_syntax::with_big_stack;

use crate::ir::*;

/// Runs on a big stack: printing recurses once per Core level, over a tree
/// that may be as deep as the AST the parser accepts.
pub fn program_to_text(p: &Program) -> String {
    with_big_stack(|| text(p))
}

fn text(p: &Program) -> String {
    let mut out = String::new();
    for f in &p.globals {
        let head = match f.kind {
            FnKind::Fn => "fn",
            FnKind::Model => "model",
        };
        out.push_str(&format!(
            "({head} {}/{} ({})\n",
            f.name,
            f.lam.arity,
            f.lam.params.join(" ")
        ));
        // A body starts from the closure's environment with the arguments
        // pushed in reverse, so `Local(0)` is the first parameter.
        let mut names: Vec<String> = f.lam.params.iter().rev().cloned().collect();
        expr(&f.lam.body, p, &mut names, 2, &mut out);
        close(&mut out);
    }
    out.push_str("(main\n");
    expr(&p.main, p, &mut Vec::new(), 2, &mut out);
    close(&mut out);
    out
}

fn pad(n: usize, out: &mut String) {
    out.push_str(&" ".repeat(n));
}

/// Closes the form opened at the start of the text just printed: the
/// parenthesis ends the last line instead of standing on its own.
fn close(out: &mut String) {
    while out.ends_with('\n') {
        out.pop();
    }
    out.push_str(")\n");
}

/// Prints `e` at `indent`, ending with a newline.
fn expr(e: &Expr, p: &Program, names: &mut Vec<String>, indent: usize, out: &mut String) {
    pad(indent, out);
    match e {
        Expr::Ret(a) => out.push_str(&format!("(ret {})\n", atom(a, p, names))),
        Expr::Tail(c) => {
            let text = comp(c, p, names, indent + 2);
            out.push_str(&format!("(tail {text})\n"));
        }
        Expr::Let {
            name,
            comp: c,
            body,
        } => {
            let text = comp(c, p, names, indent + 2);
            out.push_str(&format!("(let {name} {text}\n"));
            names.push(name.clone());
            expr(body, p, names, indent + 2, out);
            names.pop();
            close(out);
        }
        Expr::If(a, t, f) => {
            out.push_str(&format!("(if {}\n", atom(a, p, names)));
            expr(t, p, names, indent + 2, out);
            expr(f, p, names, indent + 2, out);
            close(out);
        }
        Expr::Match(a, arms) => {
            out.push_str(&format!("(match {}\n", atom(a, p, names)));
            for arm in arms {
                let mut bound = Vec::new();
                let head = pat(&arm.pat, p, &mut bound);
                pad(indent + 2, out);
                out.push_str(&format!("({head} =>\n"));
                // The pattern's bindings enter the environment in reverse, so
                // the first one is `Local(0)`.
                for b in bound.iter().rev() {
                    names.push(b.clone());
                }
                expr(&arm.body, p, names, indent + 4, out);
                for _ in 0..arm.binds {
                    names.pop();
                }
                close(out);
            }
            close(out);
        }
        Expr::For {
            list,
            name,
            body,
            rest,
        } => {
            out.push_str(&format!("(for {name} {}\n", atom(list, p, names)));
            names.push(name.clone());
            expr(body, p, names, indent + 2, out);
            names.pop();
            expr(rest, p, names, indent + 2, out);
            close(out);
        }
    }
}

/// Prints a computation on one line; a computation holding an expression
/// (`Lam`, `Nested`) continues on the following lines, indented from `indent`.
fn comp(c: &Comp, p: &Program, names: &mut Vec<String>, indent: usize) -> String {
    let all = |atoms: &[Atom], names: &mut Vec<String>| {
        atoms
            .iter()
            .map(|a| atom(a, p, names))
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Prints the head and the atoms, omitting the space when there are none.
    let form = |head: String, atoms: &[Atom], names: &mut Vec<String>| {
        let atoms = all(atoms, names);
        if atoms.is_empty() {
            format!("({head})")
        } else {
            format!("({head} {atoms})")
        }
    };
    match &c.kind {
        CompKind::Atom(a) => atom(a, p, names),
        CompKind::App(f, args) => {
            let f = atom(f, p, names);
            form(format!("call {f}"), args, names)
        }
        CompKind::Prim(op, args) => form(format!("prim {}", op.name()), args, names),
        CompKind::RunModel(g, args, site) => {
            let head = format!("run-model @{} @site{site}", p.globals[*g as usize].name);
            form(head, args, names)
        }
        CompKind::MkModel(g, args) => form(
            format!("make-model @{}", p.globals[*g as usize].name),
            args,
            names,
        ),
        CompKind::Lam(lam) => {
            let mut inner = String::new();
            for param in lam.params.iter().rev() {
                names.push(param.clone());
            }
            expr(&lam.body, p, names, indent + 2, &mut inner);
            for _ in 0..lam.arity {
                names.pop();
            }
            let mut text = format!("(lam ({})\n{inner}", lam.params.join(" "));
            close(&mut text);
            text.trim_end().to_string()
        }
        CompKind::CtorApp(tag, args) => {
            form(format!("ctor {}", variant_name(p, *tag)), args, names)
        }
        CompKind::Tuple(items) => form("tuple".to_string(), items, names),
        CompKind::List(items) => form("list".to_string(), items, names),
        CompKind::Sample(d, site) => format!("(sample {} @site{site})", atom(d, p, names)),
        CompKind::Observe(d, v, site) => {
            let d = atom(d, p, names);
            format!("(observe {d} {} @site{site})", atom(v, p, names))
        }
        CompKind::Factor(w) => format!("(factor {})", atom(w, p, names)),
        CompKind::Infer(s, m, site) => {
            let s = atom(s, p, names);
            format!("(infer {s} {} @site{site})", atom(m, p, names))
        }
        CompKind::Nested(e) => {
            let mut inner = String::new();
            expr(e, p, names, indent + 2, &mut inner);
            let mut text = format!("(nested\n{inner}");
            close(&mut text);
            text.trim_end().to_string()
        }
    }
}

fn atom(a: &Atom, p: &Program, names: &[String]) -> String {
    match a {
        Atom::Local(k) => match names.len().checked_sub(*k as usize + 1) {
            Some(i) => format!("%{}", names[i]),
            None => format!("%?{k}"),
        },
        Atom::Global(g) => format!("@{}", p.globals[*g as usize].name),
        Atom::Lit(l) => lit(l),
        Atom::Builtin(op) => format!("#{}", op.name()),
        Atom::Ctor(tag, arity) => format!("{}/{arity}", variant_name(p, *tag)),
    }
}

/// Prints the pattern and collects the names of its bindings, in order of
/// appearance: the pattern itself carries no names, so they are numbered.
fn pat(pt: &Pat, p: &Program, bound: &mut Vec<String>) -> String {
    match pt {
        Pat::Wildcard => "_".to_string(),
        Pat::Bind => {
            bound.push(format!("b{}", bound.len()));
            bound.last().expect("just pushed").clone()
        }
        Pat::Lit(l) => lit(l),
        Pat::Ctor(tag, args) => {
            let name = variant_name(p, *tag);
            if args.is_empty() {
                name
            } else {
                let args: Vec<String> = args.iter().map(|a| pat(a, p, bound)).collect();
                format!("({name} {})", args.join(" "))
            }
        }
        Pat::Tuple(items) => {
            let items: Vec<String> = items.iter().map(|a| pat(a, p, bound)).collect();
            format!("(tuple {})", items.join(" "))
        }
    }
}

fn variant_name(p: &Program, tag: Tag) -> String {
    p.enums[tag.enum_id as usize].variants[tag.variant as usize]
        .name
        .clone()
}

fn lit(l: &Lit) -> String {
    match l {
        Lit::Int(n) => n.to_string(),
        Lit::Float(x) => format!("{x:?}"),
        Lit::Bool(b) => b.to_string(),
        Lit::Str(s) => format!("{s:?}"),
        Lit::Unit => "()".to_string(),
    }
}
