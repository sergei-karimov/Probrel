use probrel_syntax::{Diagnostic, Span, codes};

#[test]
fn span_to_covers_both() {
    assert_eq!(Span::new(4, 6).to(Span::new(1, 2)), Span::new(1, 6));
}

#[test]
fn render_shows_code_message_and_note() {
    let src = "let x = @\n";
    let d = Diagnostic::new(
        codes::UNEXPECTED_CHAR,
        "неожиданный символ `@`",
        Span::new(8, 9),
    )
    .with_note("удалите символ");
    let out = d.render("main.probrel", src, false);
    assert!(
        out.contains("[P0001] Error: неожиданный символ `@`"),
        "{out}"
    );
    assert!(out.contains("main.probrel:1:9"), "{out}");
    assert!(out.contains("Note: удалите символ"), "{out}");
}

#[test]
fn render_uses_byte_offsets_with_cyrillic() {
    // "ы" is 2 bytes; the error is at byte 13 (`@`), column counted in chars is 10.
    let src = "// ыы\nlet x = @\n";
    let at = src.find('@').unwrap();
    let d = Diagnostic::new(codes::UNEXPECTED_CHAR, "плохо", Span::new(at, at + 1));
    let out = d.render("m.probrel", src, false);
    assert!(out.contains("m.probrel:2:9"), "{out}");
}
