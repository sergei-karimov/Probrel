use std::path::PathBuf;
use std::process::{Command, Output};

fn kestrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .args(args)
        .output()
        .expect("run kestrel")
}

/// Writes `src` to a fresh file under the target temp dir and returns its path.
fn source_file(name: &str, src: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(name);
    std::fs::write(&path, src).expect("write source");
    path
}

#[test]
fn check_accepts_valid_program() {
    let path = source_file(
        "ok.ksr",
        "enum Role { Victim, Perpetrator }\nlet x = 1 + 2\n",
    );
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn check_reports_syntax_errors_with_code_and_excerpt() {
    let path = source_file("bad.ksr", "let x = 1\nlet = 2\n");
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0010] Error: ожидалось: образец, найдено: `=`"),
        "{stderr}"
    );
    assert!(stderr.contains("bad.ksr:2:5"), "{stderr}");
    assert!(stderr.contains("let = 2"), "{stderr}");
    assert!(
        !stderr.contains('\u{1b}'),
        "no ANSI colors when stderr is not a terminal"
    );
}

#[test]
fn dump_tokens() {
    let path = source_file("tokens.ksr", "let x =\n  1\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "tokens"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "0..3 Let\n4..5 Ident(\"x\")\n6..7 Eq\n10..11 Int(1)\n11..12 Newline\n"
    );
}

#[test]
fn dump_ast() {
    let path = source_file("ast.ksr", "let y = f(1) * 2\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "(let y (* (call f 1) 2))\n"
    );
}

#[test]
fn check_reports_too_deep_nesting_instead_of_crashing() {
    let src = format!("{}{}", "{".repeat(10_000), "}".repeat(10_000));
    let path = source_file("too_deep.ksr", &src);
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0012"), "{stderr}");
}

#[test]
fn dump_ast_reports_too_long_operator_chain_instead_of_crashing() {
    let src = format!("let x = 1{}\n", " + 1".repeat(50_000));
    let path = source_file("long_chain.ksr", &src);
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0012"), "{stderr}");
}

#[test]
fn dump_ast_reports_too_long_call_chain_instead_of_crashing() {
    let src = format!("let x = f{}\n", "()".repeat(50_000));
    let path = source_file("long_call_chain.ksr", &src);
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0012"), "{stderr}");
}

#[test]
fn dump_ast_reports_too_long_method_chain_instead_of_crashing() {
    let src = format!("let x = xs{}\n", ".f(1).g".repeat(25_000));
    let path = source_file("long_method_chain.ksr", &src);
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0012"), "{stderr}");
}

#[test]
fn dump_ast_prints_a_thousand_term_chain() {
    let src = format!("let x = 1{}\n", " + 1".repeat(999));
    let path = source_file("thousand_chain.ksr", &src);
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn usage_errors_exit_64() {
    assert_eq!(kestrel(&["frobnicate"]).status.code(), Some(64));
    assert_eq!(
        kestrel(&["dump", "x.ksr", "--stage", "nope"]).status.code(),
        Some(64)
    );
    assert_eq!(
        kestrel(&["check", "/definitely/missing.ksr"]).status.code(),
        Some(64)
    );
}

#[test]
fn help_exits_zero() {
    assert_eq!(kestrel(&["--help"]).status.code(), Some(0));
}

#[test]
fn check_reports_type_errors_with_their_reason() {
    let path = source_file("type_error.ksr", "let x: Int = true\n");
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0201] Error: несовпадение типов: ожидался `Int`, найден `Bool`"),
        "{stderr}"
    );
    assert!(stderr.contains("так объявлен тип"), "{stderr}");
}

#[test]
fn check_skips_type_checking_when_parsing_failed() {
    let path = source_file("parse_then_type.ksr", "let = 1\nlet y: Int = true\n");
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0010"), "{stderr}");
    assert!(!stderr.contains("K0201"), "{stderr}");
}

#[test]
fn warnings_alone_keep_exit_code_zero() {
    let path = source_file(
        "warning.ksr",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\n",
    );
    let out = kestrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("[K0402] Warning"), "{stderr}");
}

#[test]
fn dump_hir_prints_on_warnings_only() {
    let path = source_file(
        "warning.ksr",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\n",
    );
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("K0402"), "{stderr}");
}

#[test]
fn dump_hir_prints_types() {
    let path = source_file("hir.ksr", "let y = [1, 2].map(|x| x + 1)\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "(let (y : List<Int>) (call : List<Int> map (list : List<Int> 1 2) (lambda ((x : Int)) (+ : Int x 1))))\n"
    );
}

#[test]
fn dump_hir_prints_nothing_on_type_errors() {
    let path = source_file("hir_error.ksr", "let x: Int = true\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

#[test]
fn every_example_type_checks_cleanly() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("examples directory") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ksr") {
            let out = kestrel(&["check", path.to_str().unwrap()]);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{}: {stderr}", path.display());
            assert!(stderr.is_empty(), "{}: {stderr}", path.display());
            checked += 1;
        }
    }
    assert_eq!(checked, 5, "the five example programs of spec § 11");
}
