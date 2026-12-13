use probrel::output::split_output;
use probrel::{
    CompiledProgram, DumpStage, Engine, MAX_SOURCE_BYTES, Phase, Severity, Source, Status,
};

const COIN: &str = include_str!("../../../examples/coin.probrel");

#[test]
fn check_ok_program() {
    let report = Engine::new().check(Source::new("coin.probrel", COIN));
    assert_eq!(report.status, Status::Ok);
    assert!(report.diagnostics.is_empty());
}

#[test]
fn check_reports_a_type_error_with_v1_fields() {
    let report = Engine::new().check(Source::new("bad.probrel", "let x: Int = true\n"));
    assert_eq!(report.status, Status::CompileError);
    let d = &report.diagnostics[0];
    assert_eq!(d.code, "P0201");
    assert_eq!(d.phase, Phase::Type);
    assert_eq!(d.primary.source, "bad.probrel");
    assert!(d.primary.span.is_some());
}

#[test]
fn warnings_keep_status_ok() {
    let src = "let x = match true {\n  true => 1,\n  false => 2,\n  _ => 3,\n}\n";
    let report = Engine::new().check(Source::new("w.probrel", src));
    assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, "P0402");
    assert_eq!(report.diagnostics[0].severity, Severity::Warning);
}

#[test]
fn empty_name_becomes_memory() {
    assert_eq!(Source::new("", "").name, "<memory>");
}

#[test]
fn oversized_source_is_p9001() {
    let text = "a".repeat(MAX_SOURCE_BYTES + 1);
    let report = Engine::new().check(Source::new("big.probrel", text));
    assert_eq!(report.status, Status::UsageError);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, "P9001");
    assert_eq!(
        report.diagnostics[0].message,
        format!(
            "исходник занимает {} байт, предел {MAX_SOURCE_BYTES}",
            MAX_SOURCE_BYTES + 1
        )
    );
    assert_eq!(report.diagnostics[0].phase, Phase::Host);
}

#[test]
fn compile_gives_a_program_only_without_errors() {
    let engine = Engine::new();
    let ok = engine.compile(Source::new("coin.probrel", COIN));
    assert_eq!(ok.status, Status::Ok);
    let program = ok.program.expect("program");
    assert_eq!(program.source_sha256().len(), 64);
    assert!(
        program
            .source_sha256()
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    );
    assert_eq!(program.source().name, "coin.probrel");
    let bad = engine.compile(Source::new("b.probrel", "let x: Int = true\n"));
    assert_eq!(bad.status, Status::CompileError);
    assert!(bad.program.is_none());
}

#[test]
fn compiled_program_is_send_and_sync() {
    fn assert<T: Send + Sync + Clone>() {}
    assert::<CompiledProgram>();
    assert::<Engine>();
}

#[test]
fn dump_core_matches_the_cli_text() {
    let parsed = probrel_syntax::parse(COIN);
    let hir = probrel_types::check(&parsed.program).hir.expect("hir");
    let expected = probrel_core::program_to_text(&probrel_core::lower(&hir));
    let report = Engine::new().dump(Source::new("coin.probrel", COIN), DumpStage::Core);
    assert_eq!(report.status, Status::Ok);
    assert_eq!(report.stage, DumpStage::Core);
    assert_eq!(report.output, split_output(&expected));
}

#[test]
fn dump_tokens_prints_tokens_even_with_lexer_errors() {
    let report = Engine::new().dump(Source::new("t.probrel", "let $ = 1"), DumpStage::Tokens);
    assert_eq!(report.status, Status::CompileError);
    assert!(!report.output.is_empty());
    assert!(report.output[0].starts_with("0..3 "), "{:?}", report.output);
}

#[test]
fn dump_ast_on_error_has_empty_output() {
    let report = Engine::new().dump(Source::new("t.probrel", "let = \n"), DumpStage::Ast);
    assert_eq!(report.status, Status::CompileError);
    assert!(report.output.is_empty());
}

#[test]
fn dump_hir_and_ast_print_for_valid_programs() {
    let engine = Engine::new();
    for stage in [DumpStage::Ast, DumpStage::Hir] {
        let r = engine.dump(Source::new("coin.probrel", COIN), stage);
        assert_eq!(r.status, Status::Ok);
        assert!(!r.output.is_empty());
    }
}

#[test]
fn split_output_round_trips() {
    for text in ["", "a\n", "a", "a\n\nb\n", "\n", "a\nb"] {
        let lines = split_output(text);
        let back: String = lines.iter().map(|l| format!("{l}\n")).collect();
        if text.is_empty() || text.ends_with('\n') {
            assert_eq!(back, text);
        } else {
            assert_eq!(back, format!("{text}\n"));
        }
    }
    assert_eq!(split_output("a\n\n"), ["a", ""]);
}
