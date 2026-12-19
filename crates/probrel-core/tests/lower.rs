//! Source → Core snapshots (plan-3 spec § 10, row "перевод").

use probrel_core::ir::{ALL, ANY, COUNT, FILTER, FIND, FOLD, MAP, SYNTHETIC_COUNT};
use probrel_core::{lower, program_to_text};

/// Parses, checks and lowers; panics with the diagnostics if any appear.
fn core(src: &str) -> String {
    let parsed = probrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let checked = probrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        checked.diagnostics
    );
    let hir = checked.hir.expect("no errors, so HIR exists");
    program_to_text(&lower(&hir))
}

/// Only the program's own functions, so a snapshot does not repeat the
/// synthetic `map`/`filter`/`fold`.
fn own(src: &str) -> String {
    let text = core(src);
    let start = text
        .find("(fn find/2")
        .expect("synthetic find is printed last of the synthetic functions");
    let rest = &text[start..];
    let after = rest.find("\n(").expect("something follows find");
    rest[after + 1..].to_string()
}

#[test]
fn arithmetic_and_let() {
    insta::assert_snapshot!(own("let a = 1 + 2 * 3\nlet b = to_float(a) / 2.0\nprint(b)\n"), @r#"
    (main
      (let t0 (prim int_mul 2 3)
        (let a (prim int_add 1 %t0)
          (let t1 (prim to_float %a)
            (let b (prim float_div %t1 2.0)
              (let t2 (prim print %b)
                (ret ())))))))
    "#);
}

#[test]
fn tail_recursion_and_if() {
    let src = "fn fact(n: Int) -> Int {\n    if n <= 1 {\n        1\n    } else {\n        n * fact(n - 1)\n    }\n}\nprint(fact(5))\n";
    insta::assert_snapshot!(own(src), @r#"
    (fn fact/1 (n)
      (let t0 (prim int_le %n 1)
        (if %t0
          (ret 1)
          (let t1 (prim int_sub %n 1)
            (let t2 (call @fact %t1)
              (tail (prim int_mul %n %t2)))))))
    (main
      (let t0 (call @fact 5)
        (let t1 (prim print %t0)
          (ret ()))))
    "#);
}

#[test]
fn nested_patterns() {
    let src = concat!(
        "enum Role { Victim, Call(Int, Bool) }\n",
        "let (x, y) = (1, true)\n",
        "let r = Call(x, y)\n",
        "let n = match r {\n",
        "    Call(k, true) => k\n",
        "    Call(_, false) => 0\n",
        "    Victim => -1\n",
        "}\n",
        "print(n)\n",
    );
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let t0 (tuple 1 true)
        (match %t0
          ((tuple b0 b1) =>
            (let r (ctor Call %b0 %b1)
              (let n (nested
                  (match %r
                    ((Call b0 true) =>
                      (ret %b0))
                    ((Call _ false) =>
                      (ret 0))
                    (Victim =>
                      (tail (prim int_neg 1)))))
                (let t1 (prim print %n)
                  (ret ()))))))))
    "#);
}

#[test]
fn for_loop_with_tuple_pattern() {
    let src = "for (i, x) in zip(range(0, 3), [7, 8, 9]) {\n    print(i + x)\n}\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let t0 (prim range 0 3)
        (let t1 (list 7 8 9)
          (let t2 (prim zip %t0 %t1)
            (for t3 %t2
              (match %t3
                ((tuple b0 b1) =>
                  (let t4 (prim int_add %b0 %b1)
                    (tail (prim print %t4)))))
              (ret ()))))))
    "#);
}

#[test]
fn lambda_captures_the_environment() {
    let src = "let k = 10\nlet f = |x| x + k\nprint(f(1))\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let k 10
        (let f (lam (x)
            (tail (prim int_add %x %k)))
          (let t0 (call %f 1)
            (let t1 (prim print %t0)
              (ret ()))))))
    "#);
}

