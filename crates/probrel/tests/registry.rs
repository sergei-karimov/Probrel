use std::collections::BTreeSet;
use std::path::Path;

use probrel::{Diagnostic, Phase, Status, host_codes, registry};

#[test]
fn every_language_code_has_exactly_one_registry_row() {
    let declared: Vec<&str> = probrel_syntax::codes::ALL
        .iter()
        .chain(probrel_types::codes::ALL)
        .chain(probrel_machine::codes::ALL)
        .map(|(c, _)| *c)
        .collect();
    let rows: Vec<&str> = registry::LANGUAGE.iter().map(|(c, _, _)| *c).collect();
    assert_eq!(rows.len(), 40);
    assert_eq!(
        rows.iter().collect::<BTreeSet<_>>().len(),
        rows.len(),
        "duplicate registry row"
    );
    assert_eq!(
        declared.iter().collect::<BTreeSet<_>>(),
        rows.iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn every_host_code_has_exactly_one_registry_row() {
    let declared: Vec<&str> = host_codes::ALL.iter().map(|(c, _)| *c).collect();
    let rows: Vec<&str> = registry::HOST.iter().map(|(c, _, _)| *c).collect();
    assert_eq!(rows.iter().collect::<BTreeSet<_>>().len(), rows.len());
    assert_eq!(declared.len(), rows.len());
    assert_eq!(
        declared.iter().collect::<BTreeSet<_>>(),
        rows.iter().collect::<BTreeSet<_>>()
    );
}

#[test]
fn registry_values_match_the_spec_examples() {
    assert_eq!(
        registry::describe("P0201"),
        Some((Phase::Type, "type.mismatch"))
    );
    assert_eq!(
        registry::describe("P0301"),
        Some((Phase::Effect, "effect.outside_model"))
    );
    assert_eq!(
        registry::describe("P9002"),
        Some((Phase::Host, "host.output_limit"))
    );
    assert_eq!(registry::describe("P0511"), None);
    assert_eq!(registry::describe("P9019"), None);
}

#[test]
fn statuses_serialize_and_map_to_exit_codes() {
    let json = |s: Status| serde_json::to_value(s).unwrap();
    assert_eq!(json(Status::Ok), "ok");
    assert_eq!(json(Status::CompileError), "compile_error");
    assert_eq!(json(Status::RuntimeError), "runtime_error");
    assert_eq!(json(Status::UsageError), "usage_error");
    let codes: Vec<u8> = [
        Status::Ok,
        Status::CompileError,
        Status::RuntimeError,
        Status::UsageError,
    ]
    .map(Status::exit_code)
    .to_vec();
    assert_eq!(codes, [0, 1, 2, 64]);
}

fn p9_literals(dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            p9_literals(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let b = text.as_bytes();
            for i in 0..b.len().saturating_sub(6) {
                if b[i] == b'"'
                    && b[i + 1] == b'P'
                    && b[i + 2] == b'9'
                    && b[i + 3..i + 6].iter().all(u8::is_ascii_digit)
                    && b[i + 6] == b'"'
                {
                    found.push(text[i + 1..i + 6].to_owned());
                }
            }
        }
    }
}

#[test]
fn every_p9_literal_in_facade_and_cli_sources_is_a_host_code() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    p9_literals(&root.join("probrel/src"), &mut found);
    p9_literals(&root.join("probrel-cli/src"), &mut found);
    assert!(!found.is_empty());
    let known: BTreeSet<&str> = host_codes::ALL.iter().map(|(c, _)| *c).collect();
    for code in found {
        assert!(known.contains(code.as_str()), "{code} is not a host code");
    }
}

#[test]
fn a_diagnostic_serializes_to_the_v1_shape() {
    let mut internal = probrel_syntax::Diagnostic::new(
        probrel_types::codes::TYPE_MISMATCH,
        "ожидался Int, получен String",
        probrel_syntax::Span::new(41, 44),
    );
    internal.labels.push((
        probrel_syntax::Span::new(41, 44),
        "это выражение имеет тип String".to_owned(),
    ));
    let d = Diagnostic::from_internal(&internal, "model.probrel");
    assert_eq!(
        serde_json::to_value(&d).unwrap(),
        serde_json::json!({
            "code": "P0201",
            "severity": "error",
            "phase": "type",
            "message_key": "type.mismatch",
            "message": "ожидался Int, получен String",
            "primary": {
                "source": "model.probrel",
                "span": { "start_byte": 41, "end_byte": 44 },
                "range": null
            },
            "labels": [
                { "message": "это выражение имеет тип String",
                  "span": { "start_byte": 41, "end_byte": 44 } }
            ],
            "notes": []
        })
    );
}

#[test]
fn a_host_diagnostic_has_no_span_and_renders_as_one_line() {
    let d = Diagnostic::host("P9004", "не удалось прочитать x", "x.probrel");
    assert_eq!(d.primary.span, None);
    assert_eq!(
        d.render("", false),
        "[P9004] probrel: не удалось прочитать x\n"
    );
}
