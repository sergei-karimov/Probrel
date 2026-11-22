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
    assert_eq!(
        checked, 9,
        "the nine example programs including cyber-loss, feature stream and feature window"
    );
}

#[test]
fn run_prints_to_stdout_and_exits_zero() {
    let path = source_file(
        "run_ok.ksr",
        "let x = 2\nprint(x * 21)\nprint(\"готово\")\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "42\n\"готово\"\n");
    assert!(out.stderr.is_empty());
}

#[test]
fn run_accepts_native_company_json() {
    let dir = std::env::temp_dir();
    let path = dir.join(format!("kestrel-company-{}.json", std::process::id()));
    let program = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cyber_loss.ksr");
    std::fs::write(
        &path,
        r#"{"country":"US","industry":9999,"revenue":25.0,"employees":180,"personal_records":12000,"protection_score":0.7}"#,
    )
    .unwrap();
    let out = kestrel(&[
        "run",
        program.to_str().unwrap(),
        "--input",
        path.to_str().unwrap(),
        "--seed",
        "7",
    ]);
    let _ = std::fs::remove_file(path);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.stdout.is_empty());
}

#[test]
fn run_rejects_native_company_json_with_a_missing_field() {
    let dir = std::env::temp_dir();
    let path = dir.join(format!("kestrel-company-bad-{}.json", std::process::id()));
    let program = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cyber_loss.ksr");
    std::fs::write(&path, r#"{"country":"US","industry":9999,"revenue":25.0,"employees":180,"personal_records":12000}"#).unwrap();
    let out = kestrel(&[
        "run",
        program.to_str().unwrap(),
        "--input",
        path.to_str().unwrap(),
    ]);
    let _ = std::fs::remove_file(path);
    assert_eq!(out.status.code(), Some(64));
    assert!(String::from_utf8_lossy(&out.stderr).contains("protection_score"));
}

#[test]
fn run_accepts_native_input_for_an_arbitrary_record_marker() {
    let dir = std::env::temp_dir();
    let program = dir.join(format!("kestrel-native-{}.ksr", std::process::id()));
    let input = dir.join(format!("kestrel-native-{}.json", std::process::id()));
    std::fs::write(
        &program,
        "record Person { name: String, age: Int }\nlet person = Person { // native-input: person\n    name: \"default\",\n    age: 1\n}\nprint(person.name)\nprint(person.age)\n",
    )
    .unwrap();
    std::fs::write(&input, r#"{"name":"Ada","age":37}"#).unwrap();
    let out = kestrel(&[
        "run",
        program.to_str().unwrap(),
        "--input",
        input.to_str().unwrap(),
    ]);
    let _ = std::fs::remove_file(program);
    let _ = std::fs::remove_file(input);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "\"Ada\"\n37\n");
}

#[test]
fn run_reports_compile_errors_and_exits_one() {
    let path = source_file("run_bad.ksr", "let x: Int = true\n");
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("K0201"));
}

#[test]
fn run_reports_runtime_errors_and_exits_two() {
    let path = source_file("run_fail.ksr", "print(1)\nprint(2 / 0)\n");
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    // The output produced before the error is kept.
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "1\n");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0501] Error: деление на ноль"),
        "{stderr}"
    );
    assert!(stderr.contains("2 / 0"), "{stderr}");
}

#[test]
fn run_warns_and_still_runs() {
    let path = source_file(
        "run_warning.ksr",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\nprint(n)\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "1\n");
    assert!(String::from_utf8(out.stderr).unwrap().contains("K0402"));
}

#[test]
fn run_respects_the_fuel_limit() {
    let path = source_file(
        "run_fuel.ksr",
        "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(10000))\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap(), "--fuel", "100"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[K0504] Error: превышен лимит шагов"),
        "{stderr}"
    );
    // The same program finishes with the default limit.
    let ok = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(String::from_utf8(ok.stdout).unwrap(), "0\n");
}

#[test]
fn run_rejects_a_bad_fuel_value_and_a_missing_file() {
    assert_eq!(
        kestrel(&["run", "x.ksr", "--fuel", "много"]).status.code(),
        Some(64)
    );
    assert_eq!(
        kestrel(&["run", "/definitely/missing.ksr"]).status.code(),
        Some(64)
    );
}

