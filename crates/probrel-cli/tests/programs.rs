//! Golden programs (plan-3 spec § 10, row "golden").
//!
//! For every `programs/NAME.probrel`, `probrel run` must print `NAME.expected`.
//! A program that is meant to fail also has `NAME.expected-error` with the
//! expected code, and then `run` must exit with 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn probrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_probrel"))
        .args(args)
        .output()
        .expect("run probrel")
}

fn programs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs")
}

/// Every `.probrel` in the directory, in a stable order.
fn programs() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(programs_dir())
        .expect("read programs")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "probrel"))
        .collect();
    found.sort();
    assert!(!found.is_empty(), "no golden programs found");
    found
}

#[test]
fn every_golden_program_prints_what_it_should() {
    for path in programs() {
        let name = path.file_name().expect("file name").to_string_lossy();
        let expected = std::fs::read_to_string(path.with_extension("expected"))
            .unwrap_or_else(|e| panic!("{name}: no .expected file: {e}"));
        let error_file = path.with_extension("expected-error");
        let expected_error = std::fs::read_to_string(&error_file).ok().inspect(|code| {
            assert!(
                !code.trim().is_empty(),
                "{name}: {} is empty or whitespace-only",
                error_file.display()
            );
        });
        let out = probrel(&["run", path.to_str().expect("utf-8 path")]);
        let stdout = String::from_utf8(out.stdout).expect("output is UTF-8");
        let stderr = String::from_utf8(out.stderr).expect("diagnostics are UTF-8");
        assert_eq!(stdout, expected, "{name}: output differs\n{stderr}");
        match expected_error {
            None => assert_eq!(out.status.code(), Some(0), "{name}: {stderr}"),
            Some(code) => {
                assert_eq!(out.status.code(), Some(2), "{name}: {stderr}");
                assert!(
                    stderr.contains(code.trim()),
                    "{name}: expected {code} in\n{stderr}"
                );
            }
        }
    }
}

/// Every `.expected` / `.expected-error` companion file must belong to a
/// `.probrel` program that actually exists — catches a misspelled name or a
/// leftover file from a renamed/deleted program, which a `.probrel`-driven scan
/// would otherwise miss silently.
#[test]
fn every_companion_file_belongs_to_an_existing_program() {
    for entry in std::fs::read_dir(programs_dir()).expect("read programs") {
        let path = entry.expect("directory entry").path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if ext != "expected" && ext != "expected-error" {
            continue;
        }
        let program = path.with_extension("probrel");
        assert!(
            program.is_file(),
            "{}: no matching program {}",
            path.file_name().expect("file name").to_string_lossy(),
            program.display()
        );
    }
}

/// Every golden program also passes `check` and lowers to Core.
#[test]
fn every_golden_program_checks_and_lowers() {
    for path in programs() {
        let file = path.to_str().expect("utf-8 path");
        let checked = probrel(&["check", file]);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
        let dumped = probrel(&["dump", file, "--stage", "core"]);
        assert_eq!(dumped.status.code(), Some(0));
        let core = String::from_utf8(dumped.stdout).expect("Core is UTF-8");
        assert!(core.starts_with("(fn map/2"), "{core}");
        assert!(core.contains("(main"), "{core}");
    }
}

/// Every Probrel example in `examples/` runs and prints an answer.
#[test]
fn every_example_runs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read examples")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "probrel"))
        .collect();
    examples.sort();
    assert_eq!(examples.len(), 9, "all nine Probrel examples are covered");
    // Every example runs now: the last strategy landed with this plan.
    for path in examples {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
        let file = path.to_str().expect("utf-8 path");
        let dumped = probrel(&["dump", file, "--stage", "core"]);
        assert_eq!(
            dumped.status.code(),
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&dumped.stderr)
        );
        let run = probrel(&["run", file]);
        let stderr = String::from_utf8(run.stderr).expect("diagnostics are UTF-8");
        assert_eq!(run.status.code(), Some(0), "{name}: {stderr}");
        assert!(
            !String::from_utf8_lossy(&run.stdout).is_empty(),
            "{name} printed nothing"
        );
    }
}
