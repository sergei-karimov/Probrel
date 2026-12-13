use probrel::{Engine, RunOptions, Source, Status};
use serde_json::json;

const SRC: &str = "record Company { name: String, size: Int }\n\nlet company = Company { // native-input: company\n    name: \"x\",\n    size: 1\n}\n\nprint(company.size / 0)\n";

fn opts(input: Option<serde_json::Value>) -> RunOptions {
    RunOptions {
        native_input: input,
        ..RunOptions::default()
    }
}

fn run(src: &str, input: Option<serde_json::Value>) -> probrel::RunReport {
    Engine::new().check_and_run(Source::new("p.probrel", src), opts(input))
}

fn primary(report: &probrel::RunReport) -> (usize, usize) {
    let s = report.diagnostics[0].primary.span.expect("span");
    (s.start_byte, s.end_byte)
}

#[test]
fn native_input_keeps_spans_of_the_user_source() {
    let plain = run(SRC, None);
    let with = run(
        SRC,
        Some(json!({"name": "a much longer company name here", "size": 12345})),
    );
    for r in [&plain, &with] {
        assert_eq!(r.status, Status::RuntimeError, "{:?}", r.diagnostics);
        assert_eq!(r.diagnostics[0].code, "P0501");
        let (s, e) = primary(r);
        assert_eq!(&SRC[s..e], "company.size / 0");
    }
    assert_eq!(primary(&plain), primary(&with));
}

#[test]
fn native_input_keeps_spans_for_compile_errors() {
    let bad = format!("{SRC}let z: Int = \"s\"\n");
    let plain = run(&bad, None);
    let with = run(&bad, Some(json!({"name": "a much longer name", "size": 5})));
    assert_eq!(plain.status, Status::CompileError);
    assert_eq!(with.status, Status::CompileError);
    assert_eq!(primary(&plain), primary(&with));
    assert_eq!(plain.diagnostics[0].labels, with.diagnostics[0].labels);
}

#[test]
fn compile_errors_of_the_rewritten_program_map_back() {
    // The placeholder alone does not compile; with input it does, and the error
    // after it must point into the user's text.
    let src = "record C { name: String, size: Int }\nlet c = C { // native-input: c\n}\nlet z: Int = \"s\"\n";
    let with = run(
        src,
        Some(json!({"name": "a long long long name", "size": 5})),
    );
    assert_eq!(with.status, Status::CompileError, "{:?}", with.diagnostics);
    let (s, e) = primary(&with);
    assert_eq!(&src[s..e], "\"s\"");
}

#[test]
fn input_values_reach_the_program() {
    let src = SRC.replace("company.size / 0", "company.size");
    let r = run(&src, Some(json!({"name": "x", "size": 12345})));
    assert_eq!(r.status, Status::Ok, "{:?}", r.diagnostics);
    assert_eq!(r.output, vec!["12345".to_owned()]);
}

#[test]
fn input_errors_have_host_codes() {
    let src = SRC.replace("company.size / 0", "company.size");
    let cases = [
        (json!([]), "P9013"),
        (json!({"name": "x"}), "P9015"),
        (json!({"name": "x", "size": 1, "more": 1}), "P9016"),
        (json!({"name": "x", "size": "x"}), "P9017"),
        (json!({"name": "x", "size": 1.5}), "P9017"),
        (json!({"name": "x", "size": 1e30}), "P9018"),
        (
            serde_json::from_str(r#"{"name": "x", "size": 18446744073709551615}"#).unwrap(),
            "P9018",
        ),
    ];
    for (input, code) in cases {
        let r = run(&src, Some(input.clone()));
        assert_eq!(r.status, Status::UsageError, "{input}");
        assert_eq!(r.diagnostics[0].code, code, "{input}");
    }
    let r = run("print(1)\n", Some(json!({})));
    assert_eq!(r.status, Status::UsageError);
    assert_eq!(r.diagnostics[0].code, "P9014");
}

#[test]
fn input_sha256_is_canonical() {
    let src = SRC.replace("company.size / 0", "company.size");
    let a = run(&src, Some(json!({"size": 1, "name": "x"})));
    let b = run(&src, Some(json!({"name": "x", "size": 1})));
    let ha = a.execution.unwrap().input_sha256.unwrap();
    assert_eq!(ha.len(), 64);
    assert_eq!(Some(ha), b.execution.unwrap().input_sha256);
    assert!(run(&src, None).execution.unwrap().input_sha256.is_none());
}

#[test]
fn source_sha256_ignores_input() {
    let src = SRC.replace("company.size / 0", "company.size");
    let a = run(&src, None).execution.unwrap().source_sha256;
    let b = run(&src, Some(json!({"name": "x", "size": 9})))
        .execution
        .unwrap()
        .source_sha256;
    assert_eq!(a, b);
}

#[test]
fn compiled_program_runs_with_input() {
    let src = SRC.replace("company.size / 0", "company.size");
    let engine = Engine::new();
    let program = engine
        .compile(Source::new("p.probrel", src))
        .program
        .unwrap();
    let r = engine.run(&program, opts(Some(json!({"name": "x", "size": 7}))));
    assert_eq!(r.status, Status::Ok, "{:?}", r.diagnostics);
    assert_eq!(r.output, vec!["7".to_owned()]);
}

#[test]
fn oversized_input_is_p9011() {
    let r = run(
        SRC,
        Some(json!({"name": "a".repeat(4 * 1024 * 1024), "size": 1})),
    );
    assert_eq!(r.status, Status::UsageError);
    assert_eq!(r.diagnostics[0].code, "P9011");
}

#[test]
fn source_plus_input_may_exceed_the_source_limit() {
    // Each part is under 4 MiB; the rewritten text is over it.
    let comment = format!("// {}\n", "c".repeat(3 * 1024 * 1024));
    let src = format!(
        "{comment}{}",
        SRC.replace("company.size / 0", "company.size")
    );
    assert!(src.len() < probrel::MAX_SOURCE_BYTES);
    let name = "n".repeat(2 * 1024 * 1024);
    let r = run(&src, Some(json!({"name": name, "size": 3})));
    assert_eq!(r.status, Status::Ok, "{:?}", r.diagnostics.first());
    assert_eq!(r.output, vec!["3".to_owned()]);
}

#[test]
fn string_fields_with_escapes_and_unicode_reach_the_program() {
    let src = SRC.replace("company.size / 0", "company.name");
    let name = "q\"\\ \u{301} \u{1F600}\tend";
    let r = run(&src, Some(json!({"name": name, "size": 1})));
    assert_eq!(r.status, Status::Ok, "{:?}", r.diagnostics.first());
    assert_eq!(r.output, vec![format!("{name:?}")]);
}
