mod common;

use common::{numbers, out_seeded};

#[test]
fn cyber_loss_components_have_a_total_and_nonnegative_parts() {
    let src = include_str!("../../../examples/cyber_loss.ksr");
    let values = numbers(&out_seeded(src, 17));
    assert!(
        values.len() >= 8,
        "expected total and expense components: {values:?}"
    );
    assert!(
        values.iter().all(|x| *x >= 0.0),
        "negative component: {values:?}"
    );
    assert!((values[4] + values[5] + values[6] - values[11]).abs() < 1e-12);
    assert!((values[7] + values[8] + values[9] + values[10] - values[11]).abs() < 1e-12);
}

#[test]
fn cyber_loss_queries_are_reproducible_and_ordered() {
    let src = include_str!("../../../examples/cyber_loss.ksr");
    let first = out_seeded(src, 1234);
    let second = out_seeded(src, 1234);
    assert_eq!(first, second);
    let values = numbers(&first);
    assert!(
        values[3] >= values[2],
        "q99 must be at least q50: {values:?}"
    );
}