#[test]
fn higher_order_builtins_call_synthetic_functions() {
    let src = "let xs = [1, 2, 3]\nprint(map(xs, |x| x * 2))\nprint(xs.filter(|x| x > 1))\nprint(fold(xs, 0, |a, x| a + x))\nprint(xs.map(to_float))\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let xs (list 1 2 3)
        (let t0 (lam (x)
            (tail (prim int_mul %x 2)))
          (let t1 (call @map %xs %t0)
            (let t2 (prim print %t1)
              (let t3 (lam (x)
                  (tail (prim int_gt %x 1)))
                (let t4 (call @filter %xs %t3)
                  (let t5 (prim print %t4)
                    (let t6 (lam (a x)
                        (tail (prim int_add %a %x)))
                      (let t7 (call @fold %xs 0 %t6)
                        (let t8 (prim print %t7)
                          (let t9 (call @map %xs #to_float)
                            (let t10 (prim print %t9)
                              (ret ()))))))))))))))
    "#);
}

#[test]
fn short_circuit_operators() {
    let src = "let a = true\nlet b = a && 1 < 2\nlet c = b || 2 < 1\nprint((b, c))\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let a true
        (let b (nested
            (if %a
              (tail (prim int_lt 1 2))
              (ret false)))
          (let c (nested
              (if %b
                (ret true)
                (tail (prim int_lt 2 1))))
            (let t0 (tuple %b %c)
              (let t1 (prim print %t0)
                (ret ())))))))
    "#);
}

