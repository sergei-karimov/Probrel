//! The JSON CLI protocol (spec § 7): every outcome is one schema-valid document
//! equal to a golden file. Run with `UPDATE_GOLDEN=1` to rewrite the goldens.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use sha2::{Digest, Sha256};

const SHA_PLACEHOLDER: &str = "<source-sha256>";
const VERSION_PLACEHOLDER: &str = "<engine-version>";

fn json_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/json")
}

/// Runs the binary inside `tests/json`, so source names are relative paths.
fn probrel(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_probrel"))
        .current_dir(json_dir())
        .args(args)
        .output()
        .expect("run probrel")
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn validator() -> jsonschema::Validator {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/cli-v1.schema.json");
    let schema: Value =
        serde_json::from_slice(&std::fs::read(path).expect("read schema")).expect("schema is JSON");
    jsonschema::validator_for(&schema).expect("schema compiles")
}

fn assert_schema_valid(doc: &Value) {
    let errors: Vec<String> = validator()
        .iter_errors(doc)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{doc}\n{errors:?}");
}

/// Checks the shape of one outcome and returns the document.
fn document(out: &Output, expected_exit: i32) -> Value {
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout.clone()).expect("UTF-8");
    assert!(
        stdout.ends_with('\n') && !stdout.ends_with("\n\n"),
        "{stdout:?}"
    );
    let doc: Value = serde_json::from_str(&stdout).expect("stdout is one JSON document");
    assert_eq!(out.status.code(), Some(expected_exit), "{doc}");
    let status = doc["status"].as_str().expect("status");
    let by_status = match status {
        "ok" => 0,
        "compile_error" => 1,
        "runtime_error" => 2,
        "usage_error" => 64,
        other => panic!("unknown status {other}"),
    };
    assert_eq!(by_status, expected_exit);
    assert_schema_valid(&doc);
    doc
}

/// Replaces the source hash by a placeholder after checking it against the file.
fn normalize(mut doc: Value, file: Option<&str>) -> Value {
    assert_eq!(doc["engine_version"], env!("CARGO_PKG_VERSION"));
    doc["engine_version"] = Value::String(VERSION_PLACEHOLDER.to_owned());
    if let Some(sha) = doc["source"]["sha256"].as_str() {
        let text = std::fs::read(json_dir().join(file.expect("a file"))).unwrap();
        assert_eq!(sha, sha256_hex(&text));
        doc["source"]["sha256"] = Value::String(SHA_PLACEHOLDER.to_owned());
    }
    doc
}

fn assert_golden(name: &str, doc: &Value) {
    let path = json_dir().join(format!("{name}.json"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let mut text = serde_json::to_string_pretty(doc).unwrap();
        text.push('\n');
        std::fs::write(&path, text).unwrap();
    }
    let golden: Value = serde_json::from_slice(&std::fs::read(&path).expect("golden exists"))
        .expect("golden is JSON");
    assert_eq!(&golden, doc, "golden {name}");
    // The placeholder stands for a real hash, which the schema requires.
    let mut concrete = golden;
    if concrete["source"]["sha256"] == SHA_PLACEHOLDER {
        concrete["source"]["sha256"] = Value::String("0".repeat(64));
    }
    assert_schema_valid(&concrete);
}

struct Case {
    golden: &'static str,
    args: &'static [&'static str],
    file: Option<&'static str>,
    exit: i32,
}

const CASES: &[Case] = &[
    Case {
        golden: "run_ok",
        args: &["run", "coin.probrel", "--seed", "7", "--format", "json"],
        file: Some("coin.probrel"),
        exit: 0,
    },
    Case {
        golden: "check_warning",
        args: &["check", "warning.probrel", "--format", "json"],
        file: Some("warning.probrel"),
        exit: 0,
    },
    Case {
        golden: "check_syntax_error",
        args: &["check", "syntax_error.probrel", "--format", "json"],
        file: Some("syntax_error.probrel"),
        exit: 1,
    },
    Case {
        golden: "check_type_error",
        args: &["check", "type_error.probrel", "--format=json"],
        file: Some("type_error.probrel"),
        exit: 1,
    },
    Case {
        golden: "run_runtime_error",
        args: &["run", "runtime_error.probrel", "--format", "json"],
        file: Some("runtime_error.probrel"),
        exit: 2,
    },
    Case {
        golden: "run_partial_output",
        args: &["run", "partial_output.probrel", "--format", "json"],
        file: Some("partial_output.probrel"),
        exit: 2,
    },
    Case {
        golden: "run_usage_error",
        args: &["run", "coin.probrel", "--fuel", "0", "--format", "json"],
        file: Some("coin.probrel"),
        exit: 64,
    },
    Case {
        golden: "run_missing_file",
        args: &["run", "missing.probrel", "--format", "json"],
        file: None,
        exit: 64,
    },
    Case {
        golden: "dump_core",
        args: &[
            "dump",
            "small.probrel",
            "--stage",
            "core",
            "--format",
            "json",
        ],
        file: Some("small.probrel"),
        exit: 0,
    },
];

