//! Golden programs (plan-3 spec § 10, row "golden").
//!
//! For every `programs/NAME.ksr`, `kestrel run` must print `NAME.expected`.
//! A program that is meant to fail also has `NAME.expected-error` with the
//! expected code, and then `run` must exit with 2.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn kestrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kestrel"))
        .args(args)
        .output()
        .expect("run kestrel")
}

fn programs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs")
}

/// Every `.ksr` in the directory, in a stable order.
fn programs() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(programs_dir())
        .expect("read programs")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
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
        let out = kestrel(&["run", path.to_str().expect("utf-8 path")]);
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
/// `.ksr` program that actually exists — catches a misspelled name or a
/// leftover file from a renamed/deleted program, which a `.ksr`-driven scan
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
        let program = path.with_extension("ksr");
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
        let checked = kestrel(&["check", file]);
        assert_eq!(
            checked.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
        let dumped = kestrel(&["dump", file, "--stage", "core"]);
        assert_eq!(dumped.status.code(), Some(0));
        let core = String::from_utf8(dumped.stdout).expect("Core is UTF-8");
        assert!(core.starts_with("(fn map/2"), "{core}");
        assert!(core.contains("(main"), "{core}");
    }
}

/// The showcase in `examples/`: four of the five run now, and the one that asks
/// for `SMC` stops with K0511 until the next task.
#[test]
fn every_example_runs_or_names_the_missing_strategy() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read examples")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
        .collect();
    examples.sort();
    assert_eq!(examples.len(), 5, "the showcase has five programs");
    // `surveillance_hmm` asks for SMC, which lands in the next task.
    let awaiting_plan_5 = ["surveillance_hmm.ksr"];
    for path in examples {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
        let file = path.to_str().expect("utf-8 path");
        let dumped = kestrel(&["dump", file, "--stage", "core"]);
        assert_eq!(
            dumped.status.code(),
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&dumped.stderr)
        );
        let run = kestrel(&["run", file]);
        let stderr = String::from_utf8(run.stderr).expect("diagnostics are UTF-8");
        if awaiting_plan_5.contains(&name.as_str()) {
            assert_eq!(run.status.code(), Some(2), "{name}: {stderr}");
            assert!(stderr.contains("K0511"), "{name}: {stderr}");
        } else {
            assert_eq!(run.status.code(), Some(0), "{name}: {stderr}");
            assert!(
                !String::from_utf8_lossy(&run.stdout).is_empty(),
                "{name} printed nothing"
            );
        }
    }
}
