use std::path::PathBuf;
use std::process::{Command, Output};

fn probrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_probrel"))
        .args(args)
        .output()
        .expect("run probrel")
}

/// Writes `src` to a fresh file under the target temp dir and returns its path.
fn source_file(name: &str, src: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let path = dir.join(name);
    std::fs::write(&path, src).expect("write source");
    path
}

const LEGACY_EXTENSION_MESSAGE: &str = "probrel: расширение `.ksr` принадлежит прежнему имени Kestrel; переименуйте файл в `.probrel`\n";

#[test]
fn source_extension_accepts_probrel() {
    let path = source_file("valid.probrel", "let x = 1\n");
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn source_extension_rejects_legacy_ksr_with_the_migration_message() {
    let path = source_file("legacy.ksr", "let x = 1\n");
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(64));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        LEGACY_EXTENSION_MESSAGE
    );
}

#[test]
fn source_extension_rejects_noncanonical_names() {
    for name in ["source.txt", "source.PROBREL", "source"] {
        let path = source_file(name, "let x = 1\n");
        let out = probrel(&["check", path.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(64), "{name}");
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.contains("`.probrel`"), "{name}: {stderr}");
        assert!(!stderr.contains("не удалось прочитать"), "{name}: {stderr}");
    }
}

#[test]
fn source_extension_rejects_directory_suffixes_before_reading() {
    for command in ["check", "run"] {
        for path in [
            "missing.probrel/.",
            "missing.probrel/",
            concat!("missing.", "ksr", "/."),
        ] {
            let out = probrel(&[command, path]);
            assert_eq!(out.status.code(), Some(64), "{command} {path}");
            let stderr = String::from_utf8(out.stderr).unwrap();
            assert!(
                stderr.contains("исходный файл должен иметь расширение `.probrel`"),
                "{command} {path}: {stderr}"
            );
            assert!(!stderr.contains("не удалось прочитать"), "{command} {path}");
            assert!(!stderr.contains("прежнему имени"), "{command} {path}");
        }
    }
}

#[test]
fn source_extension_reports_legacy_before_a_missing_file() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("missing.ksr");
    let _ = std::fs::remove_file(&path);
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(64));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        LEGACY_EXTENSION_MESSAGE
    );
}

#[test]
fn source_extension_keeps_the_read_error_for_missing_probrel() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("missing.probrel");
    let _ = std::fs::remove_file(&path);
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(64));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("не удалось прочитать"), "{stderr}");
    assert!(stderr.contains("missing.probrel"), "{stderr}");
}

#[test]
fn check_accepts_valid_program() {
    let path = source_file(
        "ok.probrel",
        "enum Role { Victim, Perpetrator }\nlet x = 1 + 2\n",
    );
    let out = probrel(&["check", path.to_str().unwrap()]);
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
    let path = source_file("bad.probrel", "let x = 1\nlet = 2\n");
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[P0010] Error: ожидалось: образец, найдено: `=`"),
        "{stderr}"
    );
    assert!(stderr.contains("bad.probrel:2:5"), "{stderr}");
    assert!(stderr.contains("let = 2"), "{stderr}");
    assert!(
        !stderr.contains('\u{1b}'),
        "no ANSI colors when stderr is not a terminal"
    );
}

#[test]
fn dump_tokens() {
    let path = source_file("tokens.probrel", "let x =\n  1\n");
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "tokens"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "0..3 Let\n4..5 Ident(\"x\")\n6..7 Eq\n10..11 Int(1)\n11..12 Newline\n"
    );
}

#[test]
fn dump_ast() {
    let path = source_file("ast.probrel", "let y = f(1) * 2\n");
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "(let y (* (call f 1) 2))\n"
    );
}

#[test]
fn check_reports_too_deep_nesting_instead_of_crashing() {
    let src = format!("{}{}", "{".repeat(10_000), "}".repeat(10_000));
    let path = source_file("too_deep.probrel", &src);
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("P0012"), "{stderr}");
}

#[test]
fn dump_ast_reports_too_long_operator_chain_instead_of_crashing() {
    let src = format!("let x = 1{}\n", " + 1".repeat(50_000));
    let path = source_file("long_chain.probrel", &src);
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("P0012"), "{stderr}");
}

#[test]
fn dump_ast_reports_too_long_call_chain_instead_of_crashing() {
    let src = format!("let x = f{}\n", "()".repeat(50_000));
    let path = source_file("long_call_chain.probrel", &src);
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("P0012"), "{stderr}");
}

#[test]
fn dump_ast_reports_too_long_method_chain_instead_of_crashing() {
    let src = format!("let x = xs{}\n", ".f(1).g".repeat(25_000));
    let path = source_file("long_method_chain.probrel", &src);
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("P0012"), "{stderr}");
}

