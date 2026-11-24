// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
// (clippy.toml) binds the code under test, and an independent oracle is a feature.
#![allow(clippy::disallowed_methods)]

mod common;

use common::{numbers, out_seeded};

#[test]
fn cyber_loss_components_have_a_total_and_nonnegative_parts() {
    let src = include_str!("../../../examples/cyber_loss.probrel");
    let values = numbers(&out_seeded(src, 17));
    assert!(
        values.len() >= 8,
        "expected total and expense components: {values:?}"
    );
    assert!(
        values.iter().all(|x| *x >= 0.0),
        "negative component: {values:?}"
    );
    let parts = &values[values.len() - 8..];
    assert!((parts[0] + parts[1] + parts[2] - parts[7]).abs() < 1e-12);
    assert!((parts[3] + parts[4] + parts[5] + parts[6] - parts[7]).abs() < 1e-12);
    assert!(values[5] >= values[4] && values[7] >= values[6] && values[9] >= values[8]);
}

#[test]
fn cyber_loss_queries_are_reproducible_and_ordered() {
    let src = include_str!("../../../examples/cyber_loss.probrel");
    let first = out_seeded(src, 1234);
    let second = out_seeded(src, 1234);
    assert_eq!(first, second);
    let values = numbers(&first);
    assert!(
        values[3] >= values[2],
        "q99 must be at least q50: {values:?}"
    );
}

#[test]
fn cyber_loss_mean_matches_the_independent_oracle_on_judgement_seeds() {
    let src = include_str!("../../../examples/cyber_loss.probrel");
    let seeds = [101_u64, 202, 303];
    let means: Vec<f64> = seeds
        .iter()
        .map(|seed| numbers(&out_seeded(src, *seed))[1])
        .collect();
    let mean = means.iter().sum::<f64>() / means.len() as f64;
    // Oracle: the same synthetic size adjustment and C/I/A severity means.
    let size_factor = 1.0 + 25.0 * 0.01 + 180.0 * 0.001;
    let oracle_mean = 0.79_f64.exp() * size_factor * (2_000.0 + 1_225.0 + 1_170.0);
    assert!(
        (mean - oracle_mean).abs() / oracle_mean < 0.12,
        "means={means:?}, aggregate={mean}, oracle={oracle_mean}"
    );
}

#[test]
fn cyber_loss_frequency_uses_country_and_industry_segments() {
    let base = include_str!("../../../examples/cyber_loss.probrel");
    let src = format!(
        "{base}\nlet other = Company {{ country: \"US\", industry: 9999, revenue: 25.0, employees: 180, personal_records: 12000, protection_score: 0.7 }}\nprint(frequency(company: company, coefficients: coefficients))\nprint(frequency(company: other, coefficients: coefficients))\n"
    );
    let values = numbers(&out_seeded(&src, 17));
    let n = values.len();
    assert_ne!(values[n - 2], values[n - 1]);
}

#[test]
fn cyber_loss_severity_rate_responds_to_company_size() {
    let base = include_str!("../../../examples/cyber_loss.probrel");
    let src = format!(
        "{base}\nlet large = Company {{ country: \"EE\", industry: 6201, revenue: 250.0, employees: 1800, personal_records: 12000, protection_score: 0.7 }}\nprint(severity_rate(company: company, base_rate: 0.001))\nprint(severity_rate(company: large, base_rate: 0.001))\n"
    );
    let values = numbers(&out_seeded(&src, 17));
    let n = values.len();
    assert!(values[n - 1] < values[n - 2]);
}
