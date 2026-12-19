//! Readable Core IR for `dump --stage core` and for snapshot tests.
//!
//! Locals print by their debug name (`%n`), globals as `@name`, built-ins as
//! `#int_add`, constructors as `Name/arity`, sites as `@site3`. Closing
//! parentheses end the last line, as in Lisp.

use probrel_syntax::ast::{FnKind, Lit};
use probrel_syntax::with_big_stack;

use crate::ir::*;

/// Runs on a big stack: an expression inside a computation is printed by a
/// nested call, and those nest as deep as the AST the parser accepts.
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

/// A step of printing an expression that waits for the steps before it.
enum Step<'a> {
    Expr(&'a Expr, usize),
    Arm(&'a Arm, usize),
    /// The bindings of a finished form leave the environment.
    Forget(usize),
    Close,
}

/// Prints `e` at `indent`, ending with a newline.
///
/// Works through a list of pending steps instead of calling itself: a block of
/// N statements is a chain N levels deep, and N has no bound. Only an
/// expression inside a computation (`Lam`, `Nested`) is printed by a nested
/// call, through `comp`; those are as deep as the source nests.
fn expr(e: &Expr, p: &Program, names: &mut Vec<String>, indent: usize, out: &mut String) {
    // The steps run from the end of the list, so a form pushes its parts in
    // reverse order.
    let mut steps = vec![Step::Expr(e, indent)];
    while let Some(step) = steps.pop() {
        match step {
            Step::Close => close(out),
            Step::Forget(n) => names.truncate(names.len().saturating_sub(n)),
            Step::Arm(arm, indent) => {
                let mut bound = Vec::new();
                let head = pat(&arm.pat, p, &mut bound);
                pad(indent, out);
                out.push_str(&format!("({head} =>\n"));
                // The pattern's bindings enter the environment in reverse, so
                // the first one is `Local(0)`.
                names.extend(bound.into_iter().rev());
                steps.push(Step::Close);
                steps.push(Step::Forget(arm.binds as usize));
                steps.push(Step::Expr(&arm.body, indent + 2));
            }
            Step::Expr(e, indent) => {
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
                        steps.push(Step::Close);
                        steps.push(Step::Forget(1));
                        steps.push(Step::Expr(body, indent + 2));
                    }
                    Expr::If(a, t, f) => {
                        out.push_str(&format!("(if {}\n", atom(a, p, names)));
                        steps.push(Step::Close);
                        steps.push(Step::Expr(f, indent + 2));
                        steps.push(Step::Expr(t, indent + 2));
                    }
                    Expr::Match(a, arms) => {
                        out.push_str(&format!("(match {}\n", atom(a, p, names)));
                        steps.push(Step::Close);
                        for arm in arms.iter().rev() {
                            steps.push(Step::Arm(arm, indent + 2));
                        }
                    }
                    Expr::For {
                        list,
                        name,
                        body,
                        rest,
                    } => {
                        out.push_str(&format!("(for {name} {}\n", atom(list, p, names)));
                        names.push(name.clone());
                        steps.push(Step::Close);
                        steps.push(Step::Expr(rest, indent + 2));
                        steps.push(Step::Forget(1));
                        steps.push(Step::Expr(body, indent + 2));
                    }
                }
            }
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

#[cfg(test)]
mod tests {
    use probrel_syntax::Span;

    use super::*;

    /// Levels of every chain below. A printer that used a stack frame per level
    /// would need several megabytes for them.
    const LEVELS: usize = 2_000;

    /// Prints on a thread whose stack holds a fixed number of frames only.
    fn text_on_a_small_stack(main: Expr) -> String {
        let program = Program {
            enums: Vec::new(),
            globals: Vec::new(),
            main,
        };
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(128 * 1024)
                .spawn_scoped(scope, || text(&program))
                .expect("spawn")
                .join()
                .expect("the printer does not panic")
        })
    }

    fn int(n: usize) -> Comp {
        Comp {
            kind: CompKind::Atom(Atom::Lit(Lit::Int(n as i64))),
            span: Span::default(),
        }
    }

    /// The text ends with the leaf and one parenthesis per open form.
    fn assert_closes(text: &str, leaf: &str, forms: usize) {
        let end = format!("{leaf}{}\n", ")".repeat(forms));
        assert!(
            text.ends_with(&end),
            "{:?}",
            &text[text.len().saturating_sub(60)..]
        );
    }

    /// Prints on the calling thread.
    fn main_text(main: Expr) -> String {
        text(&Program {
            enums: Vec::new(),
            globals: Vec::new(),
            main,
        })
    }

    fn let_(name: &str, body: Expr) -> Expr {
        Expr::Let {
            name: name.to_owned(),
            comp: int(1),
            body: Box::new(body),
        }
    }

    fn arm(pat: Pat, binds: u32, body: Expr) -> Arm {
        Arm { pat, binds, body }
    }

    #[test]
    fn the_bindings_of_an_arm_are_gone_after_it() {
        // In the second arm `Local(0)` is `a` again, not a binding of the first.
        let both = Pat::Tuple(vec![Pat::Bind, Pat::Bind]);
        let e = let_(
            "a",
            Expr::Match(
                Atom::Lit(Lit::Unit),
                vec![
                    arm(both, 2, Expr::Ret(Atom::Local(0))),
                    arm(Pat::Wildcard, 0, Expr::Ret(Atom::Local(0))),
                ],
            ),
        );
        assert_eq!(
            main_text(e),
            "(main
  (let a 1
    (match ()
      ((tuple b0 b1) =>
        (ret %b0))
      (_ =>
        (ret %a)))))
"
        );
    }

    #[test]
    fn an_arm_that_counts_more_bindings_than_its_pattern_has_still_prints() {
        // Not what the lowering builds; the printer must not fall over a
        // hand-built tree, whatever it holds.
        let e = let_(
            "a",
            Expr::Match(
                Atom::Lit(Lit::Unit),
                vec![
                    arm(Pat::Wildcard, 5, Expr::Ret(Atom::Lit(Lit::Unit))),
                    arm(Pat::Wildcard, 0, Expr::Ret(Atom::Local(0))),
                ],
            ),
        );
        assert_eq!(
            main_text(e),
            "(main
  (let a 1
    (match ()
      (_ =>
        (ret ()))
      (_ =>
        (ret %?0)))))
"
        );
    }

    #[test]
    fn a_long_let_chain_prints_without_a_frame_per_level() {
        let mut e = Expr::Ret(Atom::Local(0));
        for i in (0..LEVELS).rev() {
            e = Expr::Let {
                name: format!("x{i}"),
                comp: int(i),
                body: Box::new(e),
            };
        }
        let text = text_on_a_small_stack(e);
        assert!(text.starts_with("(main\n  (let x0 0\n    (let x1 1\n"));
        assert_eq!(text.lines().count(), LEVELS + 2);
        assert_closes(&text, &format!("(ret %x{})", LEVELS - 1), LEVELS + 1);
    }

    #[test]
    fn a_long_chain_of_loops_prints_without_a_frame_per_level() {
        let mut e = Expr::Ret(Atom::Lit(Lit::Unit));
        for i in (0..LEVELS).rev() {
            e = Expr::For {
                list: Atom::Lit(Lit::Unit),
                name: format!("v{i}"),
                body: Box::new(Expr::Ret(Atom::Local(0))),
                rest: Box::new(e),
            };
        }
        let text = text_on_a_small_stack(e);
        assert!(
            text.starts_with(
                "(main\n  (for v0 ()\n    (ret %v0)\n    (for v1 ()\n      (ret %v1)\n"
            )
        );
        assert_eq!(text.lines().count(), 2 * LEVELS + 2);
        assert_closes(&text, "(ret ())", LEVELS + 1);
    }

    #[test]
    fn a_long_chain_of_one_arm_matches_prints_without_a_frame_per_level() {
        // What a sequence of `let (a, b) = …` lowers to.
        let mut e = Expr::Ret(Atom::Local(0));
        for _ in 0..LEVELS {
            e = Expr::Match(
                Atom::Lit(Lit::Unit),
                vec![Arm {
                    pat: Pat::Tuple(vec![Pat::Bind, Pat::Bind]),
                    binds: 2,
                    body: e,
                }],
            );
        }
        let text = text_on_a_small_stack(e);
        assert!(text.starts_with(
            "(main\n  (match ()\n    ((tuple b0 b1) =>\n      (match ()\n        ((tuple b0 b1) =>\n"
        ));
        assert_eq!(text.lines().count(), 2 * LEVELS + 2);
        assert_closes(&text, "(ret %b0)", 2 * LEVELS + 1);
    }

    #[test]
    fn a_long_chain_of_branches_prints_without_a_frame_per_level() {
        let mut e = Expr::Ret(Atom::Lit(Lit::Unit));
        for _ in 0..LEVELS {
            e = Expr::If(
                Atom::Lit(Lit::Bool(true)),
                Box::new(Expr::Ret(Atom::Lit(Lit::Int(1)))),
                Box::new(e),
            );
        }
        let text = text_on_a_small_stack(e);
        assert!(text.starts_with("(main\n  (if true\n    (ret 1)\n    (if true\n      (ret 1)\n"));
        assert_eq!(text.lines().count(), 2 * LEVELS + 2);
        assert_closes(&text, "(ret ())", LEVELS + 1);
    }
}
