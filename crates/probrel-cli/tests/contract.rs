//! One engine, three surfaces: for every example and golden program at seed 7,
//! the Rust facade, the human CLI and the JSON CLI must agree on status, output,
//! diagnostics and execution metadata.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use probrel::{CliDocument, Engine, RunOptions, Source};
use serde_json::{Value, json};

const SEED: u64 = 7;

fn probrel_bin(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_probrel"))
        .args(args)
        .output()
        .expect("run probrel")
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every `.probrel` in the examples and the golden programs, in a stable order.
fn all_programs() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in [
        root().join("examples"),
        root().join("crates/probrel-cli/tests/programs"),
    ] {
        for entry in std::fs::read_dir(&dir).expect("read directory") {
            let path = entry.expect("directory entry").path();
            if path.extension().is_some_and(|e| e == "probrel") {
                found.push(path);
            }
        }
    }
    found.sort();
    assert!(found.len() >= 20, "too few programs: {}", found.len());
    found
}

fn load(path: &Path) -> Source {
    let text = std::fs::read_to_string(path).expect("read program");
    Source::new(path.display().to_string(), text)
}

fn options() -> RunOptions {
    RunOptions {
        seed: SEED,
        ..RunOptions::default()
    }
}

/// Diagnostics as the protocol shows them.
fn diagnostics_json(diagnostics: &[probrel::Diagnostic]) -> Value {
    serde_json::to_value(diagnostics).expect("diagnostics serialize")
}

fn json_doc(out: &Output, name: &str) -> Value {
    assert!(
        out.stderr.is_empty(),
        "{name}: JSON mode wrote to stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{name}: not JSON: {e}"))
}

fn expected_stdout(output: &[String]) -> String {
    output.iter().map(|line| format!("{line}\n")).collect()
}

fn codes(diagnostics: &[probrel::Diagnostic]) -> Vec<&'static str> {
    diagnostics.iter().map(|d| d.code).collect()
}

/// The human surface: exit code, stdout, and stderr exactly as the facade renders
/// the diagnostics (no colour off a terminal), in report order.
fn assert_human(
    name: &str,
    out: &Output,
    status_code: u8,
    output: &[String],
    diagnostics: &[probrel::Diagnostic],
    source: &Source,
) {
    assert_eq!(
        out.status.code(),
        Some(i32::from(status_code)),
        "{name}: exit code"
    );
    let stdout = String::from_utf8(out.stdout.clone()).expect("UTF-8 stdout");
    assert_eq!(stdout, expected_stdout(output), "{name}: human stdout");
    let stderr = String::from_utf8(out.stderr.clone()).expect("UTF-8 stderr");
    let rendered: String = diagnostics
        .iter()
        .map(|d| d.render(&source.text, false))
        .collect();
    assert_eq!(stderr, rendered, "{name}: human stderr");
}

/// Everything a JSON document must share with the facade's report.
fn assert_json(name: &str, doc: &Value, expected: &CliDocument) {
    let expected = serde_json::to_value(expected).expect("document serializes");
    for key in [
        "protocol",
        "command",
        "status",
        "output",
        "diagnostics",
        "execution",
    ] {
        assert_eq!(doc[key], expected[key], "{name}: `{key}` differs");
    }
}

#[test]
fn rust_human_and_json_agree_on_every_example_and_golden_program() {
    let engine = Engine::new();
    let mut with_marker = 0;
    for path in all_programs() {
        let name = path.display().to_string();
        let source = load(&path);
        let report = engine.check_and_run(source.clone(), options());
        let exit = report.status.exit_code();
        let diags = codes(&report.diagnostics);

        // The examples that are meant to fail say so.
        if let Ok(code) = std::fs::read_to_string(path.with_extension("expected-error")) {
            with_marker += 1;
            assert!(
                diags.contains(&code.trim()),
                "{name}: expected {} in {diags:?}",
                code.trim()
            );
            assert_ne!(exit, 0, "{name}");
        }

        let human = probrel_bin(&["run", &name, "--seed", "7"]);
        assert_human(
            &name,
            &human,
            exit,
            &report.output,
            &report.diagnostics,
            &source,
        );

        let json = probrel_bin(&["run", &name, "--seed", "7", "--format", "json"]);
        assert_eq!(
            json.status.code(),
            Some(i32::from(exit)),
            "{name}: json exit"
        );
        let doc = json_doc(&json, &name);
        assert_eq!(
            doc["diagnostics"],
            diagnostics_json(&report.diagnostics),
            "{name}"
        );
        let execution = &doc["execution"];
        if report.execution.is_some() {
            assert_eq!(execution["seed"], json!(SEED), "{name}");
            assert_eq!(
                execution["limits"],
                serde_json::to_value(probrel::Limits::default()).unwrap(),
                "{name}"
            );
        }
        assert_json(&name, &doc, &CliDocument::from_run(&source, report));
    }
    assert!(with_marker > 0, "no program has an .expected-error marker");
}

#[test]
fn check_agrees_across_surfaces() {
    let engine = Engine::new();
    for path in all_programs() {
        let name = path.display().to_string();
        let source = load(&path);
        let report = engine.check(source.clone());
        let exit = report.status.exit_code();

        let human = probrel_bin(&["check", &name]);
        assert_human(&name, &human, exit, &[], &report.diagnostics, &source);

        let json = probrel_bin(&["check", &name, "--format", "json"]);
        assert_eq!(
            json.status.code(),
            Some(i32::from(exit)),
            "{name}: json exit"
        );
        let doc = json_doc(&json, &name);
        assert_eq!(
            doc["diagnostics"],
            diagnostics_json(&report.diagnostics),
            "{name}"
        );
        assert_eq!(doc["output"], json!([]), "{name}");
        assert_json(&name, &doc, &CliDocument::from_check(&source, report));
    }
}

#[test]
fn cyber_loss_with_native_input_agrees_across_surfaces() {
    // The company of docs/demos/cyber-loss.md.
    let company = json!({
        "country": "US", "industry": 9999, "revenue": 25.0,
        "employees": 180, "personal_records": 12000, "protection_score": 0.7
    });
    let path = root().join("examples/cyber_loss.probrel");
    let name = path.display().to_string();
    let input = std::env::temp_dir().join(format!("probrel-contract-{}.json", std::process::id()));
    std::fs::write(&input, company.to_string()).expect("write input");
    let input_arg = input.display().to_string();

    let source = load(&path);
    let report = Engine::new().check_and_run(
        source.clone(),
        RunOptions {
            native_input: Some(company),
            ..options()
        },
    );
    assert_eq!(report.status.exit_code(), 0, "{:?}", report.diagnostics);
    let sha = report
        .execution
        .as_ref()
        .and_then(|e| e.input_sha256.clone())
        .expect("input hash");

    let args = ["run", &name, "--input", &input_arg, "--seed", "7"];
    let human = probrel_bin(&args);
    let json = probrel_bin(&[
        "run", &name, "--input", &input_arg, "--seed", "7", "--format", "json",
    ]);
    let _ = std::fs::remove_file(&input);

    assert_human(
        &name,
        &human,
        0,
        &report.output,
        &report.diagnostics,
        &source,
    );
    assert!(
        human.stderr.is_empty(),
        "cyber_loss prints nothing to stderr"
    );
    let doc = json_doc(&json, &name);
    assert_eq!(doc["output"], json!(report.output));
    assert_eq!(doc["execution"]["input_sha256"], json!(sha));
    assert_json(&name, &doc, &CliDocument::from_run(&source, report));
}
