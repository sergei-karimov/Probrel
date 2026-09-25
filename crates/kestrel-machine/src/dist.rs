//! Distributions (plan-4 spec § 3, § 4): the ten built-ins, the tabular results
//! of inference, and every operation the language performs on them.
//!
//! Two invariants hold for every `Dist` that exists:
//!
//! - **parameters are valid** — they are checked once, when the constructor runs,
//!   so `sample`, `log_prob`, `mean` and `variance` cannot fail;
//! - **weights are normalized** — `Exact` holds `log p` summing to one and
//!   `Empirical` holds `log w` summing to one, with the evidence kept apart in
//!   `log_z`, so every query reads the same numbers.
//!
//! Sampling is implemented here rather than taken from a distributions crate:
//! the only randomness it consumes is `next_u64` from the generator the driver
//! passes in, so a seed reproduces a run regardless of dependency versions.

use std::cmp::Ordering;
use std::rc::Rc;

use rand_core::Rng;

use kestrel_core::ir::Program;

use crate::num::{lgamma, logsumexp, norm_inv};
use crate::value::{Value, compare_values, print_value};

/// The ten built-in distributions of § 4.9. Parameters are validated by the
/// constructors below.
#[derive(Clone, Debug)]
pub enum Builtin<'p> {
    Bernoulli(f64),
    /// Values with normalized weights, duplicates already summed, sorted.
    Categorical(Rc<[(Value<'p>, f64)]>),
    UniformInt(i64, i64),
    Binomial(i64, f64),
    Poisson(f64),
    Normal(f64, f64),
    Uniform(f64, f64),
    Beta(f64, f64),
    Gamma(f64, f64),
    Exponential(f64),
}

#[derive(Clone, Debug)]
pub enum Dist<'p> {
    Builtin(Builtin<'p>),
    /// The exact result of `Enumerate`: sorted, `Σ p = 1`, plus the evidence.
    Exact {
        table: Vec<(Value<'p>, f64)>,
        log_z: f64,
    },
    /// The result of `Forward`/`Importance`: points with normalized `log w`.
    Empirical {
        points: Vec<(Value<'p>, f64)>,
        log_z: Option<f64>,
    },
}

/// Why a distribution could not be built. The caller turns it into K0506 with
/// the span of the constructor call.
pub type BuildError = String;

fn ok_param(dist: &str, name: &str, x: f64) -> Result<(), BuildError> {
    if x.is_finite() {
        Ok(())
    } else {
        Err(format!(
            "у `{dist}` параметр `{name}` должен быть конечным числом, а не {x}"
        ))
    }
}

fn require(cond: bool, message: impl Into<BuildError>) -> Result<(), BuildError> {
    if cond { Ok(()) } else { Err(message.into()) }
}

/// The largest integer an `f64` still tells apart from its neighbour: `2^53`.
/// The counts of `Poisson` and `Binomial` are bounded by it, because every one of
/// their formulas — the mode, the pmf through `lgamma`, the outward walk — reads
/// the parameter as an `f64`, and `λ as i64` would saturate beyond `i64::MAX`.
///
/// Sampling still costs `O(√λ)` pmf terms, so a λ near the bound is slow though
/// finite; a rejection sampler for that regime belongs to a later plan.
const EXACT_INT: f64 = 9_007_199_254_740_992.0;

impl<'p> Builtin<'p> {
    pub fn bernoulli(p: f64) -> Result<Self, BuildError> {
        ok_param("Bernoulli", "p", p)?;
        require(
            (0.0..=1.0).contains(&p),
            format!("у `Bernoulli` параметр `p` должен лежать в [0, 1], а не {p}"),
        )?;
        Ok(Builtin::Bernoulli(p))
    }

    /// Normalizes the weights and sums duplicate values, as § 4.9 requires.
    pub fn categorical(items: &[(Value<'p>, f64)]) -> Result<Self, BuildError> {
        require(
            !items.is_empty(),
            "у `Categorical` таблица значений не может быть пустой",
        )?;
        for (v, w) in items {
            ok_param("Categorical", "вес", *w)?;
            require(
                *w >= 0.0,
                format!("у `Categorical` веса должны быть неотрицательными, а не {w}"),
            )?;
            // Checked per value, not only when two of them meet: a table with a
            // single function in it must be rejected too.
            require(
                v.comparable(),
                "значения `Categorical` нельзя сравнивать: функции и модели \
                 не могут быть значениями распределения",
            )?;
        }
        // Scale by the largest weight before summing: two weights near f64::MAX
        // are each valid, while their sum is not, and an overflowed total would
        // turn every probability into zero.
        let max = items.iter().map(|(_, w)| *w).fold(0.0_f64, f64::max);
        require(
            max > 0.0,
            "у `Categorical` сумма весов должна быть положительной",
        )?;
        // Aggregate equal values, then sort — both are observable through
        // `support`, `log_prob` and `table`.
        let mut aggregated: Vec<(Value<'p>, f64)> = Vec::with_capacity(items.len());
        for (v, w) in items {
            // Scaled first, so accumulating duplicates cannot overflow either.
            let scaled = *w / max;
            let mut merged = false;
            for (u, acc) in aggregated.iter_mut() {
                match compare_values(u, v) {
                    Some(Ordering::Equal) => {
                        *acc += scaled;
                        merged = true;
                        break;
                    }
                    Some(_) => {}
                    None => {
                        return Err(
                            "значения `Categorical` нельзя сравнивать: функции и модели \
                             не могут быть значениями распределения"
                                .to_string(),
                        );
                    }
                }
            }
            if !merged {
                aggregated.push((v.clone(), scaled));
            }
        }
        sort_table(&mut aggregated)?;
        let total: f64 = aggregated.iter().map(|(_, w)| *w).sum();
        let table: Vec<(Value<'p>, f64)> = aggregated
            .into_iter()
            .map(|(v, w)| (v, w / total))
            .collect();
        Ok(Builtin::Categorical(Rc::from(table)))
    }

    pub fn uniform_int(lo: i64, hi: i64) -> Result<Self, BuildError> {
        require(
            lo <= hi,
            format!("у `UniformInt` нижняя граница {lo} больше верхней {hi}"),
        )?;
        Ok(Builtin::UniformInt(lo, hi))
    }

    pub fn binomial(n: i64, p: f64) -> Result<Self, BuildError> {
        ok_param("Binomial", "p", p)?;
        require(
            n >= 0,
            format!("у `Binomial` число испытаний должно быть неотрицательным, а не {n}"),
        )?;
        require(
            (0.0..=1.0).contains(&p),
            format!("у `Binomial` параметр `p` должен лежать в [0, 1], а не {p}"),
        )?;
        require(
            (n as f64) <= EXACT_INT,
            format!(
                "у `Binomial` параметр `n` не может превышать 2^53, а не {n}: \
                 выше этой границы соседние счётчики неразличимы в `f64`"
            ),
        )?;
        Ok(Builtin::Binomial(n, p))
    }

    pub fn poisson(lambda: f64) -> Result<Self, BuildError> {
        ok_param("Poisson", "λ", lambda)?;
        require(
            lambda > 0.0,
            format!("у `Poisson` параметр `λ` должен быть положительным, а не {lambda}"),
        )?;
        require(
            lambda <= EXACT_INT,
            format!(
                "у `Poisson` параметр `λ` не может превышать 2^53, а не {lambda}: \
                 выше этой границы соседние счётчики неразличимы в `f64`"
            ),
        )?;
        Ok(Builtin::Poisson(lambda))
    }

    pub fn normal(mu: f64, sigma: f64) -> Result<Self, BuildError> {
        ok_param("Normal", "μ", mu)?;
        ok_param("Normal", "σ", sigma)?;
        require(
            sigma > 0.0,
            format!("у `Normal` параметр `σ` должен быть положительным, а не {sigma}"),
        )?;
        Ok(Builtin::Normal(mu, sigma))
    }

    pub fn uniform(a: f64, b: f64) -> Result<Self, BuildError> {
        ok_param("Uniform", "a", a)?;
        ok_param("Uniform", "b", b)?;
        require(
            a < b,
            format!("у `Uniform` нижняя граница {a} должна быть меньше верхней {b}"),
        )?;
        Ok(Builtin::Uniform(a, b))
    }

    pub fn beta(alpha: f64, beta: f64) -> Result<Self, BuildError> {
        ok_param("Beta", "α", alpha)?;
        ok_param("Beta", "β", beta)?;
        require(
            alpha > 0.0 && beta > 0.0,
            format!("у `Beta` оба параметра должны быть положительными, а не {alpha} и {beta}"),
        )?;
        Ok(Builtin::Beta(alpha, beta))
    }

    pub fn gamma(shape: f64, rate: f64) -> Result<Self, BuildError> {
        ok_param("Gamma", "k", shape)?;
        ok_param("Gamma", "rate", rate)?;
        require(
            shape > 0.0 && rate > 0.0,
            format!("у `Gamma` оба параметра должны быть положительными, а не {shape} и {rate}"),
        )?;
        Ok(Builtin::Gamma(shape, rate))
    }

    pub fn exponential(rate: f64) -> Result<Self, BuildError> {
        ok_param("Exponential", "rate", rate)?;
        require(
            rate > 0.0,
            format!("у `Exponential` параметр `rate` должен быть положительным, а не {rate}"),
        )?;
        Ok(Builtin::Exponential(rate))
    }

    /// Name used in diagnostics and by `print`.
    pub fn name(&self) -> &'static str {
        match self {
            Builtin::Bernoulli(_) => "Bernoulli",
            Builtin::Categorical(_) => "Categorical",
            Builtin::UniformInt(..) => "UniformInt",
            Builtin::Binomial(..) => "Binomial",
            Builtin::Poisson(_) => "Poisson",
            Builtin::Normal(..) => "Normal",
            Builtin::Uniform(..) => "Uniform",
            Builtin::Beta(..) => "Beta",
            Builtin::Gamma(..) => "Gamma",
            Builtin::Exponential(_) => "Exponential",
        }
    }
}

/// `a·(1−t) + b·t`, clamped to `[a, b]`: the straight `a + (b − a)·t` overflows
/// when the width does, even though both ends are finite.
///
/// A search over several million mixed-magnitude endpoint pairs found no `t` for
/// which the two rounded products leave the interval, so the clamp is not a fix
/// for an observed overshoot — it makes the bound unconditional. That matters
/// because a draw outside its own support would have density `-inf`, which no
/// amount of reasoning about rounding should be needed to rule out.
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    // `min`/`max` rather than `clamp(a, b)`: every caller has `a < b`, and an
    // ordering mistake elsewhere should not turn into a panic here.
    (a * (1.0 - t) + b * t).clamp(a.min(b), a.max(b))
}

/// `ln(b − a)` for a range whose width may overflow: halving both ends keeps the
/// subtraction finite and adds back `ln 2`.
fn log_width(a: f64, b: f64) -> f64 {
    let width = b - a;
    if width.is_finite() {
        width.ln()
    } else {
        (0.5 * b - 0.5 * a).ln() + std::f64::consts::LN_2
    }
}

/// The number of integers in `lo..=hi`, computed in i128 so the full i64 range
/// does not overflow.
fn int_span(lo: i64, hi: i64) -> u128 {
    (hi as i128 - lo as i128 + 1) as u128
}

/// Sorts a table of values, reporting values that cannot be ordered.
fn sort_table(table: &mut [(Value<'_>, f64)]) -> Result<(), BuildError> {
    let mut failure = None;
    table.sort_by(|(a, _), (b, _)| match compare_values(a, b) {
        Some(order) => order,
        None => {
            failure = Some(());
            Ordering::Equal
        }
    });
    match failure {
        None => Ok(()),
        Some(()) => Err("значения этого вида нельзя сравнивать".to_string()),
    }
}

// --- uniform randomness -------------------------------------------------

/// A uniform `f64` in `[0, 1)`, built from the top 53 bits so the result depends
/// only on the generator's stream.
fn unit(rng: &mut dyn Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

/// A uniform `f64` in `(0, 1)`, for logarithms and division.
fn unit_open(rng: &mut dyn Rng) -> f64 {
    loop {
        let u = unit(rng);
        if u > 0.0 {
            return u;
        }
    }
}

/// A uniform integer in `0..n`, without modulo bias (Lemire's rejection).
fn below(rng: &mut dyn Rng, n: u64) -> u64 {
    debug_assert!(n > 0);
    let zone = u64::MAX - u64::MAX % n;
    loop {
        let x = rng.next_u64();
        if x < zone {
            return x % n;
        }
    }
}

/// Standard normal by the polar Box–Muller method: no tables, and only
/// `next_u64` consumed.
fn std_normal(rng: &mut dyn Rng) -> f64 {
    loop {
        let u = 2.0 * unit(rng) - 1.0;
        let v = 2.0 * unit(rng) - 1.0;
        let s = u * u + v * v;
        if s > 0.0 && s < 1.0 {
            return u * (-2.0 * s.ln() / s).sqrt();
        }
    }
}

/// Inverse transform over a fixed enumeration order: the mode first, then
/// outwards in both directions. Any fixed order samples the distribution
/// exactly, and this one needs a number of terms proportional to the standard
/// deviation rather than to the mean.
///
/// `hi = None` means the support has no upper bound (`Poisson`). The walk ends
/// when both directions are exhausted or the remaining terms have underflowed,
/// which can only happen when `u` lies beyond the mass an f64 can represent.
fn sample_outward(
    u: f64,
    mode: i64,
    lo: i64,
    hi: Option<i64>,
    mut pmf: impl FnMut(i64) -> f64,
) -> i64 {
    let mut acc = pmf(mode);
    if u < acc {
        return mode;
    }
    let (mut down, mut up) = (mode - 1, mode + 1);
    let mut last = mode;
    loop {
        let mut alive = false;
        if down >= lo {
            let p = pmf(down);
            acc += p;
            last = down;
            if u < acc {
                return down;
            }
            down -= 1;
            alive |= p > 0.0;
        }
        if hi.is_none_or(|h| up <= h) {
            let p = pmf(up);
            acc += p;
            last = up;
            if u < acc {
                return up;
            }
            up += 1;
            alive |= p > 0.0;
        }
        if !alive {
            return last;
        }
    }
}

/// `Gamma(shape, 1)` by Marsaglia–Tsang, with the boost for `shape < 1`.
fn std_gamma(rng: &mut dyn Rng, shape: f64) -> f64 {
    if shape < 1.0 {
        let g = std_gamma(rng, shape + 1.0);
        return g * unit_open(rng).powf(1.0 / shape);
    }
    let d = shape - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let x = std_normal(rng);
        let v = 1.0 + c * x;
        if v <= 0.0 {
            continue;
        }
        let v = v * v * v;
        let u = unit_open(rng);
        if u.ln() < 0.5 * x * x + d - d * v + d * (v.ln()) {
            return d * v;
        }
    }
}

// --- built-in operations -------------------------------------------------

/// The numeric value of an `Int` or a `Float`; the `Num` constraint guarantees
/// nothing else reaches here.
fn numeric(v: &Value<'_>) -> f64 {
    match v {
        Value::Int(n) => *n as f64,
        Value::Float(x) => *x,
        _ => unreachable!("`Num` guarantees a numeric value"),
    }
}

/// `log(x)` that stays `-inf` instead of producing `NaN` at zero.
fn ln_or_neg_inf(x: f64) -> f64 {
    if x > 0.0 { x.ln() } else { f64::NEG_INFINITY }
}

impl<'p> Builtin<'p> {
    /// The log density (continuous) or log probability (discrete) of `v`.
    /// A value outside the support — including `±∞` — gives `-inf` (§ 4.9).
    pub fn log_prob(&self, v: &Value<'p>) -> f64 {
        if let Value::Float(x) = v {
            if !x.is_finite() {
                return f64::NEG_INFINITY;
            }
        }
        match self {
            Builtin::Bernoulli(p) => match v {
                Value::Bool(true) => ln_or_neg_inf(*p),
                Value::Bool(false) => ln_or_neg_inf(1.0 - p),
                _ => f64::NEG_INFINITY,
            },
            Builtin::Categorical(table) => match table
                .binary_search_by(|(u, _)| compare_values(u, v).unwrap_or(Ordering::Less))
            {
                Ok(i) => ln_or_neg_inf(table[i].1),
                Err(_) => f64::NEG_INFINITY,
            },
            Builtin::UniformInt(lo, hi) => match v {
                // The span is computed in i128: `UniformInt(i64::MIN, i64::MAX)`
                // is a valid distribution whose width overflows i64.
                Value::Int(k) if k >= lo && k <= hi => -((int_span(*lo, *hi) as f64).ln()),
                _ => f64::NEG_INFINITY,
            },
            Builtin::Binomial(n, p) => match v {
                Value::Int(k) if *k >= 0 && k <= n => {
                    let (k, n) = (*k as f64, *n as f64);
                    let choose = lgamma(n + 1.0) - lgamma(k + 1.0) - lgamma(n - k + 1.0);
                    // At p = 0 or 1 only one outcome has any mass; 0·ln 0 must
                    // not become NaN.
                    let hits = if k == 0.0 { 0.0 } else { k * ln_or_neg_inf(*p) };
                    let misses = if n - k == 0.0 {
                        0.0
                    } else {
                        (n - k) * ln_or_neg_inf(1.0 - p)
                    };
                    choose + hits + misses
                }
                _ => f64::NEG_INFINITY,
            },
            Builtin::Poisson(lambda) => match v {
                Value::Int(k) if *k >= 0 => {
                    let k = *k as f64;
                    k * lambda.ln() - lambda - lgamma(k + 1.0)
                }
                _ => f64::NEG_INFINITY,
            },
            Builtin::Normal(mu, sigma) => {
                let z = (numeric(v) - mu) / sigma;
                -0.5 * z * z - sigma.ln() - 0.5 * std::f64::consts::TAU.ln()
            }
            Builtin::Uniform(a, b) => {
                let x = numeric(v);
                if x >= *a && x <= *b {
                    -log_width(*a, *b)
                } else {
                    f64::NEG_INFINITY
                }
            }
            Builtin::Beta(alpha, beta) => {
                let x = numeric(v);
                if x <= 0.0 || x >= 1.0 {
                    return f64::NEG_INFINITY;
                }
                (alpha - 1.0) * x.ln() + (beta - 1.0) * (1.0 - x).ln() + lgamma(alpha + beta)
                    - lgamma(*alpha)
                    - lgamma(*beta)
            }
            Builtin::Gamma(shape, rate) => {
                let x = numeric(v);
                if x <= 0.0 {
                    return f64::NEG_INFINITY;
                }
                shape * rate.ln() + (shape - 1.0) * x.ln() - rate * x - lgamma(*shape)
            }
            Builtin::Exponential(rate) => {
                let x = numeric(v);
                if x < 0.0 {
                    f64::NEG_INFINITY
                } else {
                    rate.ln() - rate * x
                }
            }
        }
    }

    pub fn sample(&self, rng: &mut dyn Rng) -> Value<'p> {
        match self {
            Builtin::Bernoulli(p) => Value::Bool(unit(rng) < *p),
            Builtin::Categorical(table) => {
                let u = unit(rng);
                let mut acc = 0.0;
                let mut last = None;
                for (v, w) in table.iter() {
                    if *w <= 0.0 {
                        continue;
                    }
                    acc += w;
                    last = Some(v);
                    if u < acc {
                        return v.clone();
                    }
                }
                // Rounding can leave `u` just above the last boundary; the answer
                // is the last value that can actually occur, never a zero-weight
                // one.
                last.expect("a categorical has at least one positive weight")
                    .clone()
            }
            Builtin::UniformInt(lo, hi) => {
                let span = int_span(*lo, *hi);
                if span > u64::MAX as u128 {
                    // The whole i64 range: every bit pattern is in the support.
                    Value::Int(rng.next_u64() as i64)
                } else {
                    let offset = below(rng, span as u64);
                    Value::Int(lo.wrapping_add(offset as i64))
                }
            }
            Builtin::Binomial(n, p) => {
                let mode = ((*n as f64 + 1.0) * p).floor() as i64;
                Value::Int(sample_outward(
                    unit(rng),
                    mode.clamp(0, *n),
                    0,
                    Some(*n),
                    |k| self.log_prob(&Value::Int(k)).exp(),
                ))
            }
            Builtin::Poisson(lambda) => {
                if *lambda < 30.0 {
                    // Knuth: multiply uniforms until the product drops below e^-λ.
                    let limit = (-lambda).exp();
                    let mut product = unit_open(rng);
                    let mut k = 0i64;
                    while product > limit {
                        product *= unit_open(rng);
                        k += 1;
                    }
                    Value::Int(k)
                } else {
                    // Walking outwards from the mode takes O(√λ) terms instead of
                    // O(λ), and it never truncates the distribution.
                    Value::Int(sample_outward(
                        unit(rng),
                        lambda.floor() as i64,
                        0,
                        None,
                        |k| self.log_prob(&Value::Int(k)).exp(),
                    ))
                }
            }
            Builtin::Normal(mu, sigma) => Value::Float(mu + sigma * std_normal(rng)),
            // Interpolated rather than `a + (b - a) * u`: the width of a valid
            // range such as (-1.7e308, 1.7e308) overflows, while this form does
            // not.
            Builtin::Uniform(a, b) => Value::Float(lerp(*a, *b, unit(rng))),
            Builtin::Beta(alpha, beta) => {
                let x = std_gamma(rng, *alpha);
                let y = std_gamma(rng, *beta);
                Value::Float(x / (x + y))
            }
            Builtin::Gamma(shape, rate) => Value::Float(std_gamma(rng, *shape) / rate),
            Builtin::Exponential(rate) => Value::Float(-unit_open(rng).ln() / rate),
        }
    }

    /// The size of a finite support, without building it (§ 5).
    pub fn support_len(&self) -> Option<u128> {
        match self {
            Builtin::Bernoulli(_) => Some(2),
            Builtin::Categorical(table) => Some(table.len() as u128),
            Builtin::UniformInt(lo, hi) => Some(int_span(*lo, *hi)),
            Builtin::Binomial(n, _) => Some(*n as u128 + 1),
            _ => None,
        }
    }

    /// The finite support with log probabilities, sorted by value.
    pub fn support(&self) -> Option<Vec<(Value<'p>, f64)>> {
        match self {
            Builtin::Bernoulli(p) => Some(vec![
                (Value::Bool(false), ln_or_neg_inf(1.0 - p)),
                (Value::Bool(true), ln_or_neg_inf(*p)),
            ]),
            Builtin::Categorical(table) => Some(
                table
                    .iter()
                    .map(|(v, w)| (v.clone(), ln_or_neg_inf(*w)))
                    .collect(),
            ),
            Builtin::UniformInt(lo, hi) => {
                let log_p = -((int_span(*lo, *hi) as f64).ln());
                Some((*lo..=*hi).map(|k| (Value::Int(k), log_p)).collect())
            }
            Builtin::Binomial(n, _) => Some(
                (0..=*n)
                    .map(|k| (Value::Int(k), self.log_prob(&Value::Int(k))))
                    .collect(),
            ),
            _ => None,
        }
    }

    pub fn mean(&self) -> f64 {
        match self {
            Builtin::Bernoulli(p) => *p,
            Builtin::Categorical(table) => table.iter().map(|(v, w)| numeric(v) * w).sum(),
            Builtin::UniformInt(lo, hi) => (*lo as f64 + *hi as f64) / 2.0,
            Builtin::Binomial(n, p) => *n as f64 * p,
            Builtin::Poisson(lambda) => *lambda,
            Builtin::Normal(mu, _) => *mu,
            // Halved before adding, so a valid but huge range does not overflow.
            Builtin::Uniform(a, b) => 0.5 * a + 0.5 * b,
            Builtin::Beta(alpha, beta) => alpha / (alpha + beta),
            Builtin::Gamma(shape, rate) => shape / rate,
            Builtin::Exponential(rate) => 1.0 / rate,
        }
    }

    pub fn variance(&self) -> f64 {
        match self {
            Builtin::Bernoulli(p) => p * (1.0 - p),
            Builtin::Categorical(table) => {
                let mean = self.mean();
                table
                    .iter()
                    .map(|(v, w)| {
                        let d = numeric(v) - mean;
                        d * d * w
                    })
                    .sum()
            }
            Builtin::UniformInt(lo, hi) => {
                let n = int_span(*lo, *hi) as f64;
                (n * n - 1.0) / 12.0
            }
            Builtin::Binomial(n, p) => *n as f64 * p * (1.0 - p),
            Builtin::Poisson(lambda) => *lambda,
            Builtin::Normal(_, sigma) => sigma * sigma,
            Builtin::Uniform(a, b) => {
                // The variance of an extremely wide range is genuinely beyond f64
                // (about 1e617 for the full range), so `inf` is the honest answer.
                let half = 0.5 * b - 0.5 * a;
                half * half / 3.0
            }
            Builtin::Beta(alpha, beta) => {
                let s = alpha + beta;
                alpha * beta / (s * s * (s + 1.0))
            }
            Builtin::Gamma(shape, rate) => shape / (rate * rate),
            Builtin::Exponential(rate) => 1.0 / (rate * rate),
        }
    }

    /// `None` for `Beta` and `Gamma`, whose inverse CDFs are not implemented in
    /// v0.1 (§ 6).
    pub fn quantile(&self, q: f64) -> Option<f64> {
        debug_assert!((0.0..=1.0).contains(&q));
        Some(match self {
            Builtin::Bernoulli(p) => {
                if q <= 1.0 - p {
                    0.0
                } else {
                    1.0
                }
            }
            Builtin::Categorical(_) | Builtin::UniformInt(..) | Builtin::Binomial(..) => {
                let support = self.support().expect("finite support");
                discrete_quantile(&support, q)
            }
            Builtin::Poisson(lambda) => {
                if q >= 1.0 {
                    return Some(f64::INFINITY);
                }
                let mut acc = 0.0;
                let mut k = 0i64;
                let guard = (lambda + 40.0 * lambda.sqrt() + 100.0) as i64;
                loop {
                    acc += self.log_prob(&Value::Int(k)).exp();
                    if acc >= q || k > guard {
                        return Some(k as f64);
                    }
                    k += 1;
                }
            }
            Builtin::Normal(mu, sigma) => mu + sigma * norm_inv(q),
            Builtin::Uniform(a, b) => lerp(*a, *b, q),
            Builtin::Exponential(rate) => {
                if q >= 1.0 {
                    f64::INFINITY
                } else {
                    -(1.0 - q).ln() / rate
                }
            }
            Builtin::Beta(..) | Builtin::Gamma(..) => return None,
        })
    }
}

/// The smallest value of a sorted support whose cumulative probability reaches
/// `q`; `q = 0` gives the lower bound and `q = 1` the upper one.
fn discrete_quantile(support: &[(Value<'_>, f64)], q: f64) -> f64 {
    let mut acc = 0.0;
    let mut last = None;
    for (v, log_p) in support {
        let p = log_p.exp();
        // A zero-probability entry is not an answer: at q = 0 the quantile is the
        // smallest value that can actually occur.
        if p <= 0.0 {
            continue;
        }
        acc += p;
        last = Some(v);
        if acc >= q {
            return numeric(v);
        }
    }
    numeric(last.expect("a distribution has at least one possible value"))
}

// --- tabular results -----------------------------------------------------

impl<'p> Dist<'p> {
    /// The exact result of `Enumerate`: aggregates equal values, sorts them and
    /// normalizes, keeping the evidence in `log_z`.
    pub fn exact(points: Vec<(Value<'p>, f64)>) -> Result<Self, BuildError> {
        check_weights(&points)?;
        let mut table = aggregate(points)?;
        let log_z = logsumexp(&table.iter().map(|(_, w)| *w).collect::<Vec<_>>());
        require(
            log_z > f64::NEG_INFINITY,
            "все выполнения получили нулевой вес",
        )?;
        for (_, w) in table.iter_mut() {
            *w -= log_z;
        }
        Ok(Dist::Exact { table, log_z })
    }

    /// The result of a sampling strategy: keeps the points in sampling order and
    /// normalizes their weights; `log_z` is the evidence, when the strategy has
    /// one.
    pub fn empirical(
        points: Vec<(Value<'p>, f64)>,
        log_z: Option<f64>,
    ) -> Result<Self, BuildError> {
        check_weights(&points)?;
        let total = logsumexp(&points.iter().map(|(_, w)| *w).collect::<Vec<_>>());
        require(
            total > f64::NEG_INFINITY,
            "все выполнения получили нулевой вес",
        )?;
        let points = points
            .into_iter()
            .map(|(v, w)| (v, w - total))
            .collect::<Vec<_>>();
        Ok(Dist::Empirical { points, log_z })
    }

    /// The distribution's own name, for diagnostics that must identify it —
    /// K0507 names the distribution whose support could not be enumerated (§ 8).
    pub fn name(&self) -> &'static str {
        match self {
            Dist::Builtin(b) => b.name(),
            Dist::Exact { .. } => "точное",
            Dist::Empirical { .. } => "выборочное",
        }
    }

    /// How the distribution is named in diagnostics (§ 8), in the genitive case
    /// the K0510 message needs: «не определён для встроенного распределения».
    pub fn kind(&self) -> &'static str {
        match self {
            Dist::Builtin(_) => "встроенного",
            Dist::Exact { .. } => "точного",
            Dist::Empirical { .. } => "выборочного",
        }
    }

    pub fn log_prob(&self, v: &Value<'p>) -> f64 {
        match self {
            Dist::Builtin(b) => b.log_prob(v),
            Dist::Exact { table, .. } => {
                match table
                    .binary_search_by(|(u, _)| compare_values(u, v).unwrap_or(Ordering::Less))
                {
                    Ok(i) => table[i].1,
                    Err(_) => f64::NEG_INFINITY,
                }
            }
            Dist::Empirical { points, .. } => {
                let equal: Vec<f64> = points
                    .iter()
                    .filter(|(u, _)| compare_values(u, v) == Some(Ordering::Equal))
                    .map(|(_, w)| *w)
                    .collect();
                logsumexp(&equal)
            }
        }
    }

    pub fn sample(&self, rng: &mut dyn Rng) -> Value<'p> {
        match self {
            Dist::Builtin(b) => b.sample(rng),
            Dist::Exact { table, .. } => pick(table, rng),
            Dist::Empirical { points, .. } => pick(points, rng),
        }
    }

    pub fn support_len(&self) -> Option<u128> {
        match self {
            Dist::Builtin(b) => b.support_len(),
            Dist::Exact { table, .. } => Some(table.len() as u128),
            Dist::Empirical { .. } => None,
        }
    }

    pub fn support(&self) -> Option<Vec<(Value<'p>, f64)>> {
        match self {
            Dist::Builtin(b) => b.support(),
            Dist::Exact { table, .. } => Some(table.clone()),
            Dist::Empirical { .. } => None,
        }
    }

    pub fn mean(&self) -> f64 {
        match self {
            Dist::Builtin(b) => b.mean(),
            Dist::Exact { table, .. } => weighted_mean(table),
            Dist::Empirical { points, .. } => weighted_mean(points),
        }
    }

    pub fn variance(&self) -> f64 {
        match self {
            Dist::Builtin(b) => b.variance(),
            Dist::Exact { table, .. } => weighted_variance(table),
            Dist::Empirical { points, .. } => weighted_variance(points),
        }
    }

    /// `None` where v0.1 has no algorithm (`Beta`, `Gamma`) — the caller reports
    /// K0510 (§ 6).
    pub fn quantile(&self, q: f64) -> Option<f64> {
        match self {
            Dist::Builtin(b) => b.quantile(q),
            Dist::Exact { table, .. } => Some(weighted_quantile(table, q)),
            Dist::Empirical { points, .. } => Some(weighted_quantile(points, q)),
        }
    }

    /// `None` for a built-in distribution and for `Forward`, which has no
    /// evidence to report (§ 6).
    pub fn log_evidence(&self) -> Option<f64> {
        match self {
            Dist::Builtin(_) => None,
            Dist::Exact { log_z, .. } => Some(*log_z),
            Dist::Empirical { log_z, .. } => *log_z,
        }
    }

    /// The effective sample size, `1 / Σ w²` over normalized weights.
    pub fn ess(&self) -> Option<f64> {
        match self {
            Dist::Empirical { points, .. } => {
                let sum_sq: f64 = points.iter().map(|(_, w)| (2.0 * w).exp()).sum();
                Some(1.0 / sum_sq)
            }
            _ => None,
        }
    }

    /// Value–probability pairs with equal values aggregated, sorted by value.
    /// `None` where there is no finite support (§ 6).
    pub fn table(&self) -> Option<Result<Vec<(Value<'p>, f64)>, BuildError>> {
        let log_table = match self {
            Dist::Builtin(b) => b.support()?,
            Dist::Exact { table, .. } => table.clone(),
            Dist::Empirical { points, .. } => match aggregate(points.clone()) {
                Ok(table) => table,
                Err(e) => return Some(Err(e)),
            },
        };
        Some(Ok(log_table
            .into_iter()
            .map(|(v, log_p)| (v, log_p.exp()))
            .collect()))
    }

    /// The weighted points of a sampling strategy, in sampling order; on `Exact`
    /// this is the table (§ 4.11).
    pub fn samples(&self) -> Option<Vec<(Value<'p>, f64)>> {
        match self {
            Dist::Builtin(_) => None,
            Dist::Exact { table, .. } => Some(
                table
                    .iter()
                    .map(|(v, log_p)| (v.clone(), log_p.exp()))
                    .collect(),
            ),
            Dist::Empirical { points, .. } => Some(
                points
                    .iter()
                    .map(|(v, log_w)| (v.clone(), log_w.exp()))
                    .collect(),
            ),
        }
    }
}

/// Every tabular distribution is built from weights that must be usable: a
/// `NaN` or `+∞` weight would poison normalization, an empty table has no
/// distribution, and a value that cannot be compared cannot be aggregated or
/// looked up. `-∞` is fine — it is a point with zero weight.
fn check_weights(points: &[(Value<'_>, f64)]) -> Result<(), BuildError> {
    require(!points.is_empty(), "распределение не может быть пустым")?;
    for (v, w) in points {
        require(
            !w.is_nan() && *w < f64::INFINITY,
            format!("вес выполнения должен быть числом или `-inf`, а не {w}"),
        )?;
        require(
            v.comparable(),
            "значения этого вида нельзя сравнивать: функция или модель не может \
             быть значением распределения",
        )?;
    }
    Ok(())
}

/// Sums the weights of equal values in log space and sorts the result.
fn aggregate<'p>(points: Vec<(Value<'p>, f64)>) -> Result<Vec<(Value<'p>, f64)>, BuildError> {
    let mut table: Vec<(Value<'p>, Vec<f64>)> = Vec::new();
    for (v, w) in points {
        // Checked per value: a single non-comparable result would otherwise pass
        // through, since nothing would be compared against it.
        require(
            v.comparable(),
            "значения этого вида нельзя сравнивать: функция или модель не может \
             быть значением распределения",
        )?;
        let mut merged = false;
        for (u, ws) in table.iter_mut() {
            match compare_values(u, &v) {
                Some(Ordering::Equal) => {
                    ws.push(w);
                    merged = true;
                    break;
                }
                Some(_) => {}
                None => return Err("значения этого вида нельзя сравнивать".to_string()),
            }
        }
        if !merged {
            table.push((v, vec![w]));
        }
    }
    let mut table: Vec<(Value<'p>, f64)> = table
        .into_iter()
        .map(|(v, ws)| (v, logsumexp(&ws)))
        .collect();
    sort_table(&mut table)?;
    Ok(table)
}

/// Categorical choice over log weights.
fn pick<'p>(points: &[(Value<'p>, f64)], rng: &mut dyn Rng) -> Value<'p> {
    let u = unit(rng);
    let mut acc = 0.0;
    let mut last = None;
    for (v, log_w) in points {
        let w = log_w.exp();
        if w <= 0.0 {
            continue;
        }
        acc += w;
        last = Some(v);
        if u < acc {
            return v.clone();
        }
    }
    // As above: rounding may leave `u` beyond the last boundary, and the fallback
    // must still be a value with mass.
    last.expect("a distribution has at least one possible value")
        .clone()
}

/// Compensated (Kahan–Babuška) summation: a weighted mean over a few dozen
/// terms otherwise drifts by several ulp, which is visible in printed output.
fn compensated_sum(terms: impl Iterator<Item = f64>) -> f64 {
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for term in terms {
        let next = sum + term;
        compensation += if sum.abs() >= term.abs() {
            (sum - next) + term
        } else {
            (term - next) + sum
        };
        sum = next;
    }
    sum + compensation
}

fn weighted_mean(points: &[(Value<'_>, f64)]) -> f64 {
    compensated_sum(points.iter().map(|(v, log_w)| numeric(v) * log_w.exp()))
}

fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
    let mean = weighted_mean(points);
    compensated_sum(points.iter().map(|(v, log_w)| {
        let d = numeric(v) - mean;
        d * d * log_w.exp()
    }))
}

/// The generalized inverse CDF over weighted points: the smallest value whose
/// cumulative weight reaches `q` (§ 6).
fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
    let mut sorted: Vec<(f64, f64)> = points
        .iter()
        .map(|(v, log_w)| (numeric(v), log_w.exp()))
        .collect();
    sorted.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    let mut acc = 0.0;
    let mut last = f64::NAN;
    for (x, w) in &sorted {
        // Points with zero weight cannot be the answer, not even at q = 0.
        if *w <= 0.0 {
            continue;
        }
        acc += w;
        last = *x;
        if acc >= q {
            return *x;
        }
    }
    last
}

// --- printing ------------------------------------------------------------

/// How a distribution is printed (plan-4 spec § 7): a built-in shows its
/// constructor, a small support shows a table with bars, and anything larger
/// shows a summary — moments, quantiles and a histogram for numeric values, or
/// the most probable values otherwise.
///
/// Every branch is deterministic, so golden tests are stable.
pub fn print_dist(d: &Dist<'_>, program: &Program) -> String {
    const MAX_ROWS: usize = 20;
    match d {
        Dist::Builtin(b) => print_builtin(b, program),
        _ => {
            let table = match d.table() {
                Some(Ok(table)) => Some(table),
                // A table needs comparable values; without one fall back to the
                // summary, which does not aggregate.
                _ => None,
            };
            let header = header_line(d);
            match table {
                Some(table) if table.len() <= MAX_ROWS => {
                    let mut out = header;
                    out.push('\n');
                    out.push_str(&print_table(&table, program));
                    out
                }
                _ => {
                    let mut out = header;
                    out.push('\n');
                    out.push_str(&print_summary(d, program, MAX_ROWS));
                    out
                }
            }
        }
    }
}

fn print_builtin(b: &Builtin<'_>, program: &Program) -> String {
    let args = match b {
        Builtin::Bernoulli(p) => format!("{p:?}"),
        Builtin::Categorical(table) => table
            .iter()
            .map(|(v, w)| format!("({}, {w:?})", print_value(v, program)))
            .collect::<Vec<_>>()
            .join(", "),
        Builtin::UniformInt(lo, hi) => format!("{lo}, {hi}"),
        Builtin::Binomial(n, p) => format!("{n}, {p:?}"),
        Builtin::Poisson(lambda) => format!("{lambda:?}"),
        Builtin::Normal(mu, sigma) => format!("{mu:?}, {sigma:?}"),
        Builtin::Uniform(a, b) => format!("{a:?}, {b:?}"),
        Builtin::Beta(alpha, beta) => format!("{alpha:?}, {beta:?}"),
        Builtin::Gamma(shape, rate) => format!("{shape:?}, {rate:?}"),
        Builtin::Exponential(rate) => format!("{rate:?}"),
    };
    match b {
        // A categorical prints as the list it was built from.
        Builtin::Categorical(_) => format!("Categorical([{args}])"),
        _ => format!("{}({args})", b.name()),
    }
}

fn header_line(d: &Dist<'_>) -> String {
    let mut header = match d {
        Dist::Exact { table, .. } => format!("точное распределение: {} значений", table.len()),
        Dist::Empirical { points, .. } => {
            let mut text = format!("выборочное распределение: n = {}", points.len());
            if let Some(ess) = d.ess() {
                text.push_str(&format!(", ESS = {:.1}", ess));
            }
            text
        }
        Dist::Builtin(_) => unreachable!("handled by `print_dist`"),
    };
    if let Some(log_z) = d.log_evidence() {
        header.push_str(&format!(", log Z = {log_z:.4}"));
    }
    header
}

/// `значение | вероятность | полоса`, twenty blocks wide at probability one.
fn print_table(table: &[(Value<'_>, f64)], program: &Program) -> String {
    let labels: Vec<String> = table.iter().map(|(v, _)| print_value(v, program)).collect();
    let width = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let mut out = String::new();
    for (label, (_, p)) in labels.iter().zip(table) {
        let pad = " ".repeat(width - label.chars().count());
        let blocks = (p * 20.0).round() as usize;
        // Trimmed, so a row without a bar leaves no trailing whitespace in
        // golden files.
        let row = format!("  {label}{pad}  {p:.4}  {}", "█".repeat(blocks));
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> String {
    let points = match d {
        Dist::Exact { table, .. } => table.clone(),
        Dist::Empirical { points, .. } => points.clone(),
        Dist::Builtin(_) => unreachable!("handled by `print_dist`"),
    };
    let numeric_values = points
        .iter()
        .all(|(v, _)| matches!(v, Value::Int(_) | Value::Float(_)));
    let mut out = String::new();
    if !numeric_values {
        // Without numbers there are no moments: show the most probable values.
        let table = match d.table() {
            Some(Ok(mut table)) => {
                table.sort_by(|(va, pa), (vb, pb)| {
                    pb.total_cmp(pa)
                        .then_with(|| compare_values(va, vb).unwrap_or(Ordering::Equal))
                });
                table
            }
            _ => points
                .iter()
                .map(|(v, log_w)| (v.clone(), log_w.exp()))
                .collect(),
        };
        let shown = table.len().min(max_rows);
        out.push_str(&print_table(&table[..shown], program));
        if table.len() > shown {
            out.push_str(&format!("  … и ещё {} значений\n", table.len() - shown));
        }
        return out;
    }
    let sd = d.variance().max(0.0).sqrt();
    out.push_str(&format!(
        "  среднее {:.4}, ст. отклонение {sd:.4}\n",
        d.mean()
    ));
    let quantiles = [0.05, 0.25, 0.5, 0.75, 0.95];
    let text: Vec<String> = quantiles
        .iter()
        .map(|q| {
            let value = d.quantile(*q).expect("a numeric table has quantiles");
            format!("{:.0}% {value:.4}", q * 100.0)
        })
        .collect();
    out.push_str(&format!("  квантили {}\n", text.join(", ")));
    out.push_str(&histogram(&points, 20));
    out
}

/// Twenty equal bins between the smallest and the largest value, with the
/// weights inside each bin added up.
fn histogram(points: &[(Value<'_>, f64)], bins: usize) -> String {
    let xs: Vec<(f64, f64)> = points
        .iter()
        .map(|(v, log_w)| (numeric(v), log_w.exp()))
        .collect();
    let lo = xs.iter().map(|(x, _)| *x).fold(f64::INFINITY, f64::min);
    let hi = xs.iter().map(|(x, _)| *x).fold(f64::NEG_INFINITY, f64::max);
    let mut out = String::from("  гистограмма\n");
    if !(lo.is_finite() && hi.is_finite()) {
        return out;
    }
    // The edges are interpolated rather than stepped: `lo + step * i` overflows
    // for a span as wide as f64, where the width itself is `inf`.
    let edges: Vec<f64> = (0..=bins)
        .map(|i| lerp(lo, hi, i as f64 / bins as f64))
        .collect();
    let mut mass = vec![0.0; bins];
    for (x, w) in &xs {
        // The bin is decided by the numbers that get printed — how many interior
        // edges the point is past — so a point exactly on a boundary can never be
        // counted in one bin and shown in another.
        let slot = if hi > lo {
            edges[1..bins].partition_point(|edge| *edge <= *x)
        } else {
            0
        };
        mass[slot] += w;
    }
    let peak = mass.iter().copied().fold(0.0_f64, f64::max);
    // Every bin is printed, including the empty ones: skipping them would leave
    // an invisible gap and misrepresent the shape.
    for (i, m) in mass.iter().enumerate() {
        let (from, to) = (edges[i], edges[i + 1]);
        let blocks = if peak > 0.0 {
            (m / peak * 20.0).round() as usize
        } else {
            0
        };
        let row = format!(
            "    {from:>10.4} .. {to:>10.4}  {m:.4}  {}",
            "█".repeat(blocks)
        );
        out.push_str(row.trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use rand_chacha::ChaCha20Rng;
    use rand_core::SeedableRng;

    use super::*;

    fn rng() -> ChaCha20Rng {
        ChaCha20Rng::from_seed([7; 32])
    }

    fn int(n: i64) -> Value<'static> {
        Value::Int(n)
    }

    fn float(x: f64) -> Value<'static> {
        Value::Float(x)
    }

    fn close(got: f64, want: f64, tol: f64, what: &str) {
        assert!((got - want).abs() <= tol, "{what}: got {got}, want {want}");
    }

    /// Densities and probabilities against values derived from the closed forms
    /// by hand, not from this code.
    #[test]
    fn log_prob_matches_closed_forms() {
        let cases: Vec<(Builtin<'static>, Value<'static>, f64)> = vec![
            (Builtin::bernoulli(0.25).unwrap(), Value::Bool(true), 0.25),
            (Builtin::bernoulli(0.25).unwrap(), Value::Bool(false), 0.75),
            (Builtin::uniform_int(1, 4).unwrap(), int(3), 0.25),
            (Builtin::binomial(5, 0.5).unwrap(), int(2), 0.3125),
            (Builtin::poisson(2.0).unwrap(), int(3), 0.1804470443154836),
            (
                Builtin::normal(0.0, 1.0).unwrap(),
                float(0.0),
                0.3989422804014327,
            ),
            (Builtin::uniform(0.0, 4.0).unwrap(), float(1.0), 0.25),
            (Builtin::beta(2.0, 3.0).unwrap(), float(0.5), 1.5),
            (
                Builtin::gamma(2.0, 1.0).unwrap(),
                float(1.0),
                0.36787944117144233,
            ),
            (
                Builtin::exponential(2.0).unwrap(),
                float(0.5),
                0.7357588823428847,
            ),
        ];
        for (d, v, density) in cases {
            close(
                d.log_prob(&v).exp(),
                density,
                1e-12,
                &format!("{} at {v:?}", d.name()),
            );
        }
    }

    /// Everything outside the support is `-inf`, and `±∞` counts as outside
    /// rather than as an error (§ 4.9).
    #[test]
    fn outside_the_support_is_neg_inf() {
        let cases: Vec<(Builtin<'static>, Value<'static>)> = vec![
            (Builtin::uniform_int(1, 4).unwrap(), int(5)),
            (Builtin::binomial(5, 0.5).unwrap(), int(6)),
            (Builtin::binomial(5, 0.5).unwrap(), int(-1)),
            (Builtin::poisson(2.0).unwrap(), int(-1)),
            (Builtin::uniform(0.0, 1.0).unwrap(), float(2.0)),
            (Builtin::beta(2.0, 3.0).unwrap(), float(0.0)),
            (Builtin::beta(2.0, 3.0).unwrap(), float(1.0)),
            (Builtin::gamma(2.0, 1.0).unwrap(), float(0.0)),
            (Builtin::exponential(1.0).unwrap(), float(-0.5)),
            (Builtin::normal(0.0, 1.0).unwrap(), float(f64::INFINITY)),
            (Builtin::gamma(2.0, 1.0).unwrap(), float(f64::INFINITY)),
            (Builtin::normal(0.0, 1.0).unwrap(), float(f64::NEG_INFINITY)),
        ];
        for (d, v) in cases {
            assert_eq!(
                d.log_prob(&v),
                f64::NEG_INFINITY,
                "{} at {v:?} must be outside the support",
                d.name()
            );
        }
        // A degenerate Bernoulli keeps its impossible outcome at -inf, not NaN.
        assert_eq!(
            Builtin::bernoulli(1.0)
                .unwrap()
                .log_prob(&Value::Bool(false)),
            f64::NEG_INFINITY
        );
        assert_eq!(Builtin::binomial(3, 0.0).unwrap().log_prob(&int(0)), 0.0);
        assert_eq!(
            Builtin::binomial(3, 0.0).unwrap().log_prob(&int(1)),
            f64::NEG_INFINITY
        );
    }

    #[test]
    fn moments_match_the_closed_forms() {
        let cases: Vec<(Builtin<'static>, f64, f64)> = vec![
            (Builtin::bernoulli(0.25).unwrap(), 0.25, 0.1875),
            (Builtin::uniform_int(1, 4).unwrap(), 2.5, 15.0 / 12.0),
            (Builtin::binomial(10, 0.3).unwrap(), 3.0, 2.1),
            (Builtin::poisson(2.5).unwrap(), 2.5, 2.5),
            (Builtin::normal(1.0, 2.0).unwrap(), 1.0, 4.0),
            (Builtin::uniform(0.0, 3.0).unwrap(), 1.5, 0.75),
            (Builtin::beta(2.0, 3.0).unwrap(), 0.4, 0.04),
            (Builtin::gamma(3.0, 2.0).unwrap(), 1.5, 0.75),
            (Builtin::exponential(4.0).unwrap(), 0.25, 0.0625),
        ];
        for (d, mean, variance) in cases {
            close(d.mean(), mean, 1e-12, &format!("{} mean", d.name()));
            close(
                d.variance(),
                variance,
                1e-12,
                &format!("{} variance", d.name()),
            );
        }
    }

    #[test]
    fn support_is_finite_only_where_it_should_be() {
        let finite: Vec<(Builtin<'static>, u128)> = vec![
            (Builtin::bernoulli(0.5).unwrap(), 2),
            (Builtin::uniform_int(-2, 2).unwrap(), 5),
            (Builtin::binomial(4, 0.5).unwrap(), 5),
        ];
        for (d, len) in finite {
            assert_eq!(d.support_len(), Some(len), "{}", d.name());
            assert_eq!(d.support().expect("finite").len() as u128, len);
        }
        for d in [
            Builtin::poisson(1.0).unwrap(),
            Builtin::normal(0.0, 1.0).unwrap(),
            Builtin::uniform(0.0, 1.0).unwrap(),
            Builtin::beta(1.0, 1.0).unwrap(),
            Builtin::gamma(1.0, 1.0).unwrap(),
            Builtin::exponential(1.0).unwrap(),
        ] {
            assert_eq!(d.support_len(), None, "{}", d.name());
            assert!(d.support().is_none(), "{}", d.name());
        }
        // A huge finite support reports its size without being built.
        let huge = Builtin::uniform_int(0, 1_000_000_000_000).unwrap();
        assert_eq!(huge.support_len(), Some(1_000_000_000_001));
        // The probabilities of a finite support sum to one.
        let sum: f64 = Builtin::binomial(6, 0.3)
            .unwrap()
            .support()
            .unwrap()
            .iter()
            .map(|(_, log_p)| log_p.exp())
            .sum();
        close(sum, 1.0, 1e-12, "binomial support sums to one");
    }

    #[test]
    fn categorical_normalizes_aggregates_and_sorts() {
        let items = vec![
            (int(3), 1.0),
            (int(1), 2.0),
            (int(3), 3.0), // same value twice: § 4.9 says the weights add up
        ];
        let d = Builtin::categorical(&items).unwrap();
        let support = d.support().unwrap();
        let values: Vec<i64> = support
            .iter()
            .map(|(v, _)| match v {
                Value::Int(n) => *n,
                _ => panic!("ints only"),
            })
            .collect();
        assert_eq!(values, vec![1, 3], "sorted, duplicates merged");
        close(d.log_prob(&int(1)).exp(), 2.0 / 6.0, 1e-12, "p(1)");
        close(d.log_prob(&int(3)).exp(), 4.0 / 6.0, 1e-12, "p(3)");
        assert_eq!(d.log_prob(&int(2)), f64::NEG_INFINITY);
        close(d.mean(), (2.0 + 12.0) / 6.0, 1e-12, "mean");
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        assert!(Builtin::bernoulli(1.5).is_err());
        assert!(Builtin::bernoulli(f64::NAN).is_err());
        assert!(Builtin::bernoulli(f64::INFINITY).is_err());
        assert!(Builtin::normal(0.0, 0.0).is_err());
        assert!(Builtin::normal(f64::INFINITY, 1.0).is_err());
        assert!(Builtin::uniform(1.0, 1.0).is_err());
        assert!(Builtin::beta(0.0, 1.0).is_err());
        assert!(Builtin::gamma(1.0, -1.0).is_err());
        assert!(Builtin::exponential(0.0).is_err());
        assert!(Builtin::poisson(0.0).is_err());
        assert!(Builtin::binomial(-1, 0.5).is_err());
        assert!(Builtin::uniform_int(3, 2).is_err());
        assert!(Builtin::categorical(&[]).is_err());
        assert!(Builtin::categorical(&[(int(1), -1.0)]).is_err());
        assert!(Builtin::categorical(&[(int(1), 0.0)]).is_err());
        // Functions cannot be values of a distribution.
        let f: Value<'static> = Value::Builtin(kestrel_core::ir::PrimOp::Len);
        assert!(Builtin::categorical(&[(f, 1.0)]).is_err());
        // Nor can a function hidden inside one: a table of a single entry never
        // compares anything, so the check has to look all the way down.
        let hidden: Value<'static> = Value::Tuple(Rc::new([
            int(1),
            Value::Builtin(kestrel_core::ir::PrimOp::Len),
        ]));
        assert!(Builtin::categorical(&[(hidden.clone(), 1.0)]).is_err());
        assert!(Dist::exact(vec![(hidden.clone(), 1.0)]).is_err());
        assert!(Dist::empirical(vec![(hidden, 0.0)], None).is_err());
        // Counts beyond 2^53 are not representable in the arithmetic every
        // formula of these two distributions uses.
        assert!(Builtin::poisson(1e300).is_err());
        assert!(Builtin::poisson(EXACT_INT).is_ok());
        assert!(Builtin::binomial(i64::MAX, 0.5).is_err());
        assert!(Builtin::binomial(EXACT_INT as i64, 0.5).is_ok());
    }

    /// A sample spread over a range as wide as f64: the histogram must still
    /// print finite bounds and place every point in a bin.
    #[test]
    fn a_histogram_survives_a_range_as_wide_as_f64() {
        // Three equal weights, so the bins must add up to one.
        let w = -(3.0_f64).ln();
        let points = vec![(float(-1.7e308), w), (float(0.0), w), (float(1.7e308), w)];
        let text = histogram(&points, 20);
        assert!(
            !text.contains("inf") && !text.contains("NaN"),
            "the histogram is not finite:\n{text}"
        );
        // Each row's weight is its fourth field; all of it is accounted for, to
        // the four decimals the rows are printed with.
        let mass: f64 = text
            .lines()
            .filter_map(|line| line.split_whitespace().nth(3))
            .filter_map(|field| field.parse::<f64>().ok())
            .sum();
        assert!(
            (mass - 1.0).abs() < 1e-3,
            "the bins hold {mass} of the weight:\n{text}"
        );
    }

    /// Sampling is checked statistically: the mean of many draws must land near
    /// the closed-form mean, and every draw must be inside the support.
    #[test]
    fn sampling_follows_the_distribution() {
        // No tolerance column: the tolerance is what the distribution's own
        // variance implies for the mean of `n` draws, four standard errors, so a
        // sampler with the wrong spread cannot hide behind a round number.
        let cases: Vec<(Builtin<'static>, f64)> = vec![
            (Builtin::bernoulli(0.3).unwrap(), 0.3),
            (Builtin::uniform_int(1, 6).unwrap(), 3.5),
            (Builtin::binomial(10, 0.4).unwrap(), 4.0),
            (Builtin::poisson(3.0).unwrap(), 3.0),
            (Builtin::poisson(40.0).unwrap(), 40.0),
            (Builtin::normal(2.0, 1.0).unwrap(), 2.0),
            (Builtin::uniform(0.0, 1.0).unwrap(), 0.5),
            (Builtin::beta(2.0, 3.0).unwrap(), 0.4),
            (Builtin::gamma(2.0, 1.0).unwrap(), 2.0),
            (Builtin::gamma(0.5, 2.0).unwrap(), 0.25),
            (Builtin::exponential(2.0).unwrap(), 0.5),
        ];
        let n = 20_000;
        for (d, mean) in cases {
            let tol = 4.0 * (d.variance() / n as f64).sqrt();
            let mut rng = rng();
            let mut sum = 0.0;
            for _ in 0..n {
                let v = d.sample(&mut rng);
                assert!(
                    d.log_prob(&v) > f64::NEG_INFINITY,
                    "{} produced {v:?} outside its own support",
                    d.name()
                );
                sum += match v {
                    Value::Bool(b) => b as i64 as f64,
                    Value::Int(k) => k as f64,
                    Value::Float(x) => x,
                    other => panic!("unexpected {other:?}"),
                };
            }
            close(
                sum / n as f64,
                mean,
                tol,
                &format!("{} sample mean", d.name()),
            );
        }
    }

    #[test]
    fn quantiles_match_the_closed_forms_and_the_edges() {
        let normal = Builtin::normal(1.0, 2.0).unwrap();
        close(normal.quantile(0.5).unwrap(), 1.0, 1e-12, "normal median");
        close(
            normal.quantile(0.975).unwrap(),
            1.0 + 2.0 * 1.959963984540054,
            1e-9,
            "normal 97.5%",
        );
        assert_eq!(normal.quantile(0.0), Some(f64::NEG_INFINITY));
        assert_eq!(normal.quantile(1.0), Some(f64::INFINITY));

        let uniform = Builtin::uniform(2.0, 6.0).unwrap();
        close(uniform.quantile(0.25).unwrap(), 3.0, 1e-12, "uniform 25%");
        assert_eq!(uniform.quantile(0.0), Some(2.0));
        assert_eq!(uniform.quantile(1.0), Some(6.0));

        let exponential = Builtin::exponential(2.0).unwrap();
        close(
            exponential.quantile(0.5).unwrap(),
            std::f64::consts::LN_2 / 2.0,
            1e-12,
            "exponential median",
        );
        assert_eq!(exponential.quantile(0.0), Some(0.0));
        assert_eq!(exponential.quantile(1.0), Some(f64::INFINITY));

        let poisson = Builtin::poisson(2.0).unwrap();
        // P(X ≤ 2) = 0.6767, so the 60% quantile is 2 and the 70% quantile is 3.
        assert_eq!(poisson.quantile(0.6), Some(2.0));
        assert_eq!(poisson.quantile(0.7), Some(3.0));
        assert_eq!(poisson.quantile(0.0), Some(0.0));
        assert_eq!(poisson.quantile(1.0), Some(f64::INFINITY));

        let die = Builtin::uniform_int(1, 6).unwrap();
        assert_eq!(die.quantile(0.0), Some(1.0));
        assert_eq!(die.quantile(0.5), Some(3.0));
        assert_eq!(die.quantile(1.0), Some(6.0));

        let coin = Builtin::bernoulli(0.25).unwrap();
        assert_eq!(coin.quantile(0.5), Some(0.0));
        assert_eq!(coin.quantile(0.9), Some(1.0));

        // The two distributions v0.1 leaves out.
        assert_eq!(Builtin::beta(2.0, 3.0).unwrap().quantile(0.5), None);
        assert_eq!(Builtin::gamma(2.0, 1.0).unwrap().quantile(0.5), None);
    }

    #[test]
    fn exact_normalizes_aggregates_and_keeps_the_evidence() {
        // Raw weights: 1, 1, 2 with the first two on the same value.
        let points = vec![
            (int(5), 0.0),
            (int(1), 0.0),
            (int(5), std::f64::consts::LN_2),
        ];
        let d = Dist::exact(points).unwrap();
        let table = d.table().unwrap().unwrap();
        let values: Vec<i64> = table
            .iter()
            .map(|(v, _)| match v {
                Value::Int(n) => *n,
                _ => panic!(),
            })
            .collect();
        assert_eq!(values, vec![1, 5], "sorted and aggregated");
        close(table[0].1, 0.25, 1e-12, "p(1)");
        close(table[1].1, 0.75, 1e-12, "p(5)");
        close(
            d.log_evidence().unwrap(),
            4f64.ln(),
            1e-12,
            "log evidence is the raw total",
        );
        close(d.mean(), 0.25 + 3.75, 1e-12, "mean");
        assert!(d.log_prob(&int(5)) <= 0.0, "tabular log_prob is ≤ 0");
        assert_eq!(d.log_prob(&int(2)), f64::NEG_INFINITY);
        assert_eq!(d.ess(), None, "an exact table has no sample size");
        // `samples` on Exact is the table (§ 4.11).
        assert_eq!(d.samples().unwrap().len(), 2);
    }

    #[test]
    fn empirical_normalizes_and_reports_ess() {
        let points = vec![(int(1), 0.0), (int(2), 0.0), (int(1), 0.0)];
        let d = Dist::empirical(points, Some(1.5)).unwrap();
        // Equal weights: log_prob(1) = ln(2/3), log_prob(2) = ln(1/3).
        close(d.log_prob(&int(1)).exp(), 2.0 / 3.0, 1e-12, "p(1)");
        close(d.log_prob(&int(2)).exp(), 1.0 / 3.0, 1e-12, "p(2)");
        assert!(d.log_prob(&int(1)) <= 0.0, "tabular log_prob is ≤ 0");
        close(d.ess().unwrap(), 3.0, 1e-12, "equal weights give ess = n");
        assert_eq!(d.log_evidence(), Some(1.5));
        // `table` aggregates, `samples` keeps every point.
        assert_eq!(d.table().unwrap().unwrap().len(), 2);
        assert_eq!(d.samples().unwrap().len(), 3);
        close(d.mean(), (1.0 + 2.0 + 1.0) / 3.0, 1e-12, "mean");
        // A single dominating weight collapses the effective size towards one.
        let skewed = Dist::empirical(vec![(int(1), 0.0), (int(2), -50.0)], None).unwrap();
        close(skewed.ess().unwrap(), 1.0, 1e-9, "skewed ess");
        assert_eq!(skewed.log_evidence(), None, "Forward has no evidence");
    }

    #[test]
    fn empirical_rejects_impossible_input() {
        assert!(Dist::empirical(vec![], None).is_err());
        assert!(
            Dist::empirical(vec![(int(1), f64::NEG_INFINITY)], None).is_err(),
            "all weights zero has no posterior"
        );
    }

    /// Sampling from a table reproduces its probabilities — the exact kind, whose
    /// weights come from enumeration, and the empirical kind, whose weights are a
    /// resampling of unequal importance weights.
    #[test]
    fn sampling_a_table_follows_its_weights() {
        let n = 20_000;
        // p(1) = 2/3 by construction: the weights are 1 and 2.
        let exact = Dist::exact(vec![(int(0), 0.0), (int(1), std::f64::consts::LN_2)]).unwrap();
        // The same two probabilities reached the other way: three particles with
        // raw weights 2, 1 and 3, normalized at construction, so the weights of
        // the two particles that agree are not equal either.
        let empirical = Dist::empirical(
            vec![
                (int(0), (2.0_f64).ln()),
                (int(1), 0.0),
                (int(1), (3.0_f64).ln()),
            ],
            None,
        )
        .unwrap();
        for (name, d) in [("exact", exact), ("empirical", empirical)] {
            let want = d.log_prob(&int(1)).exp();
            assert!(
                (want - 2.0 / 3.0).abs() < 1e-12,
                "{name}: the table itself says p(1) = {want}"
            );
            let mut rng = rng();
            let mut ones = 0;
            for _ in 0..n {
                if matches!(d.sample(&mut rng), Value::Int(1)) {
                    ones += 1;
                }
            }
            // The count of one outcome is binomial: four of its standard errors.
            let tol = 4.0 * (want * (1.0 - want) / n as f64).sqrt();
            close(
                ones as f64 / n as f64,
                want,
                tol,
                &format!("{name}: resampled p(1)"),
            );
        }
    }

    /// Weights near the top of the f64 range are each valid; their sum is not,
    /// so normalization must scale before it adds.
    #[test]
    fn categorical_survives_extreme_weights() {
        let d = Builtin::categorical(&[(int(1), f64::MAX), (int(2), f64::MAX)]).unwrap();
        close(d.log_prob(&int(1)).exp(), 0.5, 1e-12, "p(1)");
        close(d.log_prob(&int(2)).exp(), 0.5, 1e-12, "p(2)");
        let total: f64 = d
            .support()
            .unwrap()
            .iter()
            .map(|(_, log_p)| log_p.exp())
            .sum();
        close(total, 1.0, 1e-12, "probabilities still sum to one");
        // A tiny weight beside a huge one keeps its (vanishing) place as long as
        // the ratio is representable: 1 / f64::MAX is about 5.6e-309.
        let skewed = Builtin::categorical(&[(int(1), f64::MAX), (int(2), 1.0)]).unwrap();
        close(skewed.log_prob(&int(1)).exp(), 1.0, 1e-12, "p(1) ≈ 1");
        let tiny = skewed.log_prob(&int(2));
        assert!(
            tiny > f64::NEG_INFINITY && tiny < -700.0,
            "a representable tiny probability must survive: log p = {tiny}"
        );
        // Where the ratio itself is below the smallest subnormal — here about
        // 2.7e-632 — no f64 normalization can hold it, and zero is the honest
        // answer rather than a defect. The test records that limit.
        let unrepresentable =
            Builtin::categorical(&[(int(1), f64::MAX), (int(2), f64::MIN_POSITIVE)]).unwrap();
        assert_eq!(
            unrepresentable.log_prob(&int(2)),
            f64::NEG_INFINITY,
            "below 5e-324 of the largest weight the probability underflows"
        );
        close(
            unrepresentable.log_prob(&int(1)).exp(),
            1.0,
            1e-12,
            "the surviving value takes the whole mass",
        );
    }

    /// `UniformInt` over the whole i64 range is a valid distribution whose width
    /// does not fit in i64.
    #[test]
    fn uniform_int_covers_the_whole_i64_range() {
        let d = Builtin::uniform_int(i64::MIN, i64::MAX).unwrap();
        assert_eq!(d.support_len(), Some(1u128 << 64));
        let log_p = d.log_prob(&int(0));
        close(
            log_p,
            -(64.0 * std::f64::consts::LN_2),
            1e-12,
            "log p = -64 ln 2",
        );
        assert!(d.variance().is_finite(), "variance must not overflow");
        // Both endpoints belong to the support, and draws land on both sides of
        // zero — a broken offset would collapse into one half.
        assert!(d.log_prob(&int(i64::MIN)) > f64::NEG_INFINITY);
        assert!(d.log_prob(&int(i64::MAX)) > f64::NEG_INFINITY);
        let mut rng = rng();
        let (mut negative, mut positive) = (0, 0);
        for _ in 0..1000 {
            match d.sample(&mut rng) {
                Value::Int(k) if k < 0 => negative += 1,
                Value::Int(_) => positive += 1,
                other => panic!("expected an Int, got {other:?}"),
            }
        }
        assert!(
            negative > 400 && positive > 400,
            "draws must cover both halves: {negative} negative, {positive} positive"
        );
        // A width one below the full range takes the other branch of `sample`.
        let almost = Builtin::uniform_int(i64::MIN + 1, i64::MAX).unwrap();
        assert_eq!(almost.support_len(), Some((1u128 << 64) - 1));
        for _ in 0..1000 {
            match almost.sample(&mut rng) {
                Value::Int(k) => assert!(k > i64::MIN),
                other => panic!("expected an Int, got {other:?}"),
            }
        }
    }

    /// The mode-outward walk must reproduce the exact probabilities, not just the
    /// mean, and must stay fast when the mean is large.
    #[test]
    fn discrete_sampling_matches_the_pmf_and_stays_fast() {
        let n = 40_000;
        for d in [
            Builtin::binomial(10, 0.3).unwrap(),
            Builtin::poisson(40.0).unwrap(),
        ] {
            let mut rng = rng();
            let mut counts = std::collections::BTreeMap::new();
            for _ in 0..n {
                match d.sample(&mut rng) {
                    Value::Int(k) => *counts.entry(k).or_insert(0u32) += 1,
                    other => panic!("expected an Int, got {other:?}"),
                }
            }
            // Every outcome with appreciable mass must show up with about the
            // right frequency — and must show up at all: a sampler that never
            // produced a likely value would otherwise slip through.
            let mode = match &d {
                Builtin::Binomial(n, p) => (((*n as f64 + 1.0) * p).floor() as i64).clamp(0, *n),
                Builtin::Poisson(lambda) => lambda.floor() as i64,
                other => panic!("unexpected {}", other.name()),
            };
            for k in (mode - 60).max(0)..=(mode + 60) {
                let want = d.log_prob(&int(k)).exp();
                if want > 0.01 {
                    let got = *counts.get(&k).unwrap_or(&0) as f64 / n as f64;
                    // The count of one outcome is binomial, so four standard
                    // errors of that is the tolerance.
                    let tol = 4.0 * (want * (1.0 - want) / n as f64).sqrt();
                    close(got, want, tol, &format!("{} frequency at {k}", d.name()));
                }
            }
        }
        // Large parameters must not walk from zero. The claim is about work, so it
        // is measured as the number of pmf evaluations rather than as elapsed
        // time, which would be flaky and satisfiable by simply waiting.
        let mut rng = rng();
        for (d, mean, mode) in [
            (Builtin::poisson(100_000.0).unwrap(), 100_000.0, 100_000i64),
            (
                Builtin::binomial(1_000_000, 0.5).unwrap(),
                500_000.0,
                500_000,
            ),
        ] {
            let mut sum = 0.0;
            let mut worst_calls = 0usize;
            for _ in 0..200 {
                let mut calls = 0usize;
                let hi = match &d {
                    Builtin::Binomial(n, _) => Some(*n),
                    _ => None,
                };
                let k = sample_outward(unit(&mut rng), mode, 0, hi, |k| {
                    calls += 1;
                    d.log_prob(&int(k)).exp()
                });
                worst_calls = worst_calls.max(calls);
                sum += k as f64;
            }
            // A walk from zero would need about `mean` evaluations; the
            // mode-outward walk needs a few standard deviations' worth
            // (σ ≈ 316 and 500 here).
            assert!(
                worst_calls < 10_000,
                "{} took {worst_calls} pmf evaluations for one draw",
                d.name()
            );
            close(
                sum / 200.0,
                mean,
                0.1 * mean.sqrt() + 50.0,
                &format!("{} sample mean", d.name()),
            );
        }
    }

    /// Both tabular constructors reject input that would poison normalization.
    #[test]
    fn tabular_constructors_reject_unusable_weights() {
        let f: Value<'static> = Value::Builtin(kestrel_core::ir::PrimOp::Len);
        for build in [
            Dist::exact as fn(Vec<(Value<'static>, f64)>) -> Result<Dist<'static>, BuildError>,
            |points| Dist::empirical(points, None),
        ] {
            assert!(build(vec![]).is_err(), "empty");
            assert!(build(vec![(int(1), f64::NAN)]).is_err(), "NaN weight");
            assert!(build(vec![(int(1), f64::INFINITY)]).is_err(), "+inf weight");
            assert!(
                build(vec![(int(1), f64::NEG_INFINITY)]).is_err(),
                "no mass at all"
            );
            assert!(build(vec![(f.clone(), 0.0)]).is_err(), "function value");
            // A zero-weight point beside a real one is fine.
            assert!(build(vec![(int(1), 0.0), (int(2), f64::NEG_INFINITY)]).is_ok());
        }
    }

    /// At `q = 0` the answer is the smallest value that can actually occur, not
    /// the smallest listed one.
    #[test]
    fn quantiles_skip_impossible_values() {
        let d = Builtin::categorical(&[(int(1), 0.0), (int(2), 1.0)]).unwrap();
        assert_eq!(d.support().unwrap().len(), 2, "the zero entry is kept");
        assert_eq!(d.quantile(0.0), Some(2.0), "impossible value skipped");
        let table = Dist::exact(vec![(int(1), f64::NEG_INFINITY), (int(2), 0.0)]).unwrap();
        assert_eq!(table.quantile(0.0), Some(2.0));
        let sampled =
            Dist::empirical(vec![(int(1), f64::NEG_INFINITY), (int(5), 0.0)], None).unwrap();
        assert_eq!(sampled.quantile(0.0), Some(5.0));
        assert_eq!(sampled.quantile(1.0), Some(5.0));
    }

    /// `lerp` carries the promise that a `Uniform` draw and a `Uniform` quantile
    /// lie in `[a, b]`: its two rounded products can otherwise land a hair
    /// outside, and a draw outside its own support would have density `-inf`.
    /// Checked over a dense grid of `t`, not over a sample.
    #[test]
    fn interpolation_never_leaves_the_interval() {
        let pairs = [
            (-1.7e308, 1.7e308),
            (1.0e307, 1.7e308),
            (-1.7e308, -1.0e307),
            (f64::MIN_POSITIVE, f64::MIN_POSITIVE * 3.0),
            (-1.0, 3.0),
        ];
        for (a, b) in pairs {
            assert_eq!(lerp(a, b, 0.0), a, "t = 0 gives a for ({a}, {b})");
            assert_eq!(lerp(a, b, 1.0), b, "t = 1 gives b for ({a}, {b})");
            for i in 0..=10_000 {
                let t = f64::from(i) / 10_000.0;
                let x = lerp(a, b, t);
                assert!(x.is_finite(), "lerp({a}, {b}, {t}) = {x}");
                assert!((a..=b).contains(&x), "lerp({a}, {b}, {t}) = {x}");
            }
            assert!(
                lerp(a, b, 0.25) < lerp(a, b, 0.75),
                "interpolation stays ordered for ({a}, {b})"
            );
        }
    }

    /// A range whose width overflows is still a valid distribution: the straight
    /// `a + (b − a)·t` would give `inf`, so the code interpolates instead.
    #[test]
    fn uniform_survives_a_range_as_wide_as_f64() {
        let wide = Builtin::uniform(-1.7e308, 1.7e308).unwrap();
        assert!(
            (1.7e308_f64 - -1.7e308_f64).is_infinite(),
            "the width really does overflow"
        );
        let log_p = wide.log_prob(&float(0.0));
        assert!(log_p.is_finite(), "log density is {log_p}");
        close(
            log_p,
            -((1.7e308_f64).ln() + std::f64::consts::LN_2),
            1e-12,
            "log density of the full range",
        );
        close(wide.mean(), 0.0, 1e-12, "mean");
        close(wide.quantile(0.5).unwrap(), 0.0, 1e-12, "median");
        assert!(
            wide.variance().is_infinite(),
            "the variance of that range is beyond f64, so inf is honest"
        );
        let mut rng = rng();
        for _ in 0..1000 {
            match wide.sample(&mut rng) {
                Value::Float(x) => {
                    assert!(x.is_finite(), "sampled {x}");
                    assert!((-1.7e308..=1.7e308).contains(&x), "sampled {x}");
                }
                other => panic!("expected a Float, got {other:?}"),
            }
        }
        // Same-sign endpoints are the harder case: both products are large and
        // round in the same direction. Every draw must still land in the support,
        // which is what a finite log density says.
        let same_sign = Builtin::uniform(1.0e307, 1.7e308).unwrap();
        for _ in 0..1000 {
            match same_sign.sample(&mut rng) {
                Value::Float(x) => {
                    assert!((1.0e307..=1.7e308).contains(&x), "sampled {x}");
                    assert!(
                        same_sign.log_prob(&float(x)).is_finite(),
                        "a draw outside its own support: {x}"
                    );
                }
                other => panic!("expected a Float, got {other:?}"),
            }
        }
        // A half-width range keeps the straightforward path working.
        let ordinary = Builtin::uniform(-1.0, 3.0).unwrap();
        close(
            ordinary.log_prob(&float(0.0)),
            -(4.0_f64.ln()),
            1e-12,
            "log density",
        );
        close(ordinary.variance(), 16.0 / 12.0, 1e-12, "variance");
    }

    /// A value with zero weight can never be drawn, not even as the rounding
    /// fallback of the cumulative walk.
    #[test]
    fn zero_weight_values_are_never_sampled() {
        let d = Builtin::categorical(&[(int(1), 0.0), (int(2), 1.0), (int(3), 0.0)]).unwrap();
        let mut rng = rng();
        for _ in 0..2000 {
            match d.sample(&mut rng) {
                Value::Int(2) => {}
                other => panic!("drew {other:?}, which has no mass"),
            }
        }
        // The same for a table: only the point with weight can come out.
        let table =
            Dist::empirical(vec![(int(7), 0.0), (int(9), f64::NEG_INFINITY)], None).unwrap();
        for _ in 0..500 {
            match table.sample(&mut rng) {
                Value::Int(7) => {}
                other => panic!("drew {other:?}, which has no mass"),
            }
        }
    }
}