#[test]
fn model_run_make_and_condition() {
    let src = concat!(
        "model flip(p: Float) -> Bool {\n",
        "    sample(Bernoulli(p))\n",
        "}\n",
        "model both(p: Float) -> Bool {\n",
        "    let a = flip(p)\n",
        "    let b = flip(p)\n",
        "    condition(a)\n",
        "    observe(Bernoulli(p), b)\n",
        "    factor(-0.5)\n",
        "    a && b\n",
        "}\n",
        "let d = infer(Enumerate, both(0.5))\n",
        "print(d.prob(true))\n",
    );
    insta::assert_snapshot!(own(src), @r#"
    (model flip/1 (p)
      (let t0 (prim Bernoulli %p)
        (tail (sample %t0 @site0))))
    (model both/1 (p)
      (let a (run-model @flip @site1 %p)
        (let b (run-model @flip @site2 %p)
          (let t0 (nested
              (if %a
                (tail (factor 0.0))
                (tail (factor -inf))))
            (let t1 (prim Bernoulli %p)
              (let t2 (observe %t1 %b @site3)
                (let t3 (prim float_neg 0.5)
                  (let t4 (factor %t3)
                    (if %a
                      (ret %b)
                      (ret false))))))))))
    (main
      (let t0 (make-model @both 0.5)
        (let d (infer Enumerate/0 %t0 @site4)
          (let t1 (prim prob %d true)
            (let t2 (prim print %t1)
              (ret ()))))))
    "#);
}

#[test]
fn builtin_numeric_operations_pick_the_operand_type() {
    let src = "print(abs(-3))\nprint(abs(-3.5))\nprint(min(1, 2))\nprint(max(1.0, 2.0))\nprint(sum([1, 2]))\nprint(sum([1.0, 2.0]))\nprint(-2.5)\nprint(!true)\n";
    insta::assert_snapshot!(own(src), @r#"
    (main
      (let t0 (prim int_neg 3)
        (let t1 (prim int_abs %t0)
          (let t2 (prim print %t1)
            (let t3 (prim float_neg 3.5)
              (let t4 (prim float_abs %t3)
                (let t5 (prim print %t4)
                  (let t6 (prim int_min 1 2)
                    (let t7 (prim print %t6)
                      (let t8 (prim float_max 1.0 2.0)
                        (let t9 (prim print %t8)
                          (let t10 (list 1 2)
                            (let t11 (prim int_sum %t10)
                              (let t12 (prim print %t11)
                                (let t13 (list 1.0 2.0)
                                  (let t14 (prim float_sum %t13)
                                    (let t15 (prim print %t14)
                                      (let t16 (prim float_neg 2.5)
                                        (let t17 (prim print %t16)
                                          (let t18 (prim not true)
                                            (let t19 (prim print %t18)
                                              (ret ()))))))))))))))))))))))
    "#);
}

#[test]
fn synthetic_functions_come_first_and_user_globals_follow() {
    let src = "fn a() -> Int { 1 }\nfn b() -> Int { a() }\n";
    let parsed = probrel_syntax::parse(src);
    let checked = probrel_types::check(&parsed.program);
    let program = lower(&checked.hir.expect("checks"));
    assert_eq!(program.globals[MAP as usize].name, "map");
    assert_eq!(program.globals[FILTER as usize].name, "filter");
    assert_eq!(program.globals[FOLD as usize].name, "fold");
    assert_eq!(program.globals[COUNT as usize].name, "count");
    assert_eq!(program.globals[ANY as usize].name, "any");
    assert_eq!(program.globals[ALL as usize].name, "all");
    assert_eq!(program.globals[FIND as usize].name, "find");
    assert_eq!(program.globals[SYNTHETIC_COUNT as usize].name, "a");
    assert_eq!(program.globals[SYNTHETIC_COUNT as usize + 1].name, "b");
}

/// The synthetic functions themselves: the machine executes these bodies.
#[test]
fn synthetic_functions_are_lowered_core() {
    let text = core("print(1)\n");
    let end = text.find("\n(main").expect("main follows the functions");
    insta::assert_snapshot!(&text[..end], @r#"
    (fn map/2 (xs f)
      (let empty (prim is_empty %xs)
        (if %empty
          (tail (list))
          (let h (prim head %xs)
            (let fh (call %f %h)
              (let t (prim tail %xs)
                (let m (call @map %t %f)
                  (tail (prim cons %fh %m)))))))))
    (fn filter/2 (xs p)
      (let empty (prim is_empty %xs)
        (if %empty
          (tail (list))
          (let h (prim head %xs)
            (let t (prim tail %xs)
              (let keep (call %p %h)
                (let rest (call @filter %t %p)
                  (if %keep
                    (tail (prim cons %h %rest))
                    (ret %rest)))))))))
    (fn fold/3 (xs acc f)
      (let empty (prim is_empty %xs)
        (if %empty
          (ret %acc)
          (let h (prim head %xs)
            (let t (prim tail %xs)
              (let next (call %f %acc %h)
                (tail (call @fold %t %next %f))))))))
    (fn count/2 (xs p)
      (let empty (prim is_empty %xs)
        (if %empty
          (ret 0)
          (let h (prim head %xs)
            (let t (prim tail %xs)
              (let keep (call %p %h)
                (let rest (call @count %t %p)
                  (if %keep
                    (tail (prim int_add %rest 1))
                    (ret %rest)))))))))
    (fn any/2 (xs p)
      (let empty (prim is_empty %xs)
        (if %empty
          (ret false)
          (let h (prim head %xs)
            (let keep (call %p %h)
              (if %keep
                (ret true)
                (let t (prim tail %xs)
                  (tail (call @any %t %p)))))))))
    (fn all/2 (xs p)
      (let empty (prim is_empty %xs)
        (if %empty
          (ret true)
          (let h (prim head %xs)
            (let keep (call %p %h)
              (if %keep
                (let t (prim tail %xs)
                  (tail (call @all %t %p)))
                (ret false)))))))
    (fn find/2 (xs p)
      (let empty (prim is_empty %xs)
        (if %empty
          (ret None/0)
          (let h (prim head %xs)
            (let keep (call %p %h)
              (if %keep
                (tail (ctor Some %h))
                (let t (prim tail %xs)
                  (tail (call @find %t %p)))))))))
    "#);
}

/// Lowering recurses once per level of nesting, and the parser allows 1024
/// levels, so it runs on its own big stack: on an ordinary ~2 MiB test thread
/// this overflows otherwise (a process abort, not a catchable panic).
#[test]
fn deep_programs_lower_and_print_from_an_ordinary_test_thread() {
    let src = format!("let x = {}1\nprint(x)\n", "-".repeat(1000));
    let text = core(&src);
    assert!(text.contains("(prim int_neg"), "{}", &text[..200]);
}

/// The printer walks a chain of statements in a loop, but an expression inside
/// a computation is printed by a nested call: a block that is the value of a
/// `let`, 900 times over, needs the printer's own big stack as well.
#[test]
fn deeply_nested_blocks_print_from_an_ordinary_test_thread() {
    const DEPTH: usize = 900;
    let mut src = String::new();
    for i in 0..DEPTH {
        src.push_str(&format!("let x{i} = {{\n"));
    }
    src.push_str("1\n");
    for i in (1..DEPTH).rev() {
        src.push_str(&format!("}}\nx{i}\n"));
    }
    src.push_str("}\nprint(x0)\n");
    let text = core(&src);
    assert_eq!(text.matches("(nested\n").count(), DEPTH);
}