#[test]
fn every_outcome_is_one_schema_valid_document() {
    for case in CASES {
        let out = probrel(case.args);
        let doc = normalize(document(&out, case.exit), case.file);
        assert_golden(case.golden, &doc);
    }
}

#[test]
fn bad_arguments_in_json_mode_are_a_document() {
    let cases: &[(&[&str], Option<&str>)] = &[
        (
            &["run", "x.probrel", "--format", "json", "--seed", "abc"],
            Some("run"),
        ),
        (&["check", "--format=json", "--bogus"], Some("check")),
        (&["run", "--format", "json"], Some("run")),
        (&["--bogus", "--format", "json"], None),
    ];
    for (args, command) in cases {
        let doc = document(&probrel(args), 64);
        assert_eq!(doc["status"], "usage_error", "{args:?}");
        assert_eq!(doc["diagnostics"][0]["code"], "P9009", "{args:?}");
        assert_eq!(doc["command"], command.map_or(Value::Null, Value::from));
        assert_eq!(doc["source"], Value::Null);
        let message = doc["diagnostics"][0]["message"].as_str().unwrap();
        assert!(
            !message.is_empty() && !message.contains('\n'),
            "{message:?}"
        );
        for note in doc["diagnostics"][0]["notes"].as_array().unwrap() {
            let note = note.as_str().unwrap();
            assert!(!note.is_empty() && note.trim() == note, "{note:?}");
            assert!(
                !note.starts_with("Usage:") && !note.starts_with("For more information"),
                "{note:?}"
            );
        }
    }
    let doc = normalize(document(&probrel(&["run", "--format", "json"]), 64), None);
    assert_golden("bad_arguments", &doc);
}

#[test]
fn help_and_version_stay_human_in_json_mode() {
    let out = probrel(&["--version", "--format", "json"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("probrel {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(out.stderr.is_empty());
    let out = probrel(&["run", "--help", "--format=json"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8(out.stdout).unwrap().contains("Usage:"));
}

const ENVELOPE_FIELDS: [&str; 9] = [
    "protocol",
    "command",
    "status",
    "engine_version",
    "source",
    "stage",
    "diagnostics",
    "output",
    "execution",
];

#[test]
fn all_envelope_fields_are_always_present() {
    let mut checked = 0;
    for entry in std::fs::read_dir(json_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let doc: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let keys: BTreeSet<&str> = doc
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(keys, ENVELOPE_FIELDS.into(), "{}", path.display());
            checked += 1;
        }
    }
    assert!(checked >= CASES.len());
}

#[test]
fn json_output_equals_human_stdout() {
    let json = document(
        &probrel(&["run", "coin.probrel", "--seed", "7", "--format", "json"]),
        0,
    );
    let human = probrel(&["run", "coin.probrel", "--seed", "7"]);
    let lines: Vec<&str> = json["output"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect();
    assert_eq!(
        format!("{}\n", lines.join("\n")),
        String::from_utf8(human.stdout).unwrap()
    );
}

#[test]
fn host_failures_with_a_known_source_keep_its_name() {
    let doc = document(&probrel(&["check", "notes.txt", "--format", "json"]), 64);
    assert_eq!(doc["diagnostics"][0]["code"], "P9006");
    assert_eq!(doc["source"]["name"], "notes.txt");
    assert_eq!(doc["source"]["sha256"], Value::Null);
}

#[test]
fn a_number_out_of_range_in_the_input_is_p9018() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let program = dir.join("json_huge_number.probrel");
    std::fs::write(
        &program,
        "record R { rate: Float }\nlet r = R { // native-input: r\n    rate: 0.0\n}\nprint(r.rate)\n",
    )
    .unwrap();
    let input = dir.join("json_huge_number.json");
    std::fs::write(&input, r#"{"rate":1e400}"#).unwrap();
    let doc = document(
        &probrel(&[
            "run",
            program.to_str().unwrap(),
            "--input",
            input.to_str().unwrap(),
            "--format",
            "json",
        ]),
        64,
    );
    assert_eq!(doc["diagnostics"][0]["code"], "P9018");
    assert_eq!(doc["diagnostics"][0]["primary"]["span"], Value::Null);
}