#[test]
fn dump_core_prints_the_synthetic_functions_and_main() {
    let path = source_file(
        "core.ksr",
        "fn twice(n: Int) -> Int { n * 2 }\nprint(twice(4))\n",
    );
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "core"]);
    assert_eq!(out.status.code(), Some(0));
    let core = String::from_utf8(out.stdout).unwrap();
    assert!(core.starts_with("(fn map/2 (xs f)\n"), "{core}");
    assert!(
        core.contains("(fn twice/1 (n)\n  (tail (prim int_mul %n 2)))\n"),
        "{core}"
    );
    assert!(
        core.contains(
            "(main\n  (let t0 (call @twice 4)\n    (let t1 (prim print %t0)\n      (ret ()))))\n"
        ),
        "{core}"
    );
}

#[test]
fn dump_core_prints_nothing_on_type_errors() {
    let path = source_file("core_bad.ksr", "let x: Int = true\n");
    let out = kestrel(&["dump", path.to_str().unwrap(), "--stage", "core"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

#[test]
fn run_is_reproducible_and_seed_changes_the_answer() {
    let path = source_file(
        "seeded.ksr",
        "model noisy() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nprint(infer(Importance(500), noisy()).mean)\n",
    );
    let file = path.to_str().unwrap();
    let first = kestrel(&["run", file]);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let again = kestrel(&["run", file]);
    assert_eq!(first.stdout, again.stdout, "the default seed is fixed");
    let explicit = kestrel(&["run", file, "--seed", "0"]);
    assert_eq!(first.stdout, explicit.stdout, "--seed 0 is the default");
    let other = kestrel(&["run", file, "--seed", "12345"]);
    assert_eq!(other.status.code(), Some(0));
    assert_ne!(first.stdout, other.stdout, "another seed, another answer");
}

#[test]
fn run_respects_the_path_budget() {
    let path = source_file(
        "paths.ksr",
        "model dice() -> Int {\n    let a = sample(UniformInt(1, 6))\n    let b = sample(UniformInt(1, 6))\n    a + b\n}\nprint(infer(Enumerate, dice()).mean)\n",
    );
    let file = path.to_str().unwrap();
    let tight = kestrel(&["run", file, "--max-paths", "10"]);
    assert_eq!(tight.status.code(), Some(2));
    let stderr = String::from_utf8(tight.stderr).unwrap();
    assert!(stderr.contains("[K0508]"), "{stderr}");
    // The default budget is ample. The mean of two dice is 7; the printed value
    // carries the rounding of summing thirty-six weighted terms, so it is
    // compared as a number rather than as text.
    let ok = kestrel(&["run", file]);
    assert_eq!(ok.status.code(), Some(0));
    let printed = String::from_utf8(ok.stdout).unwrap();
    let mean: f64 = printed.trim().parse().expect("a number");
    assert!((mean - 7.0).abs() < 1e-12, "mean of two dice is {printed}");
}

#[test]
fn run_rejects_bad_values_for_the_new_flags() {
    assert_eq!(
        kestrel(&["run", "x.ksr", "--seed", "позже"]).status.code(),
        Some(64)
    );
    assert_eq!(
        kestrel(&["run", "x.ksr", "--max-paths", "-1"])
            .status
            .code(),
        Some(64)
    );
}

#[test]
fn run_prints_an_inferred_distribution() {
    let path = source_file(
        "posterior.ksr",
        "model coin() -> Bool {\n    let flip = sample(Bernoulli(0.25))\n    observe(Bernoulli(0.9), flip)\n    flip\n}\nprint(infer(Enumerate, coin()))\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    // P(true) = 0.25·0.9 / (0.25·0.9 + 0.75·0.1) = 0.75.
    assert!(
        text.starts_with("точное распределение: 2 значений, log Z = "),
        "{text}"
    );
    assert!(text.contains("true   0.7500"), "{text}");
    assert!(text.contains("false  0.2500"), "{text}");
}

/// `MH(n, burn)` keeps the last `n` of `burn + n` states. Checked here, small, on
/// purpose: this binary runs before `criteria`, whose `MH(20000, 2000)` would run for
/// hours under a chain that took `burn · n` steps, so a wrong step count fails in
/// seconds instead of hiding behind a timeout.
#[test]
fn run_keeps_the_last_n_states_of_mh() {
    let path = source_file(
        "mh_len.ksr",
        "model m() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nprint(len(infer(MH(4, 3), m()).samples))\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "4\n");
}
