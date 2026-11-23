//! Every shape a distribution prints in (spec § 7): a built-in as its
//! constructor, a small support as a table, a numeric sample as a summary with a
//! histogram, and a large non-numeric support as its most probable values.

mod common;

use common::out;

#[test]
fn a_builtin_prints_as_its_constructor() {
    let text = out("\
print(Normal(0.0, 1.0))
print(Bernoulli(0.25))
print(UniformInt(1, 6))
print(Categorical([(1, 1.0), (2, 3.0)]))
print(Beta(2.0, 5.0))
");
    insta::assert_snapshot!(text, @r#"
    Normal(0.0, 1.0)
    Bernoulli(0.25)
    UniformInt(1, 6)
    Categorical([(1, 0.25), (2, 0.75)])
    Beta(2.0, 5.0)
    "#);
}

#[test]
fn a_small_support_prints_as_a_table() {
    let text = out("\
enum Plan { Stairs, Elevator, Roof }

model pick() -> Plan {
    let p = sample(Categorical([(Stairs, 0.5), (Elevator, 0.3), (Roof, 0.2)]))
    observe(Bernoulli(0.9), true)
    p
}
print(infer(Enumerate, pick()))
");
    insta::assert_snapshot!(text, @r#"
    точное распределение: 3 значений, log Z = -0.1054
      Stairs    0.5000  ██████████
      Elevator  0.3000  ██████
      Roof      0.2000  ████
    "#);
}

#[test]
fn a_numeric_sample_prints_as_a_summary_with_a_histogram() {
    let text = out("\
model noisy() -> Float {
    sample(Normal(0.0, 1.0))
}
print(infer(Importance(40), noisy()))
");
    insta::assert_snapshot!(text, @r#"
    выборочное распределение: n = 40, ESS = 40.0, log Z = 0.0000
      среднее -0.1447, ст. отклонение 1.2342
      квантили 5% -2.2288, 25% -1.0548, 50% -0.3669, 75% 0.7896, 95% 1.7042
      гистограмма
           -2.3590 ..    -2.1042  0.0500  ███████
           -2.1042 ..    -1.8494  0.0250  ███
           -1.8494 ..    -1.5946  0.0500  ███████
           -1.5946 ..    -1.3398  0.1000  █████████████
           -1.3398 ..    -1.0850  0.0250  ███
           -1.0850 ..    -0.8302  0.0500  ███████
           -0.8302 ..    -0.5754  0.0750  ██████████
           -0.5754 ..    -0.3206  0.1500  ████████████████████
           -0.3206 ..    -0.0658  0.1000  █████████████
           -0.0658 ..     0.1890  0.0000
            0.1890 ..     0.4438  0.0250  ███
            0.4438 ..     0.6986  0.0750  ██████████
            0.6986 ..     0.9534  0.0750  ██████████
            0.9534 ..     1.2082  0.0500  ███████
            1.2082 ..     1.4630  0.0250  ███
            1.4630 ..     1.7178  0.0750  ██████████
            1.7178 ..     1.9726  0.0000
            1.9726 ..     2.2274  0.0000
            2.2274 ..     2.4822  0.0250  ███
            2.4822 ..     2.7370  0.0250  ███
    "#);
}

/// More than twenty values that are not numbers: no moments to report, so the
/// most probable ones are listed and the rest counted.
#[test]
fn a_large_non_numeric_support_prints_its_most_probable_values() {
    let text = out("\
model wrap() -> List<Int> {
    let k = sample(UniformInt(1, 25))
    [k]
}
print(infer(Enumerate, wrap()))
");
    insta::assert_snapshot!(text, @r#"
    точное распределение: 25 значений, log Z = 0.0000
      [1]   0.0400  █
      [2]   0.0400  █
      [3]   0.0400  █
      [4]   0.0400  █
      [5]   0.0400  █
      [6]   0.0400  █
      [7]   0.0400  █
      [8]   0.0400  █
      [9]   0.0400  █
      [10]  0.0400  █
      [11]  0.0400  █
      [12]  0.0400  █
      [13]  0.0400  █
      [14]  0.0400  █
      [15]  0.0400  █
      [16]  0.0400  █
      [17]  0.0400  █
      [18]  0.0400  █
      [19]  0.0400  █
      [20]  0.0400  █
      … и ещё 5 значений
    "#);
}
