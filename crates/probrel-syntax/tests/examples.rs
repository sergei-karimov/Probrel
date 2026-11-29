use probrel_syntax::parse;

/// The spec § 4.13 example must actually parse; previously only checked by
/// hand.
#[test]
fn victim_or_perp_example_parses_with_no_diagnostics() {
    let src = include_str!("../../../examples/victim_or_perp.probrel");
    let r = parse(src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    assert_eq!(r.program.items.len(), 5);
}