#[test]
fn dump_ast_prints_a_thousand_term_chain() {
    let src = format!("let x = 1{}\n", " + 1".repeat(999));
    let path = source_file("thousand_chain.probrel", &src);
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "ast"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn usage_errors_exit_64() {
    assert_eq!(probrel(&["frobnicate"]).status.code(), Some(64));
    assert_eq!(
        probrel(&["dump", "x.probrel", "--stage", "nope"])
            .status
            .code(),
        Some(64)
    );
    assert_eq!(
        probrel(&["check", "/definitely/missing.probrel"])
            .status
            .code(),
        Some(64)
    );
}

#[test]
fn help_exits_zero() {
    assert_eq!(probrel(&["--help"]).status.code(), Some(0));
}

#[test]
fn check_reports_type_errors_with_their_reason() {
    let path = source_file("type_error.probrel", "let x: Int = true\n");
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[P0201] Error: несовпадение типов: ожидался `Int`, найден `Bool`"),
        "{stderr}"
    );
    assert!(stderr.contains("так объявлен тип"), "{stderr}");
}

#[test]
fn check_skips_type_checking_when_parsing_failed() {
    let path = source_file("parse_then_type.probrel", "let = 1\nlet y: Int = true\n");
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("P0010"), "{stderr}");
    assert!(!stderr.contains("P0201"), "{stderr}");
}

#[test]
fn warnings_alone_keep_exit_code_zero() {
    let path = source_file(
        "warning.probrel",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\n",
    );
    let out = probrel(&["check", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("[P0402] Warning"), "{stderr}");
}

#[test]
fn dump_hir_prints_on_warnings_only() {
    let path = source_file(
        "warning.probrel",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\n",
    );
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("P0402"), "{stderr}");
}

#[test]
fn dump_hir_prints_types() {
    let path = source_file("hir.probrel", "let y = [1, 2].map(|x| x + 1)\n");
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "(let (y : List<Int>) (call : List<Int> map (list : List<Int> 1 2) (lambda ((x : Int)) (+ : Int x 1))))\n"
    );
}

#[test]
fn dump_hir_prints_nothing_on_type_errors() {
    let path = source_file("hir_error.probrel", "let x: Int = true\n");
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "hir"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

/// Every example that is not declared to fail (`NAME.expected-error`, see
/// `programs.rs`) checks with no diagnostics at all, warnings included.
#[test]
fn every_example_type_checks_cleanly() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut checked = 0;
    for entry in std::fs::read_dir(&dir).expect("examples directory") {
        let path = entry.unwrap().path();
        let declared_failure = path.with_extension("expected-error").is_file();
        if path.extension().is_some_and(|e| e == "probrel") && !declared_failure {
            let out = probrel(&["check", path.to_str().unwrap()]);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.status.code(), Some(0), "{}: {stderr}", path.display());
            assert!(stderr.is_empty(), "{}: {stderr}", path.display());
            checked += 1;
        }
    }
    assert!(checked > 0, "no examples were checked");
}

#[test]
fn run_prints_to_stdout_and_exits_zero() {
    let path = source_file(
        "run_ok.probrel",
        "let x = 2\nprint(x * 21)\nprint(\"готово\")\n",
    );
    let out = probrel(&["run", path.to_str().unwrap()]);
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
    let path = dir.join(format!("probrel-company-{}.json", std::process::id()));
    let program =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cyber_loss.probrel");
    std::fs::write(
        &path,
        r#"{"country":"US","industry":9999,"revenue":25.0,"employees":180,"personal_records":12000,"protection_score":0.7}"#,
    )
    .unwrap();
    let out = probrel(&[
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
    let path = dir.join(format!("probrel-company-bad-{}.json", std::process::id()));
    let program =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/cyber_loss.probrel");
    std::fs::write(&path, r#"{"country":"US","industry":9999,"revenue":25.0,"employees":180,"personal_records":12000}"#).unwrap();
    let out = probrel(&[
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
    let program = dir.join(format!("probrel-native-{}.probrel", std::process::id()));
    let input = dir.join(format!("probrel-native-{}.json", std::process::id()));
    std::fs::write(
        &program,
        "record Person { name: String, age: Int }\nlet person = Person { // native-input: person\n    name: \"default\",\n    age: 1\n}\nprint(person.name)\nprint(person.age)\n",
    )
    .unwrap();
    std::fs::write(&input, r#"{"name":"Ada","age":37}"#).unwrap();
    let out = probrel(&[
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
    let path = source_file("run_bad.probrel", "let x: Int = true\n");
    let out = probrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8(out.stderr).unwrap().contains("P0201"));
}

#[test]
fn run_reports_runtime_errors_and_exits_two() {
    let path = source_file("run_fail.probrel", "print(1)\nprint(2 / 0)\n");
    let out = probrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    // The output produced before the error is kept.
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "1\n");
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[P0501] Error: деление на ноль"),
        "{stderr}"
    );
    assert!(stderr.contains("2 / 0"), "{stderr}");
}

#[test]
fn run_warns_and_still_runs() {
    let path = source_file(
        "run_warning.probrel",
        "enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\nprint(n)\n",
    );
    let out = probrel(&["run", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "1\n");
    assert!(String::from_utf8(out.stderr).unwrap().contains("P0402"));
}

#[test]
fn run_respects_the_fuel_limit() {
    let path = source_file(
        "run_fuel.probrel",
        "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(10000))\n",
    );
    let out = probrel(&["run", path.to_str().unwrap(), "--fuel", "100"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("[P0504] Error: превышен лимит шагов"),
        "{stderr}"
    );
    // The same program finishes with the default limit.
    let ok = probrel(&["run", path.to_str().unwrap()]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(String::from_utf8(ok.stdout).unwrap(), "0\n");
}

#[test]
fn run_rejects_a_bad_fuel_value_and_a_missing_file() {
    assert_eq!(
        probrel(&["run", "x.probrel", "--fuel", "много"])
            .status
            .code(),
        Some(64)
    );
    assert_eq!(
        probrel(&["run", "/definitely/missing.probrel"])
            .status
            .code(),
        Some(64)
    );
}

#[test]
fn dump_core_prints_the_synthetic_functions_and_main() {
    let path = source_file(
        "core.probrel",
        "fn twice(n: Int) -> Int { n * 2 }\nprint(twice(4))\n",
    );
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "core"]);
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
    let path = source_file("core_bad.probrel", "let x: Int = true\n");
    let out = probrel(&["dump", path.to_str().unwrap(), "--stage", "core"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

#[test]
fn run_is_reproducible_and_seed_changes_the_answer() {
    let path = source_file(
        "seeded.probrel",
        "model noisy() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nprint(infer(Importance(500), noisy()).mean)\n",
    );
    let file = path.to_str().unwrap();
    let first = probrel(&["run", file]);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let again = probrel(&["run", file]);
    assert_eq!(first.stdout, again.stdout, "the default seed is fixed");
    let explicit = probrel(&["run", file, "--seed", "0"]);
    assert_eq!(first.stdout, explicit.stdout, "--seed 0 is the default");
    let other = probrel(&["run", file, "--seed", "12345"]);
    assert_eq!(other.status.code(), Some(0));
    assert_ne!(first.stdout, other.stdout, "another seed, another answer");
}

#[test]
fn run_respects_the_path_budget() {
    let path = source_file(
        "paths.probrel",
        "model dice() -> Int {\n    let a = sample(UniformInt(1, 6))\n    let b = sample(UniformInt(1, 6))\n    a + b\n}\nprint(infer(Enumerate, dice()).mean)\n",
    );
    let file = path.to_str().unwrap();
    let tight = probrel(&["run", file, "--max-paths", "10"]);
    assert_eq!(tight.status.code(), Some(2));
    let stderr = String::from_utf8(tight.stderr).unwrap();
    assert!(stderr.contains("[P0508]"), "{stderr}");
    // The default budget is ample. The mean of two dice is 7; the printed value
    // carries the rounding of summing thirty-six weighted terms, so it is
    // compared as a number rather than as text.
    let ok = probrel(&["run", file]);
    assert_eq!(ok.status.code(), Some(0));
    let printed = String::from_utf8(ok.stdout).unwrap();
    let mean: f64 = printed.trim().parse().expect("a number");
    assert!((mean - 7.0).abs() < 1e-12, "mean of two dice is {printed}");
}

#[test]
fn run_rejects_bad_values_for_the_new_flags() {
    assert_eq!(
        probrel(&["run", "x.probrel", "--seed", "позже"])
            .status
            .code(),
        Some(64)
    );
    assert_eq!(
        probrel(&["run", "x.probrel", "--max-paths", "-1"])
            .status
            .code(),
        Some(64)
    );
}

#[test]
fn run_prints_an_inferred_distribution() {
    let path = source_file(
        "posterior.probrel",
        "model coin() -> Bool {\n    let flip = sample(Bernoulli(0.25))\n    observe(Bernoulli(0.9), flip)\n    flip\n}\nprint(infer(Enumerate, coin()))\n",
    );
    let out = probrel(&["run", path.to_str().unwrap()]);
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
        "mh_len.probrel",
        "model m() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nprint(len(infer(MH(4, 3), m()).samples))\n",
    );
    let out = probrel(&["run", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "4\n");
}

/// Positioning spec § 2: `--help` carries the short description, and the
/// version is the one this stage ships.
#[test]
fn help_shows_the_short_description_and_version() {
    let help = probrel(&["--help"]);
    assert!(
        String::from_utf8_lossy(&help.stdout)
            .contains("Typed probabilistic models with explicit inference."),
        "{}",
        String::from_utf8_lossy(&help.stdout)
    );
    let version = probrel(&["--version"]);
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        "probrel 0.2.1"
    );
}
