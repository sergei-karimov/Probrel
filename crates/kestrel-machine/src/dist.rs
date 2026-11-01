//! Distributions (plan-4 spec § 3, § 4): the ten built-ins, the tabular results
//! of inference, and every operation the language performs on them.
//!
//! Two invariants hold for every `Dist` that exists:
//!
//! - **parameters are valid** — they are checked once, when the constructor runs.
//!   Valid parameters do not make every computation defined, though: at extreme
//!   ones a sampler or a statistic may have no admissible answer, and then it is
//!   K0514 rather than a `NaN` (stage 2 spec § 3.3). So `sample` and `log_prob`
//!   either give a number or [`Undefined`], and a statistic that becomes a program
//!   value passes through [`Dist::defined`];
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

use crate::error::{Fault, Undefined, codes};
use crate::num::{defined, lgamma, logsumexp, norm_inv};
use crate::value::{NotNan, Value, canonical, compare_values, print_value};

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
        /// A ready-made effective sample size, when the producer knows better than
        /// the weights do. `MH` fills it: its points carry equal weights, so the
        /// usual `1/Σw²` would report the length of the chain as though every
        /// state were independent — often a hundredfold overstatement (§ 4.4 of
        /// the plan-5 design). `None` everywhere else, and then the weights
        /// answer.
        ess: Option<f64>,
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

/// The largest count `Poisson` and `Binomial` accept: `10^8`.
///
/// The bound is not about representability — `2^53` would be that, and plan 4 used
/// it. It is about our own pmf. `log_prob` adds terms of order `k·ln λ` and
/// `lgamma(k+1)`; at λ = 10¹² those are ~10¹³, so the result — about −15 — carries
/// an absolute error near 5·10⁻³, and the probabilities it returns are half a
/// percent wrong. Measured: the ratio of the exact pmf to a dominating envelope
/// leaves 1.0 by 0.8 % at λ = 10¹² and by a factor of 10⁵⁸ at 2⁵³.
///
/// The rule behind the number: the pmf's relative error stays below 10⁻⁶.
/// `ε·λ·ln λ ≤ 10⁻⁶` needs `λ·ln λ ≤ 4.5·10⁹`, that is λ ≲ 2·10⁸; 10⁸ is that
/// rounded down to a power of ten. The error there was then measured, not
/// assumed — comparing the ratio `f(k+1)/f(k)` as `log_prob` computes it against
/// its closed form `λ/(k+1)` gives 1.4·10⁻¹² at λ = 10⁴, 1.6·10⁻⁹ at 10⁶ and
/// 2.5·10⁻⁷ at 10⁸.
///
/// Lifting the limit needs a stable relative pmf — a Stirling difference instead
/// of a difference of two large logarithms — which is later work, not a constant
/// to raise.
const COUNT_LIMIT: f64 = 1e8;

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
                // `-0.0` and `0.0` merged above, as one value; the row keeps `0.0`
                // whichever came first (stage 2 spec § 3.4).
                aggregated.push((canonical(v), scaled));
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
            (n as f64) <= COUNT_LIMIT,
            format!(
                "у `Binomial` параметр `n` не может превышать 10^8, а не {n}: \
                 выше этой границы наша собственная pmf теряет точность"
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
            lambda <= COUNT_LIMIT,
            format!(
                "у `Poisson` параметр `λ` не может превышать 10^8, а не {lambda}: \
                 выше этой границы наша собственная pmf теряет точность"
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
            alpha > 0.0,
            format!("у `Beta` параметр `α` должен быть положительным, а не {alpha}"),
        )?;
        require(
            beta > 0.0,
            format!("у `Beta` параметр `β` должен быть положительным, а не {beta}"),
        )?;
        Ok(Builtin::Beta(alpha, beta))
    }

    pub fn gamma(shape: f64, rate: f64) -> Result<Self, BuildError> {
        ok_param("Gamma", "k", shape)?;
        ok_param("Gamma", "rate", rate)?;
        require(
            shape > 0.0,
            format!("у `Gamma` параметр `k` должен быть положительным, а не {shape}"),
        )?;
        require(
            rate > 0.0,
            format!("у `Gamma` параметр `rate` должен быть положительным, а не {rate}"),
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
/// Убирает минус у нуля, ни на что другое не влияя: `-0.0 + 0.0 == 0.0`.
///
/// Нужна там, где значение получается **отрицанием** и может оказаться нулём. Логарифм
/// плотности `Uniform(0, 1)` равен `−ln 1`, то есть `-0.0`; квантиль `Exponential` в нуле
/// — `−ln(1)/λ`, тоже `-0.0`. Арифметически это верно, а в отчёте о убытке неотличимо от
/// ошибки знака: находка 3 § 2 дизайна плана 6 была именно такой, и конформная рамка
/// нашла тот же класс ещё в двух местах — у `Uniform` и у `UniformInt` шириной в одну
/// точку. Сравнение с допуском таких находок не видит, потому что `-0.0 == 0.0`.
fn no_negative_zero(x: f64) -> f64 {
    x + 0.0
}

fn log_width(a: f64, b: f64) -> f64 {
    let width = b - a;
    if width.is_finite() {
        libm::log(width)
    } else {
        libm::log(0.5 * b - 0.5 * a) + std::f64::consts::LN_2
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

/// How many rounds a rejection sampler may reject before the machine gives up on
/// itself. Every sampler bounded by it accepts with probability above `π/4` per round,
/// so a thousand rejections in a row has probability below `0.22¹⁰⁰⁰ ≈ 10⁻⁶⁶⁰`: reaching
/// the bound means the sampler gives no number at these parameters, not that it was
/// unlucky. It returns `None` instead of spinning forever, and [`Builtin::sample`]
/// turns that into K0514 naming the distribution (stage 2 spec § 3.1 p. 6).
const MAX_REJECTIONS: usize = 1000;

/// Standard normal by the polar Box–Muller method: no tables, and only
/// `next_u64` consumed. The point is taken strictly inside the unit circle and away
/// from its centre, where `ln s / s` has no value.
fn std_normal(rng: &mut dyn Rng) -> Option<f64> {
    for _ in 0..MAX_REJECTIONS {
        let u = 2.0 * unit(rng) - 1.0;
        let v = 2.0 * unit(rng) - 1.0;
        let s = u * u + v * v;
        if s > 0.0 && s < 1.0 {
            return Some(u * (-2.0 * libm::log(s) / s).sqrt());
        }
    }
    None
}
/// Whether `count_quantile` answers `q` by the log-space walk: strictly below
/// `10⁻¹²`, the crossover its comment measures. At `10⁻¹²` itself both walks return the
/// same `k`, so the boundary is a choice of side, and this is the side chosen.
fn in_log_space(q: f64) -> bool {
    q < 1e-12
}

/// The quantile of a count distribution: the smallest `k` whose cumulative
/// probability reaches `q`.
///
/// Summed over the window `mode ± 40σ` only. Beyond it the mass is below
/// `10⁻³⁰⁰` (measured: `10⁻³¹¹` at λ = 10⁴, `10⁻³⁴⁹` at λ = 10⁸), and inside it
/// the terms come from the recurrence `f(k+1) = f(k)·r(k)` — one multiplication
/// each, instead of the pair of `lgamma`s a fresh `log_prob` would cost. At
/// λ = 10⁸ that is 8·10⁵ multiplications instead of 10⁸ `lgamma` pairs: the
/// difference between milliseconds and minutes.
///
/// Two regimes, because subtracting from a cumulative sum has a floor. For an
/// ordinary `q` the walk starts at the mode and works outward in linear space:
/// fast, and its precision — the ulp of the mass below the mode, about `10⁻¹⁷` —
/// is far below any `q` worth asking about. Below `10⁻¹²` that floor would decide
/// the answer instead of the distribution (`q = 10⁻³²⁰` came back at eight sigma
/// below the mean, where the subtraction ran out of digits, rather than at
/// thirty-eight where it belongs), so a `q` that small is answered by accumulating
/// **upward in log space** from the window's edge, where every term is
/// representable however small. Forty sigma covers the whole range an `f64` can
/// hold: the mass below the edge is `e^-819` at λ = 10⁶.
///
/// The crossover was measured, not chosen: at λ = 10⁶ the two paths return the
/// same `k` for every `q` from 10⁻⁴ down to 10⁻¹², and diverge by 4 counts
/// (0.004 σ) at 10⁻¹³ and by 30 at 10⁻¹⁴.
///
/// **Precondition: `lo` and `hi` (when `Some`) must themselves be attainable —
/// `log_pmf` strictly greater than `-inf` at both.** At `q = 0` this returns `lo`
/// outright, and at `q = 1` the `Binomial`/`Poisson` callers return `hi`/`+inf`
/// outright, neither one asking `log_pmf` first. `discrete_quantile` skips
/// zero-probability values on principle; this function cannot afford to walk the
/// support to do the same, so it instead requires the caller to have ruled out
/// the one way `lo`/`hi` can be impossible for these two distributions — `p = 0`
/// or `p = 1` on `Binomial`, where the edge of the *range* `0..=n` is not the
/// edge of the *support* `{0}`/`{n}` — before calling in.
fn count_quantile(
    q: f64,
    mode: i64,
    sigma: f64,
    lo: i64,
    hi: Option<i64>,
    log_pmf: impl Fn(i64) -> f64,
    ratio: impl Fn(i64) -> f64,
) -> f64 {
    if q <= 0.0 {
        return lo as f64;
    }
    let span = (40.0 * sigma) as i64 + 5;
    let from = mode.saturating_sub(span).max(lo);
    let to = match hi {
        Some(h) => mode.saturating_add(span).min(h),
        None => mode.saturating_add(span),
    };
    // A `q` this small lives where linear sums have no digits left; the log-space
    // walk answers it exactly.
    if in_log_space(q) {
        let log_q = libm::log(q);
        let mut log_f = log_pmf(from);
        let mut log_acc = f64::NEG_INFINITY;
        let mut k = from;
        loop {
            log_acc = logsumexp(&[log_acc, log_f]);
            if log_acc >= log_q || k >= to {
                return k as f64;
            }
            let r = ratio(k);
            if r <= 0.0 {
                return k as f64;
            }
            log_f += libm::log(r);
            k += 1;
        }
    }
    // The walk starts at the mode, never at an edge of the window: forty sigma
    // out the pmf is below `1e-300` and underflows to zero, and a recurrence that
    // starts from zero stays there.
    let at_mode = libm::exp(log_pmf(mode));
    // Everything strictly below the mode, by walking down: `f(k−1) = f(k)/r(k−1)`.
    let mut below = 0.0;
    let mut f = at_mode;
    let mut k = mode;
    while k > from {
        let r = ratio(k - 1);
        if r <= 0.0 {
            break;
        }
        f /= r;
        below += f;
        k -= 1;
    }
    if q > below {
        // Above the mode: accumulate upward from the cumulative mass at the mode.
        let mut acc = below + at_mode;
        let (mut f, mut k) = (at_mode, mode);
        while acc < q && k < to {
            f *= ratio(k);
            acc += f;
            k += 1;
        }
        return k as f64;
    }
    // Below the mode: walk down again, taking terms off the cumulative mass. After
    // removing `f(k)`, `remaining` is the cumulative probability up to `k − 1`, so
    // the answer is the first `k` whose removal would leave less than `q`.
    let mut remaining = below;
    let (mut f, mut k) = (at_mode, mode);
    while k > from {
        let r = ratio(k - 1);
        if r <= 0.0 {
            break;
        }
        f /= r;
        if remaining - f < q {
            return (k - 1) as f64;
        }
        remaining -= f;
        k -= 1;
    }
    from as f64
}

/// The quantile of `UniformInt(lo, hi)`: `lo + ⌈q·N⌉ − 1`, computed in integers.
///
/// `q · N` in `f64` loses significant bits once `N` passes 2^53, and `N` can be
/// the whole width of `i64`. So `q` is decomposed exactly as `m·2^e` — `m` is its
/// 53-bit mantissa — the product `m·N` stays under 2^117 and fits a `u128`, and
/// the division by `2^(−e)` is a shift rounded up.
///
/// The index is then exact. The answer is not: the query returns `Float`, so for
/// a span above 2^53 the result is the nearest representable value — up to half
/// an ulp from the exact index, about 1024 counts at 9·10¹⁸. That is a limit of
/// the return type, not of this computation.
fn uniform_int_quantile(q: f64, lo: i64, hi: i64) -> f64 {
    if q <= 0.0 {
        return lo as f64;
    }
    if q >= 1.0 {
        return hi as f64;
    }
    let n = int_span(lo, hi);
    let bits = q.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i64;
    let fraction = bits & ((1u64 << 52) - 1);
    let (mantissa, shift) = if exponent == 0 {
        (u128::from(fraction), 1074u32)
    } else {
        (
            u128::from(fraction | (1u64 << 52)),
            (1075 - exponent) as u32,
        )
    };
    let product = mantissa * n;
    let k = if shift >= 128 {
        1
    } else {
        let whole = product >> shift;
        let rounded_up = if product & ((1u128 << shift) - 1) != 0 {
            1
        } else {
            0
        };
        (whole + rounded_up).max(1).min(n)
    };
    // `lo + k − 1` in i128: the sum stays inside the support, but `lo + k` alone
    // could pass `i64::MAX` on the way.
    (i128::from(lo) + (k as i128) - 1) as f64
}

/// A rejection sampler for a count distribution whose pmf is log-concave, with
/// an envelope derived from that log-concavity and nothing else.
///
/// Both `Poisson` and `Binomial` have a decreasing ratio `r(k) = f(k+1)/f(k)`,
/// which is exactly what log-concavity means. Take the mode `m` and a flat piece
/// of half-width `s = ⌈σ⌉` around it; beyond the piece, every further step
/// multiplies by at most the ratio at its edge. So
///
/// ```text
/// g(k) = f(m)                      on [L, R]
/// g(k) = f(R)·r(R)^(k−R)           above R
/// g(k) = f(L)·(1/r(L−1))^(L−k)     below L
/// ```
///
/// dominates `f` everywhere: inside the piece because `m` is the mode, outside
/// because `f(k) = f(R)·Π r(j) ≤ f(R)·r(R)^(k−R)`. No fitted constants, so
/// nothing to get wrong by transcription — and the ratios come from their closed
/// forms, never from a difference of two `log_prob`s, which at large parameters
/// has no significant digits left (§ 6.4 of the plan-5 spec).
///
/// The measured cost is 1.27–1.28 attempts per draw across the whole range of
/// parameters, against `O(√λ)` pmf evaluations for the outward walk.
struct Envelope {
    left: i64,
    right: i64,
    lo: i64,
    hi: Option<i64>,
    f_mode: f64,
    f_left: f64,
    f_right: f64,
    /// `f(right+1)/f(right)`, and zero when the support ends at `right`.
    ratio_right: f64,
    /// `f(left−1)/f(left)`, and zero when the support starts at `left`.
    ratio_left: f64,
    mass_flat: f64,
    mass_right: f64,
    mass_left: f64,
    /// How far above the pmf the envelope is held, to cover the pmf's own
    /// numerical error. See `new`.
    margin: f64,
}

impl Envelope {
    /// `pmf` and `ratio` are the distribution's own; `ratio(k)` must be
    /// `f(k+1)/f(k)` in closed form. `scale` is the parameter the pmf's large
    /// terms are built from — λ for `Poisson`, `n` for `Binomial`.
    ///
    /// Domination is exact in arithmetic, but the pmf we compare against is not:
    /// `log_prob` sums terms of order `scale·ln scale`, so `f` carries a relative
    /// error of about `ε·scale·ln scale` — measured at 1.4·10⁻¹² for λ = 10⁴,
    /// 1.6·10⁻⁹ for 10⁶ and 2.5·10⁻⁷ for 10⁸. Where that error pushes the computed
    /// `f` above the computed `g`, the acceptance probability would clip at one and
    /// that `k` would come out too often. So the envelope is held a `margin` above
    /// `g`, and the ratio can never clip.
    ///
    /// The margin has two terms, and they stand on different ground. Write
    /// `u = ε/2 = 2⁻⁵³` for the unit roundoff, so every correctly rounded
    /// operation multiplies its result by `1 + θ` with `|θ| ≤ u`.
    ///
    /// **The envelope's own arithmetic — derived.** A tail value is
    /// `f(edge)·r^d`, and its error accumulates like this:
    ///
    /// - `r` itself. `Poisson` computes `λ / (k+1)`: the conversion of `k+1` is
    ///   exact below `2⁵³`, so one division gives `|δ_r| ≤ u`. `Binomial` computes
    ///   `(n−k)·p / ((k+1)·(1−p))`: `1−p` is exact for `p ≥ ½` (Sterbenz) and
    ///   carries `u` otherwise, and two multiplications and a division add three
    ///   more, so `|δ_r| ≤ 4u`. The **left** tail uses the reciprocal
    ///   `1/r(left−1)`, one division more: `2u` for `Poisson`, `5u` for `Binomial`.
    /// - `r^d` through `libm::pow` (not `powi`, whose repeated squaring is
    ///   neither correctly rounded nor the same code on every platform): its error
    ///   is below one ulp, so at most `2u`, on top of the ratio's own error
    ///   amplified by the exponent, `d·|δ_r| ≤ 4u·d`.
    /// - one multiplication by `f(edge)` and two in the acceptance test: `3u`.
    ///
    /// Total `≤ 5u·d + 5u` in the worst case (the left tail of a `Binomial`),
    /// and since `4ε·d = 8u·d` and `128ε = 256u ≥ 5u`, the term
    /// `4·ε·(d_max + 32)` covers all of it with room. `d` is bounded too, and by the
    /// generator rather than by taste: `unit` returns a multiple of `2⁻⁵³`, so the
    /// smallest positive uniform is `2⁻⁵³` and `j = ⌊ln u / ln r⌋` can never exceed
    /// `ln(2⁻⁵³)/ln r` — 186 steps at λ = 30, 374 281 at λ = 10⁸, about 37 σ at
    /// every scale. The price is 3.3·10⁻¹⁰ of acceptance at λ = 10⁸.
    ///
    /// **The pmf's own error — measured, and not provable here.** The first term,
    /// `16·ε·scale·ln scale`, covers the difference between `log_prob` at `k` and
    /// at the edge, measured against the closed-form ratio: 1.4·10⁻¹² at λ = 10⁴,
    /// 1.6·10⁻⁹ at 10⁶, 2.5·10⁻⁷ at 10⁸. A *proof* would need a formal error bound
    /// for our `lgamma`, which we do not have and which is a piece of work of its
    /// own. This is the same accuracy the user already sees in `log_prob`, and it
    /// is what `COUNT_LIMIT` keeps below 10⁻⁶: no sampler can be more accurate
    /// than the density it samples from, whatever envelope it uses.
    ///
    /// The margin is a constant, not a function of `k`: a `k`-dependent margin
    /// would tilt the accepted distribution by `1/(1 + m(k))` and stop the sampler
    /// being exact.
    fn new(
        mode: i64,
        sigma: f64,
        scale: f64,
        lo: i64,
        hi: Option<i64>,
        pmf: impl Fn(i64) -> f64,
        ratio: impl Fn(i64) -> f64,
    ) -> Envelope {
        let s = sigma.ceil().max(1.0) as i64;
        let left = mode.saturating_sub(s).max(lo);
        let right = match hi {
            Some(h) => mode.saturating_add(s).min(h),
            None => mode.saturating_add(s),
        };
        let (f_mode, f_left, f_right) = (pmf(mode), pmf(left), pmf(right));
        let ratio_right = if hi.is_some_and(|h| right >= h) {
            0.0
        } else {
            ratio(right)
        };
        let ratio_left = if left <= lo {
            0.0
        } else {
            // `f(left−1)/f(left)` is the reciprocal of the ratio one step below.
            let r = ratio(left - 1);
            if r > 0.0 { 1.0 / r } else { 0.0 }
        };
        let tail = |f: f64, r: f64| {
            if (0.0..1.0).contains(&r) {
                f * r / (1.0 - r)
            } else {
                0.0
            }
        };
        // The largest exponent a tail can ever propose. `unit` returns a multiple
        // of `2⁻⁵³`, so the smallest positive uniform is `2⁻⁵³`, and the geometric
        // step `⌊ln u / ln r⌋` is bounded by `ln(2⁻⁵³)/ln r`.
        let max_steps = |r: f64| {
            const U_MIN: f64 = 1.0 / (1u64 << 53) as f64;
            if r > 0.0 && r < 1.0 {
                (libm::log(U_MIN) / libm::log(r)).ceil()
            } else {
                0.0
            }
        };
        Envelope {
            left,
            right,
            lo,
            hi,
            f_mode,
            f_left,
            f_right,
            ratio_right,
            ratio_left,
            mass_flat: (right - left + 1) as f64 * f_mode,
            mass_right: tail(f_right, ratio_right),
            mass_left: tail(f_left, ratio_left),
            margin: 16.0 * f64::EPSILON * scale * libm::log(scale.max(2.0))
                + 4.0 * f64::EPSILON * (max_steps(ratio_right).max(max_steps(ratio_left)) + 32.0),
        }
    }

    fn g(&self, k: i64) -> f64 {
        if k > self.right {
            self.f_right * libm::pow(self.ratio_right, (k - self.right) as f64)
        } else if k < self.left {
            self.f_left * libm::pow(self.ratio_left, (self.left - k) as f64)
        } else {
            self.f_mode
        }
    }

    fn total(&self) -> f64 {
        self.mass_flat + self.mass_right + self.mass_left
    }

    fn sample(&self, rng: &mut dyn Rng, pmf: impl Fn(i64) -> f64) -> i64 {
        loop {
            let piece = unit(rng) * self.total();
            let k = if piece < self.mass_flat {
                let width = (self.right - self.left + 1) as f64;
                self.left + (unit(rng) * width) as i64
            } else if piece < self.mass_flat + self.mass_right {
                // Geometric with ratio `ratio_right`, starting one past the piece.
                let j = (libm::log(unit_open(rng)) / libm::log(self.ratio_right)) as i64;
                self.right.saturating_add(1).saturating_add(j)
            } else {
                let j = (libm::log(unit_open(rng)) / libm::log(self.ratio_left)) as i64;
                self.left.saturating_sub(1).saturating_sub(j)
            };
            if k < self.lo || self.hi.is_some_and(|h| k > h) {
                continue;
            }
            // The acceptance test compares against the pmf, with the envelope held
            // `margin` above it so the ratio can never exceed one however the pmf
            // rounds. The sampler is then as accurate as the density itself — no
            // better, and no worse.
            if unit(rng) * self.g(k) * (1.0 + self.margin) <= pmf(k) {
                return k;
            }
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

/// `Gamma(shape, 1)` by Marsaglia–Tsang, with the boost for `shape < 1`; `None` when
/// it, or the normal inside it, exhausts `MAX_REJECTIONS`.
fn std_gamma(rng: &mut dyn Rng, shape: f64) -> Option<f64> {
    if shape < 1.0 {
        let g = std_gamma(rng, shape + 1.0)?;
        return Some(g * libm::pow(unit_open(rng), 1.0 / shape));
    }
    let d = shape - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    for _ in 0..MAX_REJECTIONS {
        let x = std_normal(rng)?;
        let v = 1.0 + c * x;
        if v <= 0.0 {
            continue;
        }
        let v = v * v * v;
        let u = unit_open(rng);
        if marsaglia_tsang_accepts(u, x, d, v) {
            return Some(d * v);
        }
    }
    None
}

/// The acceptance test of Marsaglia–Tsang, `ln u < x²/2 + d − d·v + d·ln v`: strict,
/// as the method states it, so a candidate exactly on the boundary is rejected.
fn marsaglia_tsang_accepts(u: f64, x: f64, d: f64, v: f64) -> bool {
    libm::log(u) < 0.5 * x * x + d - d * v + d * (libm::log(v))
}

// --- built-in operations -------------------------------------------------

/// The numeric value of an `Int` or a `Float`; the `Num` constraint guarantees
/// nothing else reaches here.
fn numeric(v: &Value<'_>) -> f64 {
    match v {
        Value::Int(n) => *n as f64,
        Value::Float(x) => x.get(),
        _ => unreachable!("`Num` guarantees a numeric value"),
    }
}

/// `log(x)` of a probability or a weight: `-inf` at zero, and never `NaN` for a
/// negative argument, which can only be a rounding residue of `1 - p`.
fn ln_or_neg_inf(x: f64) -> f64 {
    libm::log(x.max(0.0))
}

impl<'p> Builtin<'p> {
    /// The log density (continuous) or log probability (discrete) of `v`, or K0514
    /// naming the distribution and the value when the formula has no answer there.
    /// A value outside the support — including `±∞` — gives `-inf` (§ 4.9).
    ///
    /// Only `Beta` and `Gamma` can fail, and only at extreme parameters: their
    /// formulas add `lgamma` terms that overflow to `inf` against a logarithmic term
    /// that overflows to `-inf`, so `Beta(MAX, MAX).log_prob(0.5)` is `inf - inf`
    /// (stage 2 spec § 3.3). The other formulas never meet an infinity of each sign.
    pub fn log_prob(&self, v: &Value<'p>) -> Result<f64, Undefined> {
        defined(self.log_density(v), || {
            format!(
                "`log_prob` от `{}` в {:?} не определено",
                self.signature(),
                numeric(v)
            )
        })
    }

    /// The formula behind [`Builtin::log_prob`], unchecked. The discrete
    /// distributions use it directly for their pmf: no term of theirs reaches an
    /// infinity, so it cannot be `NaN` there.
    fn log_density(&self, v: &Value<'p>) -> f64 {
        if let Value::Float(x) = v {
            if !x.get().is_finite() {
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
                Value::Int(k) if k >= lo && k <= hi => {
                    no_negative_zero(-(libm::log(int_span(*lo, *hi) as f64)))
                }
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
                    k * libm::log(*lambda) - lambda - lgamma(k + 1.0)
                }
                _ => f64::NEG_INFINITY,
            },
            Builtin::Normal(mu, sigma) => {
                let z = (numeric(v) - mu) / sigma;
                -0.5 * z * z - libm::log(*sigma) - 0.5 * libm::log(std::f64::consts::TAU)
            }
            Builtin::Uniform(a, b) => {
                let x = numeric(v);
                if x >= *a && x <= *b {
                    no_negative_zero(-log_width(*a, *b))
                } else {
                    f64::NEG_INFINITY
                }
            }
            Builtin::Beta(alpha, beta) => {
                let x = numeric(v);
                if x <= 0.0 || x >= 1.0 {
                    return f64::NEG_INFINITY;
                }
                (alpha - 1.0) * libm::log(x)
                    + (beta - 1.0) * libm::log(1.0 - x)
                    + lgamma(alpha + beta)
                    - lgamma(*alpha)
                    - lgamma(*beta)
            }
            Builtin::Gamma(shape, rate) => {
                let x = numeric(v);
                if x <= 0.0 {
                    return f64::NEG_INFINITY;
                }
                shape * libm::log(*rate) + (shape - 1.0) * libm::log(x) - rate * x - lgamma(*shape)
            }
            Builtin::Exponential(rate) => {
                let x = numeric(v);
                if x < 0.0 {
                    f64::NEG_INFINITY
                } else {
                    libm::log(*rate) - rate * x
                }
            }
        }
    }

    /// A draw, or K0514 when the algorithm gives no number at these parameters:
    /// `Beta(5e-324, 5e-324)` draws two gammas that both underflow to zero, and
    /// `0 / 0` is not a value (stage 2 spec § 3.3). Only the continuous samplers
    /// compute a `Float`; the others pick an `Int`, a `Bool` or a table entry.
    pub fn sample(&self, rng: &mut dyn Rng) -> Result<Value<'p>, Undefined> {
        Ok(match self {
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
                        return Ok(v.clone());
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
                let mode = (((*n as f64 + 1.0) * p).floor() as i64).clamp(0, *n);
                let pmf = |k: i64| libm::exp(self.log_density(&Value::Int(k)));
                let mean = *n as f64 * p;
                if mean.min(*n as f64 - mean) < 10.0 {
                    // A narrow distribution: the walk touches a handful of terms,
                    // and it consumes one uniform instead of three.
                    Value::Int(sample_outward(unit(rng), mode, 0, Some(*n), pmf))
                } else {
                    let sigma = (mean * (1.0 - p)).sqrt();
                    let envelope = Envelope::new(mode, sigma, *n as f64, 0, Some(*n), pmf, |k| {
                        if k >= *n {
                            0.0
                        } else {
                            (*n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p))
                        }
                    });
                    Value::Int(envelope.sample(rng, pmf))
                }
            }
            Builtin::Poisson(lambda) => {
                if *lambda < 30.0 {
                    // Knuth: multiply uniforms until the product drops below e^-λ.
                    let limit = libm::exp(-lambda);
                    let mut product = unit_open(rng);
                    let mut k = 0i64;
                    while product > limit {
                        product *= unit_open(rng);
                        k += 1;
                    }
                    Value::Int(k)
                } else {
                    // Above 30 the walk from the mode costs O(√λ) pmf evaluations
                    // per draw; the envelope costs about 1.28 attempts at any λ.
                    let pmf = |k: i64| libm::exp(self.log_density(&Value::Int(k)));
                    let envelope = Envelope::new(
                        lambda.floor() as i64,
                        lambda.sqrt(),
                        *lambda,
                        0,
                        None,
                        pmf,
                        |k| lambda / (k + 1) as f64,
                    );
                    Value::Int(envelope.sample(rng, pmf))
                }
            }
            Builtin::Normal(mu, sigma) => {
                let x = std_normal(rng).ok_or_else(|| self.exhausted())?;
                self.drawn(mu + sigma * x)?
            }
            // Interpolated rather than `a + (b - a) * u`: the width of a valid
            // range such as (-1.7e308, 1.7e308) overflows, while this form does
            // not.
            Builtin::Uniform(a, b) => self.drawn(lerp(*a, *b, unit(rng)))?,
            Builtin::Beta(alpha, beta) => {
                let x = std_gamma(rng, *alpha).ok_or_else(|| self.exhausted())?;
                let y = std_gamma(rng, *beta).ok_or_else(|| self.exhausted())?;
                self.drawn(x / (x + y))?
            }
            Builtin::Gamma(shape, rate) => {
                let g = std_gamma(rng, *shape).ok_or_else(|| self.exhausted())?;
                self.drawn(g / rate)?
            }
            Builtin::Exponential(rate) => self.drawn(-libm::log(unit_open(rng)) / rate)?,
        })
    }

    /// A drawn number as a value, or K0514 naming the distribution and its parameters.
    fn drawn(&self, x: f64) -> Result<Value<'p>, Undefined> {
        Value::float(x, || {
            format!(
                "`{}`: сэмплирование дало неопределённое значение",
                self.signature()
            )
        })
    }

    /// K0514 for a rejection sampler that exhausted `MAX_REJECTIONS`, naming the
    /// distribution and its parameters.
    fn exhausted(&self) -> Undefined {
        Undefined(format!(
            "`{}`: сэмплирование не дало числа — алгоритм отверг {MAX_REJECTIONS} \
             кандидатов подряд",
            self.signature()
        ))
    }

    /// The distribution as a program writes it, for a message. A `Categorical` needs
    /// the program to print its values, so it is named without them; no message that
    /// uses this one is about a `Categorical`.
    fn signature(&self) -> String {
        match numeric_args(self) {
            Some(args) => format!("{}({args})", self.name()),
            None => format!("{}(…)", self.name()),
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
                let log_p = no_negative_zero(-(libm::log(int_span(*lo, *hi) as f64)));
                Some((*lo..=*hi).map(|k| (Value::Int(k), log_p)).collect())
            }
            Builtin::Binomial(n, _) => Some(
                (0..=*n)
                    .map(|k| (Value::Int(k), self.log_density(&Value::Int(k))))
                    .collect(),
            ),
            _ => None,
        }
    }

    pub fn mean(&self) -> f64 {
        match self {
            Builtin::Bernoulli(p) => *p,
            // A row of weight zero cannot occur and takes no part, as in `weighted_mean`:
            // `inf · 0` would otherwise make the mean undefined.
            Builtin::Categorical(table) => table
                .iter()
                .filter(|(_, w)| *w > 0.0)
                .map(|(v, w)| numeric(v) * w)
                .sum(),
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
                    .filter(|(_, w)| *w > 0.0)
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
                // At `p = 1` only `true` (1.0) is ever drawn, but the plain
                // `q ≤ 1 − p` formula reduces to `q ≤ 0.0` there and answers
                // `0.0` at `q = 0` — a value of zero probability. That end was
                // wrong; guard it before the formula runs. The mirror case,
                // `p = 0`, was already right: `q ≤ 1 − p` is `q ≤ 1.0`, true for
                // every `q`, so it already answers `0.0` everywhere, including
                // at `q = 1`.
                //
                // Unreachable from a Kestrel program: `quantile` is not defined
                // on `Dist<Bool>` (the type checker rejects the call with
                // K0205), and `infer` over a `Bool` model does not come back
                // here either — `Enumerate` returns an `Exact` and the sampling
                // strategies an `Empirical`, and both answer through
                // `weighted_quantile`.
                // This guards `Builtin::quantile`'s own contract as a `pub`
                // method, not behaviour any program can reach — so its test is
                // a Rust unit test, not a Kestrel program.
                if *p >= 1.0 {
                    1.0
                } else if q <= 1.0 - p {
                    0.0
                } else {
                    1.0
                }
            }
            Builtin::Categorical(_) => {
                let support = self.support().expect("finite support");
                discrete_quantile(&support, q)
            }
            // Closed form in integers: `q · (hi − lo + 1)` in `f64` loses bits as
            // soon as the span passes 2^53, and the span may be the whole of i64.
            // No degenerate edge to guard, unlike `Binomial`: every value in
            // `lo..=hi` carries equal, positive probability.
            Builtin::UniformInt(lo, hi) => uniform_int_quantile(q, *lo, *hi),
            Builtin::Binomial(n, p) => {
                // `p = 0` or `p = 1` collapses the support to one point — 0 or
                // `n` — even though the *range* `0..=n` still has two ends. The
                // window walk below assumes both ends of the range it is given
                // are attainable (see `count_quantile`'s precondition), so these
                // two single-point distributions must be answered here, before
                // `lo = 0` or `hi = n` is ever handed in as if it had mass.
                if *p <= 0.0 {
                    return Some(0.0);
                }
                if *p >= 1.0 {
                    return Some(*n as f64);
                }
                if q >= 1.0 {
                    return Some(*n as f64);
                }
                let mean = *n as f64 * p;
                let mode = (((*n as f64 + 1.0) * p).floor() as i64).clamp(0, *n);
                count_quantile(
                    q,
                    mode,
                    (mean * (1.0 - p)).sqrt(),
                    0,
                    Some(*n),
                    |k| self.log_density(&Value::Int(k)),
                    |k| {
                        if k >= *n {
                            0.0
                        } else {
                            (*n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p))
                        }
                    },
                )
            }
            Builtin::Poisson(lambda) => {
                if q >= 1.0 {
                    return Some(f64::INFINITY);
                }
                // No degenerate case to guard here: construction enforces λ > 0
                // (`Builtin::poisson`), so `P(0) = e^-λ` is always strictly
                // positive and `count_quantile`'s `q ≤ 0` shortcut, which
                // returns `lo = 0`, is already answering an attainable value.
                count_quantile(
                    q,
                    lambda.floor() as i64,
                    lambda.sqrt(),
                    0,
                    None,
                    |k| self.log_density(&Value::Int(k)),
                    |k| lambda / (k + 1) as f64,
                )
            }
            Builtin::Normal(mu, sigma) => mu + sigma * norm_inv(q),
            Builtin::Uniform(a, b) => lerp(*a, *b, q),
            Builtin::Exponential(rate) => {
                if q >= 1.0 {
                    f64::INFINITY
                } else {
                    // `+ 0.0` turns `-0.0` into `0.0`: at `q = 0` the formula gives
                    // `-ln(1)/rate`, which is negative zero, and a loss printed as
                    // `-0.0` sends its reader looking for a sign error that is not
                    // there. Every other value is unchanged — adding zero is exact.
                    no_negative_zero(-libm::log(1.0 - q) / rate)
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
        let p = libm::exp(*log_p);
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
    pub fn exact(points: Vec<(Value<'p>, f64)>) -> Result<Self, Fault> {
        check_weights(&points)?;
        let mut table =
            aggregate(points).map_err(|message| Fault::new(codes::NOT_COMPARABLE, message))?;
        let log_z = logsumexp(&table.iter().map(|(_, w)| *w).collect::<Vec<_>>());
        some_weight(log_z)?;
        for (_, w) in table.iter_mut() {
            *w -= log_z;
        }
        Ok(Dist::Exact { table, log_z })
    }

    /// The result of a sampling strategy: keeps the points in sampling order and
    /// normalizes their weights; `log_z` is the evidence, when the strategy has
    /// one.
    pub fn empirical(points: Vec<(Value<'p>, f64)>, log_z: Option<f64>) -> Result<Self, Fault> {
        check_weights(&points)?;
        let total = logsumexp(&points.iter().map(|(_, w)| *w).collect::<Vec<_>>());
        some_weight(total)?;
        let points = points
            .into_iter()
            .map(|(v, w)| (v, w - total))
            .collect::<Vec<_>>();
        Ok(Dist::Empirical {
            points,
            log_z,
            ess: None,
        })
    }

    /// The result of a Markov chain: equal weights, no evidence, and an effective
    /// sample size the chain itself measured rather than one implied by weights
    /// that are all the same.
    pub fn chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Self, Fault> {
        check_weights(&points)?;
        let total = libm::log(points.len() as f64);
        let points = points
            .into_iter()
            .map(|(v, _)| (v, -total))
            .collect::<Vec<_>>();
        Ok(Dist::Empirical {
            points,
            log_z: None,
            ess: Some(ess),
        })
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

    /// Only a built-in computes a formula, so only it can fail; a table reads
    /// normalized weights, which are numbers or `-inf`.
    pub fn log_prob(&self, v: &Value<'p>) -> Result<f64, Undefined> {
        Ok(match self {
            Dist::Builtin(b) => b.log_prob(v)?,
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
        })
    }

    /// A draw; only a built-in sampler computes a number, so only it can fail.
    pub fn sample(&self, rng: &mut dyn Rng) -> Result<Value<'p>, Undefined> {
        match self {
            Dist::Builtin(b) => b.sample(rng),
            Dist::Exact { table, .. } => Ok(pick(table, rng)),
            Dist::Empirical { points, .. } => Ok(pick(points, rng)),
        }
    }

    /// `x`, the answer of the query `query` about this distribution, as a program
    /// value — or K0514 naming the query and the distribution (stage 2 spec § 3.2).
    /// `Categorical([(inf, 0.5), (-inf, 0.5)]).mean` is `inf - inf`, and it is here,
    /// not in each statistic, that such an answer is refused: everything that hands a
    /// statistic to the program — the query itself and the printing of a
    /// distribution — passes through this one door.
    pub fn defined(&self, query: &str, x: f64, program: &Program) -> Result<NotNan, Undefined> {
        NotNan::or_undefined(x, || {
            let of = match self {
                Dist::Builtin(b) => match print_builtin(b, program) {
                    Ok(text) => format!("`{text}`"),
                    Err(_) => format!("`{}`", b.name()),
                },
                _ => format!("{} распределения", self.kind()),
            };
            format!("`{query}` от {of} не определено")
        })
    }

    pub fn support_len(&self) -> Option<u128> {
        match self {
            Dist::Builtin(b) => b.support_len(),
            Dist::Exact { table, .. } => Some(table.len() as u128),
            Dist::Empirical { .. } => None,
        }
    }

    /// How many entries a `table` or `samples` query would build. Unlike
    /// `support_len` this answers for every kind, because `Empirical` has no
    /// support to speak of but does have points to copy — and a query that copies
    /// a million points is as expensive as one that invents them.
    pub fn query_len(&self) -> Option<u128> {
        match self {
            Dist::Builtin(b) => b.support_len(),
            Dist::Exact { table, .. } => Some(table.len() as u128),
            Dist::Empirical { points, .. } => Some(points.len() as u128),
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

    /// Whether this distribution can answer an **observation** of `value` at all
    /// (§ 7.2): K0513 when it cannot.
    ///
    /// A distribution of samples has no density: its points are atoms, and a continuous
    /// value almost never lands on one. Answering `-inf` would be arithmetically true and
    /// practically a trap — the model can never be satisfied, and what the user hears is
    /// «the posterior is undefined» (K0512) under a weighted strategy and *nothing at
    /// all* under `Forward`, which ignores observations. § 7.2 has promised a dedicated
    /// error since v0.1; it was never built, and no test asked for it through five plans.
    pub fn observable(&self, value: &Value<'p>) -> Result<(), Fault> {
        if matches!(self, Dist::Empirical { .. }) && value.contains_float() {
            return Err(Fault::new(
                codes::OBSERVE_EMPIRICAL_CONTINUOUS,
                "`observe` на эмпирическом непрерывном распределении не поддерживается: \
                 его точки — атомы, и плотности у него нет; наблюдайте встроенное \
                 распределение или сравнивайте значения через `condition`",
            ));
        }
        Ok(())
    }

    /// The log-density of an observation, or why there is none: K0513 from
    /// [`Dist::observable`], K0514 for a density with no value (stage 2 spec § 3.3) —
    /// never K0512, which a `NaN` weight used to turn into.
    pub fn observe_log_prob(&self, value: &Value<'p>) -> Result<f64, Fault> {
        self.observable(value)?;
        Ok(self.log_prob(value)?)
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
            Dist::Empirical {
                points,
                ess: Some(given),
                ..
            } => {
                let _ = points;
                Some(*given)
            }
            Dist::Empirical { points, .. } => {
                // `(Σw)² / Σw²`, the general form. With weights that sum to exactly one
                // it is the familiar `1 / Σw²`; with weights that sum to one only up to
                // the rounding of `exp(ln w)`, it is the form that still answers `n` for
                // `n` equal weights.
                let sum_sq = compensated_sum(points.iter().map(|(_, w)| libm::exp(2.0 * w)));
                let total = total_weight(points);
                Some(normalized(total * total, sum_sq))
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
            .map(|(v, log_p)| (v, libm::exp(log_p)))
            .collect()))
    }

    /// The weighted points of a sampling strategy, in sampling order; on `Exact`
    /// this is the table (§ 4.11).
    /// Whether `samples` applies at all — cheap, and needed *before* the
    /// materialization guard: a built-in distribution has no points at any size, so
    /// answering "the table is too large" there would send the reader to shrink
    /// something that would never have worked.
    pub fn has_samples(&self) -> bool {
        !matches!(self, Dist::Builtin(_))
    }

    pub fn samples(&self) -> Option<Vec<(Value<'p>, f64)>> {
        match self {
            Dist::Builtin(_) => None,
            Dist::Exact { table, .. } => Some(
                table
                    .iter()
                    .map(|(v, log_p)| (v.clone(), libm::exp(*log_p)))
                    .collect(),
            ),
            Dist::Empirical { points, .. } => Some(
                points
                    .iter()
                    .map(|(v, log_w)| (v.clone(), libm::exp(*log_w)))
                    .collect(),
            ),
        }
    }
}

/// Every tabular distribution is built from weights that must be usable: a
/// `NaN` or `+∞` weight would poison normalization, an empty table has no
/// distribution, and a value that cannot be compared cannot be aggregated or
/// looked up. `-∞` is fine — it is a point with zero weight.
///
/// Each refusal has its own code. The strategies guard every weight where it is
/// formed, so from a program only the comparison can fail here; the others are
/// checked by the tests of this module (stage 2 spec § 3.6). An empty table would
/// come from a strategy that ran zero times — a bad strategy parameter, K0506.
fn check_weights(points: &[(Value<'_>, f64)]) -> Result<(), Fault> {
    if points.is_empty() {
        return Err(Fault::new(
            codes::BAD_PARAMETER,
            "распределение не может быть пустым",
        ));
    }
    for (v, w) in points {
        if w.is_nan() {
            return Err(Fault::new(
                codes::UNDEFINED,
                format!("вес выполнения не определён: у значения {v:?} вес NaN"),
            ));
        }
        if *w == f64::INFINITY {
            return Err(Fault::new(
                codes::BAD_PARAMETER,
                "вес выполнения должен быть числом или `-inf`, а не inf",
            ));
        }
        if !v.comparable() {
            return Err(Fault::new(
                codes::NOT_COMPARABLE,
                "значения этого вида нельзя сравнивать: функция или модель не может \
                 быть значением распределения",
            ));
        }
    }
    Ok(())
}

/// K0512 when the weights, already summed in log space, leave nothing: every
/// execution was rejected, so there is no posterior to normalize.
fn some_weight(log_total: f64) -> Result<(), Fault> {
    if log_total > f64::NEG_INFINITY {
        Ok(())
    } else {
        Err(Fault::new(
            codes::ZERO_LIKELIHOOD,
            "все выполнения получили нулевой вес",
        ))
    }
}

/// Sums the weights of equal values in log space and sorts the result.
fn aggregate<'p>(points: Vec<(Value<'p>, f64)>) -> Result<Vec<(Value<'p>, f64)>, BuildError> {
    // Sort first, then merge neighbours. The obvious version — scanning the table
    // built so far for an equal value — is quadratic: a million distinct values is
    // 5·10¹¹ comparisons, which does not look slow until it hangs. Plan 4's tests
    // never saw it because their supports held a handful of values.
    let mut table = points;
    for (v, _) in table.iter() {
        // Checked per value: a single non-comparable result would otherwise pass
        // through, since nothing would be compared against it.
        require(
            v.comparable(),
            "значения этого вида нельзя сравнивать: функция или модель не может \
             быть значением распределения",
        )?;
    }
    sort_table(&mut table)?;
    let mut merged: Vec<(Value<'p>, f64)> = Vec::with_capacity(table.len());
    for (v, w) in table {
        match merged.last_mut() {
            Some((u, acc)) if compare_values(u, &v) == Some(Ordering::Equal) => {
                *acc = logsumexp(&[*acc, w]);
            }
            // The representative of the zeros is `0.0` (stage 2 spec § 3.4).
            _ => merged.push((canonical(&v), w)),
        }
    }
    Ok(merged)
}

/// Categorical choice over log weights.
fn pick<'p>(points: &[(Value<'p>, f64)], rng: &mut dyn Rng) -> Value<'p> {
    let u = unit(rng);
    let mut acc = 0.0;
    let mut last = None;
    for (v, log_w) in points {
        let w = libm::exp(*log_w);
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
    // Once the sum is infinite the compensation is `inf - inf`: the plain sum is then
    // the IEEE answer — the infinity, or `NaN` when both of them were added.
    if sum.is_finite() {
        sum + compensation
    } else {
        sum
    }
}

/// The total weight, which § 7.2 says is one — and which in floating point is one only
/// to within rounding.
///
/// The weights are **stored as logarithms**, so even a producer that normalized them
/// exactly in linear space hands us `exp(ln w)`, and that round trip has error. The
/// consequence is observable: a posterior conditioned to a single point — `MH` with
/// `condition(x == 2)`, 48 states all holding 2 — reported a mean of
/// 2.000000000000001. A degenerate distribution's mean must be its value, with no
/// tolerance, so every weighted query divides by this total instead of assuming it.
///
/// Precondition: `points` is never empty and every weight already passed
/// `check_weights` — not `NaN`, and either finite or `-∞` — because the only callers
/// are the queries on an already-built `Dist`, and building one runs that check first.
/// Nothing here re-checks it: called on an empty slice this returns `0.0` (the fold's
/// starting value, vacuously), and there is no code path that reaches it with an
/// unvalidated weight to say what would happen instead.
fn total_weight(points: &[(Value<'_>, f64)]) -> f64 {
    compensated_sum(points.iter().map(|(_, log_w)| libm::exp(*log_w)))
}

/// Divides by the total weight when there is one to divide by. A total of zero means
/// every point was rejected, and the caller reports K0512 before reaching here; not
/// dividing keeps the answer a zero rather than turning it into `NaN`.
///
/// Precondition: in practice `total` is always a finite positive number, because a
/// `Dist` whose total weight is zero is exactly the all-rejected posterior that K0512
/// refuses to build — a query never reaches a `total_weight` of zero through the public
/// interface. The `total > 0.0 && total.is_finite()` guard is not decoration for a case
/// that happens; it is what makes the fallback well-defined *if* that invariant is ever
/// wrong: it returns `sum` itself rather than `NaN` or a panic, so a violated
/// precondition shows up as a wrong number to chase, not a crash.
fn normalized(sum: f64, total: f64) -> f64 {
    if total > 0.0 && total.is_finite() {
        sum / total
    } else {
        sum
    }
}

/// The weighted mean, computed **around the first value** rather than around zero.
///
/// `Σ wᵢxᵢ / Σ wᵢ` does not give `x` back when every value is `x`: each product `wᵢx`
/// rounds on its own, so the numerator is not exactly `x` times the denominator.
/// Measured: with five equal weights the answer for a constant 3 was not 3. Subtracting
/// the first value first makes every term of a degenerate distribution an exact zero, so
/// the mean is the value itself.
///
/// This is a deliberate trade, not a free improvement. Shifting sharpens the answer when
/// the values sit far from zero but close together — the degenerate case is the extreme
/// of that — because the differences summed are small compared to what a plain sum of
/// magnitudes would carry. It can lose the opposite way: if the first value is far
/// larger in magnitude than the spread of the rest, `base + normalized(offset, …)` adds
/// back a large number to a small one, and that final addition rounds off low bits of
/// the offset just as the unshifted sum would have rounded off low bits of the values.
/// A conditioned-to-a-point posterior is an ordinary inference result, not a corner
/// case, so getting it exactly right was worth that trade.
fn weighted_mean(points: &[(Value<'_>, f64)]) -> f64 {
    // An infinity that can occur decides the mean alone: that infinity, or no number
    // when both of them can (`inf - inf`). Shifting by an infinity would turn every
    // difference into `NaN`, so this is answered before any shifting.
    let occurs = |x: f64| possible(points).any(|(v, _)| v == x);
    match (occurs(f64::INFINITY), occurs(f64::NEG_INFINITY)) {
        (true, true) => return f64::NAN,
        (true, false) => return f64::INFINITY,
        (false, true) => return f64::NEG_INFINITY,
        (false, false) => {}
    }
    // The first finite value, whatever its weight: an impossible point adds an exact
    // zero to the offset, so it is as good a centre as any.
    let Some(base) = points
        .iter()
        .map(|(v, _)| numeric(v))
        .find(|x| x.is_finite())
    else {
        return 0.0;
    };
    let offset = compensated_sum(possible(points).map(|(x, w)| (x - base) * w));
    base + normalized(offset, total_weight(points))
}

fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
    let mean = weighted_mean(points);
    let sum = compensated_sum(possible(points).map(|(x, w)| {
        let d = x - mean;
        d * d * w
    }));
    normalized(sum, total_weight(points))
}

/// The points that can occur, as `(value, weight)`. A point of weight zero takes no
/// part in a moment, as it takes none in a quantile: `inf · 0` would turn a value
/// that cannot occur — a sample the observations rejected — into `NaN`.
fn possible<'a>(points: &'a [(Value<'_>, f64)]) -> impl Iterator<Item = (f64, f64)> + 'a {
    points
        .iter()
        .map(|(v, log_w)| (numeric(v), libm::exp(*log_w)))
        .filter(|(_, w)| *w > 0.0)
}

/// The generalized inverse CDF over weighted points: the smallest value whose
/// cumulative weight reaches `q` (§ 6).
fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
    let mut sorted: Vec<(f64, f64)> = points
        .iter()
        .map(|(v, log_w)| (numeric(v), libm::exp(*log_w)))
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
///
/// A summary computes statistics, and printing one with no answer is K0514, as asking
/// for it would be (stage 2 spec § 3.2) — never a `NaN` on the screen.
pub fn print_dist(d: &Dist<'_>, program: &Program) -> Result<String, Undefined> {
    const MAX_ROWS: usize = 20;
    Ok(match d {
        Dist::Builtin(b) => print_builtin(b, program)?,
        _ => {
            let table = match d.table() {
                Some(Ok(table)) => Some(table),
                // A table needs comparable values; without one fall back to the
                // summary, which does not aggregate.
                _ => None,
            };
            let header = header_line(d, program)?;
            match table {
                Some(table) if table.len() <= MAX_ROWS => {
                    let mut out = header;
                    out.push('\n');
                    out.push_str(&print_table(&table, program)?);
                    out
                }
                _ => {
                    let mut out = header;
                    out.push('\n');
                    out.push_str(&print_summary(d, program, MAX_ROWS)?);
                    out
                }
            }
        }
    })
}

/// The parameters of a built-in as a program writes them; `None` for `Categorical`,
/// whose values need the program to be printed.
fn numeric_args(b: &Builtin<'_>) -> Option<String> {
    Some(match b {
        Builtin::Bernoulli(p) => format!("{p:?}"),
        Builtin::Categorical(_) => return None,
        Builtin::UniformInt(lo, hi) => format!("{lo}, {hi}"),
        Builtin::Binomial(n, p) => format!("{n}, {p:?}"),
        Builtin::Poisson(lambda) => format!("{lambda:?}"),
        Builtin::Normal(mu, sigma) => format!("{mu:?}, {sigma:?}"),
        Builtin::Uniform(a, b) => format!("{a:?}, {b:?}"),
        Builtin::Beta(alpha, beta) => format!("{alpha:?}, {beta:?}"),
        Builtin::Gamma(shape, rate) => format!("{shape:?}, {rate:?}"),
        Builtin::Exponential(rate) => format!("{rate:?}"),
    })
}

/// A built-in prints as its constructor call. The values of a `Categorical` are
/// comparable, so no distribution hides among them and this never fails in
/// practice; the `Result` is what `print_value` returns.
fn print_builtin(b: &Builtin<'_>, program: &Program) -> Result<String, Undefined> {
    Ok(match (b, numeric_args(b)) {
        (_, Some(args)) => format!("{}({args})", b.name()),
        // A categorical prints as the list it was built from.
        (Builtin::Categorical(table), None) => {
            let rows = table
                .iter()
                .map(|(v, w)| Ok(format!("({}, {w:?})", print_value(v, program)?)))
                .collect::<Result<Vec<_>, Undefined>>()?;
            format!("Categorical([{}])", rows.join(", "))
        }
        (_, None) => unreachable!("only `Categorical` has no numeric arguments"),
    })
}

fn header_line(d: &Dist<'_>, program: &Program) -> Result<String, Undefined> {
    let mut header = match d {
        Dist::Exact { table, .. } => format!("точное распределение: {} значений", table.len()),
        Dist::Empirical { points, .. } => {
            let mut text = format!("выборочное распределение: n = {}", points.len());
            if let Some(ess) = d.ess() {
                let ess = d.defined("ess", ess, program)?.get();
                text.push_str(&format!(", ESS = {:.1}", ess));
            }
            text
        }
        Dist::Builtin(_) => unreachable!("handled by `print_dist`"),
    };
    if let Some(log_z) = d.log_evidence() {
        let log_z = d.defined("log_evidence", log_z, program)?.get();
        header.push_str(&format!(", log Z = {log_z:.4}"));
    }
    Ok(header)
}

/// `значение | вероятность | полоса`, twenty blocks wide at probability one.
fn print_table(table: &[(Value<'_>, f64)], program: &Program) -> Result<String, Undefined> {
    let labels = table
        .iter()
        .map(|(v, _)| print_value(v, program))
        .collect::<Result<Vec<String>, Undefined>>()?;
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
    Ok(out)
}

fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> Result<String, Undefined> {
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
                .map(|(v, log_w)| (v.clone(), libm::exp(*log_w)))
                .collect(),
        };
        let shown = table.len().min(max_rows);
        out.push_str(&print_table(&table[..shown], program)?);
        if table.len() > shown {
            out.push_str(&format!("  … и ещё {} значений\n", table.len() - shown));
        }
        return Ok(out);
    }
    let mean = d.defined("mean", d.mean(), program)?.get();
    // Checked before `max`: `f64::max` would quietly turn a `NaN` variance into 0.
    let variance = d.defined("variance", d.variance(), program)?.get();
    let sd = variance.max(0.0).sqrt();
    out.push_str(&format!("  среднее {mean:.4}, ст. отклонение {sd:.4}\n"));
    let quantiles = [0.05, 0.25, 0.5, 0.75, 0.95];
    let text = quantiles
        .iter()
        .map(|q| {
            let value = d.quantile(*q).expect("a numeric table has quantiles");
            let value = d.defined("quantile", value, program)?.get();
            Ok(format!("{:.0}% {value:.4}", q * 100.0))
        })
        .collect::<Result<Vec<String>, Undefined>>()?;
    out.push_str(&format!("  квантили {}\n", text.join(", ")));
    out.push_str(&histogram(&points, 20));
    Ok(out)
}

/// Twenty equal bins between the smallest and the largest value, with the
/// weights inside each bin added up.
fn histogram(points: &[(Value<'_>, f64)], bins: usize) -> String {
    let xs: Vec<(f64, f64)> = points
        .iter()
        .map(|(v, log_w)| (numeric(v), libm::exp(*log_w)))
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
// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
#[allow(clippy::disallowed_methods)]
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
        Value::Float(NotNan::new(x).expect("not NaN"))
    }

    fn close(got: f64, want: f64, tol: f64, what: &str) {
        assert!((got - want).abs() <= tol, "{what}: got {got}, want {want}");
    }

    /// `Poisson`'s pmf by the defining recurrence — `f(0) = e^-λ`,
    /// `f(k+1) = f(k)·λ/(k+1)` — independent of the lgamma-based `log_prob` the
    /// implementation itself calls (`count_quantile`'s pmf, `Envelope::new`'s
    /// pmf and ratio, and the `brute`/`check` helpers below that would otherwise
    /// share it too). Trustworthy as a reference up to λ = 100: each step
    /// multiplies by a freshly rounded ratio, so the *relative* error
    /// accumulated by the time the walk reaches `k` grows with the number of
    /// steps taken from zero — about `k` of them, and `k` is itself at most a
    /// few σ past λ for any query these tests make. At λ = 100 that is on the
    /// order of `100 · ε ≈ 2.2·10⁻¹⁴`, utterly negligible next to the
    /// half-count tolerance `count_quantiles_agree_with_brute_force` uses and
    /// the ulp-scale margins `the_envelope_dominates_the_pmf_everywhere` checks
    /// against. Past λ = 100 the walk from zero also costs more terms than is
    /// worth it here, so larger λ keeps sharing `log_prob` instead — the same
    /// boundary § 6.3 of the plan-5 design draws around reimplementing `lgamma`.
    fn poisson_pmf_by_recurrence(lambda: f64, k: i64) -> f64 {
        let mut f = (-lambda).exp();
        for j in 0..k {
            f *= lambda / (j + 1) as f64;
        }
        f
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
                d.log_prob(&v).unwrap().exp(),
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
                d.log_prob(&v).unwrap(),
                f64::NEG_INFINITY,
                "{} at {v:?} must be outside the support",
                d.name()
            );
        }
        // A degenerate Bernoulli keeps its impossible outcome at -inf, not NaN.
        assert_eq!(
            Builtin::bernoulli(1.0)
                .unwrap()
                .log_prob(&Value::Bool(false))
                .unwrap(),
            f64::NEG_INFINITY
        );
        assert_eq!(
            Builtin::binomial(3, 0.0)
                .unwrap()
                .log_prob(&int(0))
                .unwrap(),
            0.0
        );
        assert_eq!(
            Builtin::binomial(3, 0.0)
                .unwrap()
                .log_prob(&int(1))
                .unwrap(),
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
        close(d.log_prob(&int(1)).unwrap().exp(), 2.0 / 6.0, 1e-12, "p(1)");
        close(d.log_prob(&int(3)).unwrap().exp(), 4.0 / 6.0, 1e-12, "p(3)");
        assert_eq!(d.log_prob(&int(2)).unwrap(), f64::NEG_INFINITY);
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
        // Counts beyond 10^8 are refused because our own pmf is no longer
        // accurate there, not because they are unrepresentable.
        assert!(Builtin::poisson(1e300).is_err());
        assert!(Builtin::poisson(COUNT_LIMIT).is_ok());
        assert!(Builtin::poisson(COUNT_LIMIT * 1.000_001).is_err());
        assert!(Builtin::binomial(i64::MAX, 0.5).is_err());
        assert!(Builtin::binomial(COUNT_LIMIT as i64, 0.5).is_ok());
        assert!(Builtin::binomial(COUNT_LIMIT as i64 + 1, 0.5).is_err());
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
                let v = d.sample(&mut rng).expect("drawn");
                assert!(
                    d.log_prob(&v).unwrap() > f64::NEG_INFINITY,
                    "{} produced {v:?} outside its own support",
                    d.name()
                );
                sum += match v {
                    Value::Bool(b) => b as i64 as f64,
                    Value::Int(k) => k as f64,
                    Value::Float(x) => x.get(),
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
        assert!(
            d.log_prob(&int(5)).unwrap() <= 0.0,
            "tabular log_prob is ≤ 0"
        );
        assert_eq!(d.log_prob(&int(2)).unwrap(), f64::NEG_INFINITY);
        assert_eq!(d.ess(), None, "an exact table has no sample size");
        // `samples` on Exact is the table (§ 4.11).
        assert_eq!(d.samples().unwrap().len(), 2);
    }

    #[test]
    fn empirical_normalizes_and_reports_ess() {
        let points = vec![(int(1), 0.0), (int(2), 0.0), (int(1), 0.0)];
        let d = Dist::empirical(points, Some(1.5)).unwrap();
        // Equal weights: log_prob(1) = ln(2/3), log_prob(2) = ln(1/3).
        close(d.log_prob(&int(1)).unwrap().exp(), 2.0 / 3.0, 1e-12, "p(1)");
        close(d.log_prob(&int(2)).unwrap().exp(), 1.0 / 3.0, 1e-12, "p(2)");
        assert!(
            d.log_prob(&int(1)).unwrap() <= 0.0,
            "tabular log_prob is ≤ 0"
        );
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
            let want = d.log_prob(&int(1)).unwrap().exp();
            assert!(
                (want - 2.0 / 3.0).abs() < 1e-12,
                "{name}: the table itself says p(1) = {want}"
            );
            let mut rng = rng();
            let mut ones = 0;
            for _ in 0..n {
                if matches!(d.sample(&mut rng).expect("drawn"), Value::Int(1)) {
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
        close(d.log_prob(&int(1)).unwrap().exp(), 0.5, 1e-12, "p(1)");
        close(d.log_prob(&int(2)).unwrap().exp(), 0.5, 1e-12, "p(2)");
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
        close(
            skewed.log_prob(&int(1)).unwrap().exp(),
            1.0,
            1e-12,
            "p(1) ≈ 1",
        );
        let tiny = skewed.log_prob(&int(2)).unwrap();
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
            unrepresentable.log_prob(&int(2)).unwrap(),
            f64::NEG_INFINITY,
            "below 5e-324 of the largest weight the probability underflows"
        );
        close(
            unrepresentable.log_prob(&int(1)).unwrap().exp(),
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
        let log_p = d.log_prob(&int(0)).unwrap();
        close(
            log_p,
            -(64.0 * std::f64::consts::LN_2),
            1e-12,
            "log p = -64 ln 2",
        );
        assert!(d.variance().is_finite(), "variance must not overflow");
        // Both endpoints belong to the support, and draws land on both sides of
        // zero — a broken offset would collapse into one half.
        assert!(d.log_prob(&int(i64::MIN)).unwrap() > f64::NEG_INFINITY);
        assert!(d.log_prob(&int(i64::MAX)).unwrap() > f64::NEG_INFINITY);
        let mut rng = rng();
        let (mut negative, mut positive) = (0, 0);
        for _ in 0..1000 {
            match d.sample(&mut rng).expect("drawn") {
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
            match almost.sample(&mut rng).expect("drawn") {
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
                match d.sample(&mut rng).expect("drawn") {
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
                let want = d.log_prob(&int(k)).unwrap().exp();
                if want > 0.01 {
                    let got = *counts.get(&k).unwrap_or(&0) as f64 / n as f64;
                    // The count of one outcome is binomial, so four standard
                    // errors of that is the tolerance.
                    let tol = 4.0 * (want * (1.0 - want) / n as f64).sqrt();
                    close(got, want, tol, &format!("{} frequency at {k}", d.name()));
                }
            }
        }
        // The outward walk is now the small-parameter path, so it is tested where
        // it is used: its cost must stay a few standard deviations' worth of terms
        // rather than a walk from zero, and its draws must have the right mean.
        // Work is counted in pmf evaluations, not in elapsed time, which would be
        // flaky and satisfiable by waiting.
        let mut rng = rng();
        let draws = 200;
        for (d, mean, mode, sigma) in [
            (Builtin::poisson(25.0).unwrap(), 25.0, 25i64, 5.0),
            (Builtin::binomial(200, 0.02).unwrap(), 4.0, 4, 1.98),
        ] {
            let mut sum = 0.0;
            let mut worst_calls = 0usize;
            for _ in 0..draws {
                let mut calls = 0usize;
                let hi = match &d {
                    Builtin::Binomial(n, _) => Some(*n),
                    _ => None,
                };
                let k = sample_outward(unit(&mut rng), mode, 0, hi, |k| {
                    calls += 1;
                    d.log_prob(&int(k)).unwrap().exp()
                });
                worst_calls = worst_calls.max(calls);
                sum += k as f64;
            }
            assert!(
                (worst_calls as f64) < 20.0 * sigma,
                "{} took {worst_calls} pmf evaluations for one draw, σ = {sigma}",
                d.name()
            );
            close(
                sum / f64::from(draws),
                mean,
                4.0 * (d.variance() / f64::from(draws)).sqrt(),
                &format!("{} sample mean", d.name()),
            );
        }
    }

    /// Every tabular constructor rejects input that would poison normalization, and
    /// each refusal carries its own code: the driver reports the code it is handed,
    /// so a numeric failure stays K0514 instead of becoming "not comparable" (stage 2
    /// spec § 3.3). From a program only the comparison can fail — the strategies guard
    /// every weight where it is formed — so the other codes are held here (§ 3.6).
    #[test]
    fn tabular_constructors_reject_unusable_weights() {
        type Build = fn(Vec<(Value<'static>, f64)>) -> Result<Dist<'static>, Fault>;
        let code = |built: Result<Dist<'static>, Fault>| built.err().map(|f| f.code);
        let f: Value<'static> = Value::Builtin(kestrel_core::ir::PrimOp::Len);
        for (name, build) in [
            ("exact", Dist::exact as Build),
            ("empirical", |points| Dist::empirical(points, None)),
            ("chain", |points| Dist::chain(points, 1.0)),
        ] {
            assert_eq!(
                code(build(vec![])),
                Some(codes::BAD_PARAMETER),
                "{name}: empty"
            );
            let nan = build(vec![(int(1), 0.0), (int(2), f64::NAN)]).err();
            assert_eq!(
                nan.as_ref().map(|f| f.code),
                Some(codes::UNDEFINED),
                "{name}: NaN weight"
            );
            assert_eq!(
                nan.map(|f| f.message).as_deref(),
                Some("вес выполнения не определён: у значения 2 вес NaN"),
                "{name}: message"
            );
            assert_eq!(
                code(build(vec![(int(1), 0.0), (int(2), f64::INFINITY)])),
                Some(codes::BAD_PARAMETER),
                "{name}: +inf weight"
            );
            assert_eq!(
                code(build(vec![(int(1), 0.0), (f.clone(), 0.0)])),
                Some(codes::NOT_COMPARABLE),
                "{name}: function value"
            );
            // A zero-weight point beside a real one is fine.
            assert!(build(vec![(int(1), 0.0), (int(2), f64::NEG_INFINITY)]).is_ok());
        }
        // A chain has equal weights by construction, so only the weighted kinds can
        // lose all their mass — and that is the zero likelihood of K0512.
        for (name, build) in [
            ("exact", Dist::exact as Build),
            ("empirical", |points| Dist::empirical(points, None)),
        ] {
            assert_eq!(
                code(build(vec![(int(1), f64::NEG_INFINITY)])),
                Some(codes::ZERO_LIKELIHOOD),
                "{name}: no mass at all"
            );
        }
        // A function hidden inside a tuple is refused with the same code.
        let hidden: Value<'static> = Value::Tuple(Rc::new([int(1), f.clone()]));
        assert_eq!(
            code(Dist::exact(vec![(hidden, 0.0)])),
            Some(codes::NOT_COMPARABLE)
        );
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
        let log_p = wide.log_prob(&float(0.0)).unwrap();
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
            match wide.sample(&mut rng).expect("drawn") {
                Value::Float(x) => {
                    let x = x.get();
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
            match same_sign.sample(&mut rng).expect("drawn") {
                Value::Float(x) => {
                    let x = x.get();
                    assert!((1.0e307..=1.7e308).contains(&x), "sampled {x}");
                    assert!(
                        same_sign.log_prob(&float(x)).unwrap().is_finite(),
                        "a draw outside its own support: {x}"
                    );
                }
                other => panic!("expected a Float, got {other:?}"),
            }
        }
        // A half-width range keeps the straightforward path working.
        let ordinary = Builtin::uniform(-1.0, 3.0).unwrap();
        close(
            ordinary.log_prob(&float(0.0)).unwrap(),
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
            match d.sample(&mut rng).expect("drawn") {
                Value::Int(2) => {}
                other => panic!("drew {other:?}, which has no mass"),
            }
        }
        // The same for a table: only the point with weight can come out.
        let table =
            Dist::empirical(vec![(int(7), 0.0), (int(9), f64::NEG_INFINITY)], None).unwrap();
        for _ in 0..500 {
            match table.sample(&mut rng).expect("drawn") {
                Value::Int(7) => {}
                other => panic!("drew {other:?}, which has no mass"),
            }
        }
    }
    /// The envelope's whole claim is that it dominates the pmf everywhere. The
    /// proof is two lines of log-concavity, and this is the check: every `k`
    /// across a window of `mode ± 40σ` (see `check` for why), swept for `Poisson`
    /// at λ ∈ {30, 50, 100, 10³, 10⁴, 10⁶, 10⁸} and for `Binomial` at seven
    /// `(n, p)`: just above the envelope's own threshold, the symmetric case,
    /// both skews at a middle scale, and both skews at the count limit.
    #[test]
    fn the_envelope_dominates_the_pmf_everywhere() {
        /// `scale` is the parameter the pmf's big terms are built from: λ for
        /// `Poisson`, `n` for `Binomial`. It sets how accurately the pmf can be
        /// computed at all, and therefore how sharply domination can be checked.
        ///
        /// `g` is **recomputed here from the definition** — a flat top of width
        /// `⌈σ⌉` at `f(mode)` and two geometric tails, each a single ratio
        /// evaluated once at its edge — rather than by calling `Envelope::g`. Each
        /// tail is built by one multiplication/division per step outward from the
        /// edge, carrying the running value forward (the same recurrence
        /// `count_quantile` walks), never through `powi` and never through the
        /// method under test. That much is independent at every scale: a
        /// transcription error shared between `Envelope::new`/`g` and this test
        /// would have to be the same mistake made twice, independently, from the
        /// same prose.
        ///
        /// The `pmf` and `ratio` the caller passes in are a different matter, and
        /// **not always independent of the implementation**. At every scale
        /// except one below, `pmf` is `d.log_prob` — the very function
        /// `count_quantile` and the sampler call — and `ratio` is the same
        /// closed form `Builtin::sample`/`quantile` use. A bug shared between
        /// `log_prob`/that closed form and the envelope's own use of them would
        /// not be caught here. That sharing is not an oversight: no independent
        /// oracle for either exists at, say, λ = 10⁸ without reimplementing
        /// `lgamma` from scratch — the exact boundary § 6.3 of the plan-5 design
        /// draws around the pmf's own accuracy (its "layer 3": measured, and
        /// provably not provable without that reimplementation). Where an
        /// independent oracle *does* exist — `Poisson` at λ ≤ 100, via
        /// `poisson_pmf_by_recurrence` — it is used for both `pmf` and `ratio`
        /// below, so that part of the grid checks the envelope with nothing
        /// shared with the implementation at all.
        fn check(
            d: &Builtin<'static>,
            mode: i64,
            sigma: f64,
            scale: f64,
            hi: Option<i64>,
            pmf: impl Fn(i64) -> f64,
            ratio: impl Fn(i64) -> f64,
        ) {
            let envelope = Envelope::new(mode, sigma, scale, 0, hi, &pmf, &ratio);
            let margin = envelope.margin;
            let dominates = |k: i64, g: f64| {
                let f = pmf(k);
                // Exactly the property the sampler relies on: the acceptance test
                // divides by `g·(1 + margin)`, so that product must dominate the
                // pmf at every `k` — otherwise the ratio clips at one and that
                // `k` comes out too often. The margin is the envelope's own, not
                // a tolerance invented by the test.
                assert!(
                    f <= g * (1.0 + margin),
                    "{}: f({k}) = {f} exceeds the envelope {g} recomputed here \
                     with margin {margin}",
                    d.name()
                );
            };
            let s = sigma.ceil().max(1.0) as i64;
            let left = (mode - s).max(0);
            let right = match hi {
                Some(h) => (mode + s).min(h),
                None => mode + s,
            };
            // Swept over `mode ± 40σ` (clamped to the support) — the same window
            // `count_quantile` trusts, where the pmf is representable and
            // domination is worth checking; beyond it `f` underflows to exactly
            // zero, where 0 ≤ g holds trivially and there is nothing left to
            // find.
            let span = (40.0 * sigma) as i64 + 5;
            let from = (mode - span).max(0);
            let to = match hi {
                Some(h) => (mode + span).min(h),
                None => mode + span,
            };
            let f_mode = pmf(mode);
            for k in left.max(from)..=right.min(to) {
                dominates(k, f_mode);
            }
            // Right tail: g(k) = f(right)·ratio(right)^(k−right), carried forward
            // one factor at a time.
            if to > right {
                let r = ratio(right);
                let mut g = pmf(right);
                for k in (right + 1)..=to {
                    g *= r;
                    dominates(k, g);
                }
            }
            // Left tail: g(k) = f(left)·(1/ratio(left−1))^(left−k), carried
            // downward one factor at a time.
            if from < left {
                let r = ratio(left - 1);
                let mut g = pmf(left);
                let mut k = left - 1;
                while k >= from {
                    // A zero ratio means no mass extends below `left` at all (the
                    // support ends there); the envelope's own tail is then zero
                    // too, and it still dominates only because the pmf is zero
                    // there as well.
                    g = if r > 0.0 { g / r } else { 0.0 };
                    dominates(k, g);
                    k -= 1;
                }
            }
            // A dominating envelope has at least the mass of the distribution,
            // and an efficient one has little more.
            let total = envelope.total();
            assert!(
                (1.0..2.0).contains(&total),
                "{}: envelope mass {total} (expected between 1 and 2)",
                d.name()
            );
        }

        for lambda in [30.0, 50.0, 100.0, 1e3, 1e4, 1e6, COUNT_LIMIT] {
            let d = Builtin::poisson(lambda).unwrap();
            if lambda <= 100.0 {
                // The fully independent point on the grid: both `pmf` and
                // `ratio` come from the recurrence, sharing nothing with
                // `log_prob` or the closed-form ratio the implementation uses.
                check(
                    &d,
                    lambda.floor() as i64,
                    lambda.sqrt(),
                    lambda,
                    None,
                    |k| poisson_pmf_by_recurrence(lambda, k),
                    |k| {
                        poisson_pmf_by_recurrence(lambda, k + 1)
                            / poisson_pmf_by_recurrence(lambda, k)
                    },
                );
            } else {
                check(
                    &d,
                    lambda.floor() as i64,
                    lambda.sqrt(),
                    lambda,
                    None,
                    |k| d.log_prob(&int(k)).unwrap().exp(),
                    |k| lambda / (k + 1) as f64,
                );
            }
        }
        for (n, p) in [
            (34i64, 0.3),         // just above the envelope's own threshold
            (100, 0.5),           // symmetric
            (1000, 0.1),          // skewed toward 0
            (1000, 0.9),          // skewed toward n — the mirror
            (1_000_000, 0.5),     // symmetric, large n
            (100_000_000, 0.001), // skewed toward 0, at the count limit
            (100_000_000, 0.999), // skewed toward n, at the count limit
        ] {
            let d = Builtin::binomial(n, p).unwrap();
            let mean = n as f64 * p;
            let mode = (((n as f64 + 1.0) * p).floor() as i64).clamp(0, n);
            // `Binomial` has no independent oracle in this test — the same
            // boundary as `Poisson` above λ = 100, only there is no small-`n`
            // recurrence offered here either — so every case shares `log_prob`
            // and the closed-form ratio with the implementation.
            check(
                &d,
                mode,
                (mean * (1.0 - p)).sqrt(),
                n as f64,
                Some(n),
                |k| d.log_prob(&int(k)).unwrap().exp(),
                move |k| {
                    if k >= n {
                        0.0
                    } else {
                        (n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p))
                    }
                },
            );
        }
    }

    /// The point of the envelope is that its cost does not grow with the
    /// parameter. Work is counted in pmf evaluations, not in elapsed time: time
    /// would be flaky and could be satisfied by waiting.
    #[test]
    fn sampling_cost_does_not_grow_with_the_parameter() {
        for lambda in [30.0, 1e4, 1e6, COUNT_LIMIT] {
            let d = Builtin::poisson(lambda).unwrap();
            let calls = std::cell::Cell::new(0u64);
            let pmf = |k: i64| {
                calls.set(calls.get() + 1);
                d.log_prob(&int(k)).unwrap().exp()
            };
            let envelope = Envelope::new(
                lambda.floor() as i64,
                lambda.sqrt(),
                lambda,
                0,
                None,
                pmf,
                |k| lambda / (k + 1) as f64,
            );
            let before = calls.get();
            let mut rng = rng();
            let draws = 200;
            for _ in 0..draws {
                envelope.sample(&mut rng, pmf);
            }
            let per_draw = (calls.get() - before) as f64 / f64::from(draws);
            assert!(
                per_draw < 2.0,
                "λ = {lambda}: {per_draw} pmf evaluations per draw"
            );
        }
    }

    /// The window-and-recurrence quantile must agree with the definition — the
    /// smallest `k` whose cumulative probability reaches `q` — computed here by
    /// brute force over the whole support, which is affordable only because these
    /// parameters are small.
    #[test]
    fn count_quantiles_agree_with_brute_force() {
        fn brute(pmf: impl Fn(i64) -> f64, q: f64, hi: i64) -> f64 {
            if q <= 0.0 {
                return 0.0;
            }
            let mut acc = 0.0;
            for k in 0..=hi {
                acc += pmf(k);
                if acc >= q {
                    return k as f64;
                }
            }
            hi as f64
        }
        // Poisson at λ ≤ 100: checked against the recurrence above, which shares
        // nothing with `log_prob` — not the `lgamma` call, not its error. λ = 100
        // is the boundary itself, included rather than left just past the edge
        // of what this test actually exercises.
        for (lambda, hi) in [(3.0, 60i64), (29.9, 200), (100.0, 400)] {
            let d = Builtin::poisson(lambda).unwrap();
            for step in 0..=20 {
                let q = f64::from(step) / 20.0;
                // `q = 1` is the upper bound of the support, infinite for
                // `Poisson`; brute force cannot say that, so it is checked apart.
                if q >= 1.0 {
                    continue;
                }
                let got = d.quantile(q).unwrap();
                let want = brute(|k| poisson_pmf_by_recurrence(lambda, k), q, hi);
                assert!(
                    (got - want).abs() < 0.5,
                    "Poisson({lambda}): quantile({q}) = {got}, recurrence brute force \
                     says {want}"
                );
            }
        }

        // Poisson above that bound, and every `Binomial` case: checked against
        // `log_prob` itself, which is not independent of the implementation's own
        // pmf — but the walk's *accumulation order* still is. `brute` sums
        // ascending from zero; `count_quantile` sums outward from the mode; an
        // error that depends on the order of summation (rather than on the pmf's
        // own value) would show up as a disagreement here.
        let cases: Vec<(Builtin<'static>, i64)> = vec![
            (Builtin::poisson(200.0).unwrap(), 800),
            (Builtin::binomial(20, 0.3).unwrap(), 20),
            (Builtin::binomial(1000, 0.5).unwrap(), 1000),
            (Builtin::binomial(500, 0.01).unwrap(), 500),
        ];
        for (d, hi) in cases {
            for step in 0..=20 {
                let q = f64::from(step) / 20.0;
                if q >= 1.0 {
                    continue;
                }
                let got = d.quantile(q).unwrap();
                let want = brute(|k| d.log_prob(&int(k)).unwrap().exp(), q, hi);
                assert!(
                    (got - want).abs() < 0.5,
                    "{}: quantile({q}) = {got}, brute force says {want}",
                    d.name()
                );
            }
        }
        assert_eq!(
            Builtin::poisson(3.0).unwrap().quantile(1.0),
            Some(f64::INFINITY)
        );
        assert_eq!(
            Builtin::binomial(20, 0.3).unwrap().quantile(1.0),
            Some(20.0)
        );
        assert_eq!(Builtin::poisson(200.0).unwrap().quantile(0.0), Some(0.0));
    }

    /// At the top of the allowed range the quantile must answer without walking
    /// the whole distribution and without building anything: one `log_prob` for
    /// the window's edge, then multiplications.
    #[test]
    fn a_quantile_at_the_count_limit_is_cheap() {
        let d = Builtin::poisson(COUNT_LIMIT).unwrap();
        let median = d.quantile(0.5).unwrap();
        // The median of a Poisson is within a third of its mean (Chernoff).
        assert!(
            (median - COUNT_LIMIT).abs() < COUNT_LIMIT.sqrt() * 5.0,
            "median {median} is nowhere near λ = {COUNT_LIMIT}"
        );
        // Monotone, and the quartiles sit about ±0.674σ from the mean.
        let (lower, upper) = (d.quantile(0.25).unwrap(), d.quantile(0.75).unwrap());
        assert!(lower < median && median < upper);
        let sigma = COUNT_LIMIT.sqrt();
        for (q, want) in [(0.25, -0.6745), (0.75, 0.6745)] {
            let got = (d.quantile(q).unwrap() - COUNT_LIMIT) / sigma;
            assert!(
                (got - want).abs() < 0.01,
                "quantile({q}) sits at {got}σ, the normal approximation says {want}σ"
            );
        }
        // A huge `Binomial` answers too, and its quantile is inside the support.
        let b = Builtin::binomial(COUNT_LIMIT as i64, 0.5).unwrap();
        let m = b.quantile(0.5).unwrap();
        assert!((0.0..=COUNT_LIMIT).contains(&m) && (m - COUNT_LIMIT / 2.0).abs() < 1e5);
    }

    /// A distribution whose every point holds the same value has that value as its
    /// mean — exactly, with no tolerance — and zero variance.
    ///
    /// This is not a nicety. A posterior conditioned to a point is an ordinary result:
    /// `condition(x == 2)` on a two-point prior leaves `MH` with 48 states all holding
    /// 2, and the mean came out 2.000000000000001, because the weights are stored as
    /// logarithms and `Σ exp(ln w)` is one only to within rounding. Every chain length
    /// from one to a hundred is checked, so the test does not rest on the one length
    /// that happened to be used when the defect was found.
    #[test]
    fn a_degenerate_empirical_has_an_exact_mean_and_no_variance() {
        for n in 1..=100usize {
            let log_w = -(n as f64).ln();
            let points: Vec<(Value<'_>, f64)> = (0..n).map(|_| (Value::Int(3), log_w)).collect();
            let d = Dist::Empirical {
                points,
                log_z: None,
                ess: None,
            };
            assert_eq!(d.mean(), 3.0, "длина {n}: среднее не ровно 3");
            assert_eq!(d.variance(), 0.0, "длина {n}: дисперсия не ровно 0");
        }
    }

    /// `n` equal weights are `n` effective samples. The general form `(Σw)²/Σw²` says
    /// so for any scaling of the weights; the older `1/Σw²` said so only if they summed
    /// to exactly one, which stored logarithms cannot promise.
    #[test]
    fn n_equal_weights_are_n_effective_samples() {
        for n in 1..=100usize {
            let log_w = -(n as f64).ln();
            let points: Vec<(Value<'_>, f64)> = (0..n).map(|_| (Value::Int(1), log_w)).collect();
            let d = Dist::Empirical {
                points,
                log_z: None,
                ess: None,
            };
            let ess = d.ess().expect("`Empirical` reports an ESS");
            let want = n as f64;
            assert!(
                (ess - want).abs() <= 1e-9 * want,
                "длина {n}: ESS {ess}, ожидалось {want}"
            );
        }
    }

    /// `UniformInt`'s quantile is exact in integers, which matters once the span
    /// passes 2^53: the reference values below were computed with exact rational
    /// arithmetic outside this code.
    #[test]
    fn uniform_int_quantiles_are_exact_in_integers() {
        let cases: [(i64, i64, f64, f64); 8] = [
            (1, 6, 0.5, 3.0),
            (1, 6, 0.0, 1.0),
            (1, 6, 1.0, 6.0),
            (1, 6, 1.0 / 3.0, 2.0),
            (0, i64::MAX, 0.5, 4_611_686_018_427_387_903.0),
            (i64::MIN, i64::MAX, 0.5, -1.0),
            (i64::MIN, i64::MAX, 0.25, -4_611_686_018_427_387_905.0),
            (0, i64::MAX, 1e-300, 0.0),
        ];
        for (lo, hi, q, want) in cases {
            let got = Builtin::uniform_int(lo, hi).unwrap().quantile(q).unwrap();
            // The answer is a `Float`, so for a span above 2^53 it is the nearest
            // representable value to the exact index — never further.
            let ulp = want.abs() * f64::EPSILON;
            assert!(
                (got - want).abs() <= ulp,
                "quantile({q}) on [{lo}, {hi}] = {got}, exact index {want}"
            );
        }
        // Monotone across the full width, and always inside the support.
        let d = Builtin::uniform_int(i64::MIN, i64::MAX).unwrap();
        let mut previous = f64::NEG_INFINITY;
        for step in 0..=20 {
            let q = f64::from(step) / 20.0;
            let x = d.quantile(q).unwrap();
            assert!(x >= previous, "quantile is not monotone at {q}");
            assert!((i64::MIN as f64..=i64::MAX as f64).contains(&x));
            previous = x;
        }
    }
    /// The cases the quantile is most likely to get wrong: a `q` far below what a
    /// linear cumulative sum can resolve, the exact cumulative boundaries the
    /// downward walk decides on, and a mode sitting on the edge of the support.
    #[test]
    fn count_quantiles_at_their_edges() {
        // Deep in the lower tail, where a linear cumulative sum has no digits
        // left. The reference values were computed outside this code, by
        // accumulating the log-pmf upward from the window's edge.
        let wide = Builtin::poisson(1e6).unwrap();
        for (q, want) in [
            (1e-320, 961_976.0),
            (1e-300, 963_182.0),
            (1e-100, 978_802.0),
            (1e-20, 990_752.0),
            (1e-13, 992_660.0),
        ] {
            let got = wide.quantile(q).unwrap();
            assert_eq!(got, want, "quantile({q}) = {got}, want {want}");
        }
        // Exactly at a cumulative boundary: for Binomial(1, ½) the CDF is 0.5 at
        // k = 0, so the median is 0 and the next representable q is already 1.
        let coin = Builtin::binomial(1, 0.5).unwrap();
        assert_eq!(coin.quantile(0.5), Some(0.0));
        assert_eq!(coin.quantile(0.5 + f64::EPSILON), Some(1.0));
        assert_eq!(coin.quantile(1.0), Some(1.0));
        // A mode at the support's lower edge, where the flat piece is cut.
        let rare = Builtin::binomial(1000, 1e-4).unwrap();
        assert_eq!(rare.quantile(0.5), Some(0.0));
        let upper = rare.quantile(0.99).unwrap();
        assert!((1.0..=4.0).contains(&upper), "quantile(0.99) = {upper}");
        // And at the upper edge.
        let certain = Builtin::binomial(1000, 1.0 - 1e-4).unwrap();
        assert_eq!(certain.quantile(0.5), Some(1000.0));
        assert!(certain.quantile(0.01).unwrap() >= 996.0);
    }

    /// At `p = 0` or `p = 1`, `Binomial(n, p)` has exactly one attainable value —
    /// `0` or `n` — even though its *range* `0..=n` still has two ends. Every `q`
    /// must answer with that one point; naming the *other* end of the range would
    /// name a value of probability zero, the same mistake `discrete_quantile`
    /// exists to avoid for every other distribution.
    #[test]
    fn binomial_quantile_at_a_degenerate_p_names_the_only_attainable_value() {
        // p = 1: only n is ever drawn, so both q = 0 and q = 1 are n.
        let certain = Builtin::binomial(1000, 1.0).unwrap();
        assert_eq!(certain.quantile(0.0), Some(1000.0));
        assert_eq!(certain.quantile(1.0), Some(1000.0));
        // p = 0: only 0 is ever drawn, so both q = 0 and q = 1 are 0.
        let impossible = Builtin::binomial(1000, 0.0).unwrap();
        assert_eq!(impossible.quantile(0.0), Some(0.0));
        assert_eq!(impossible.quantile(1.0), Some(0.0));
        // An ordinary p in (0, 1): both 0 and n are attainable — P(0) = (1-p)^n
        // and P(n) = p^n are each strictly positive — so the plain range
        // endpoints are the right answer here, unlike the two cases above.
        let ordinary = Builtin::binomial(1000, 0.3).unwrap();
        assert_eq!(ordinary.quantile(0.0), Some(0.0));
        assert_eq!(ordinary.quantile(1.0), Some(1000.0));
    }

    /// `Bernoulli`'s degenerate ends, the same mistake as `Binomial`'s but with
    /// only one interior value to get wrong. Unreachable from a Kestrel program
    /// (`quantile` is not defined on `Dist<Bool>`; see the comment on
    /// `Builtin::quantile`), so this is the only coverage the guard gets.
    #[test]
    fn bernoulli_quantile_at_a_degenerate_p_names_the_only_attainable_value() {
        // p = 1: only `true` (1.0) is ever drawn, so both q = 0 and q = 1 are 1.
        let certain = Builtin::bernoulli(1.0).unwrap();
        assert_eq!(certain.quantile(0.0), Some(1.0));
        assert_eq!(certain.quantile(1.0), Some(1.0));
        // p = 0: only `false` (0.0) is ever drawn, so both q = 0 and q = 1 are 0.
        let impossible = Builtin::bernoulli(0.0).unwrap();
        assert_eq!(impossible.quantile(0.0), Some(0.0));
        assert_eq!(impossible.quantile(1.0), Some(0.0));
    }

    /// The envelope's piece masses must be the masses of its pieces — summed
    /// directly here, which is possible only because these supports are small.
    /// The shapes chosen are the ones where the support cuts the flat piece or
    /// ends a step past it, which is where an off-by-one would hide.
    ///
    /// The per-point value summed at each `k` is recomputed independently from
    /// the definition (flat top at `f(mode)`, geometric tails anchored at
    /// `e.left`/`e.right`, walked by one multiplication/division per step rather
    /// than `powi`) — never through `Envelope::g` — so this checks the cached
    /// `mass_*` fields against an outside computation, not against themselves.
    #[test]
    fn envelope_masses_match_a_direct_sum() {
        for (n, p) in [(10i64, 0.9), (10, 0.1), (12, 0.5), (40, 0.75)] {
            let d = Builtin::binomial(n, p).unwrap();
            let pmf = |k: i64| d.log_prob(&int(k)).unwrap().exp();
            let mean = n as f64 * p;
            let mode = (((n as f64 + 1.0) * p).floor() as i64).clamp(0, n);
            let ratio = move |k: i64| {
                if k >= n {
                    0.0
                } else {
                    (n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p))
                }
            };
            let e = Envelope::new(
                mode,
                (mean * (1.0 - p)).sqrt(),
                n as f64,
                0,
                Some(n),
                pmf,
                ratio,
            );
            // A second implementation of `g`, independent of `Envelope::g`: the
            // support here is at most 41 values, so the direct, unoptimized loop
            // (rather than item 2's incremental walk) costs nothing.
            let f_mode = pmf(mode);
            let g_independent = |k: i64| -> f64 {
                if k >= e.left && k <= e.right {
                    return f_mode;
                }
                if k > e.right {
                    let r = ratio(e.right);
                    let mut v = pmf(e.right);
                    for _ in 0..(k - e.right) {
                        v *= r;
                    }
                    return v;
                }
                let r = ratio(e.left - 1);
                if r <= 0.0 {
                    return 0.0;
                }
                let mut v = pmf(e.left);
                for _ in 0..(e.left - k) {
                    v /= r;
                }
                v
            };
            let mut flat = 0.0;
            let mut right = 0.0;
            let mut left = 0.0;
            for k in 0..=n {
                let g = g_independent(k);
                if k >= e.left && k <= e.right {
                    flat += g;
                } else if k > e.right {
                    right += g;
                } else {
                    left += g;
                }
            }
            assert!(
                (e.mass_flat - flat).abs() < 1e-12,
                "n = {n}, p = {p}: flat mass {} against {flat}",
                e.mass_flat
            );
            // The cached tail masses are meant to be the *infinite* geometric
            // series, not the part that happens to land inside `[0, n]` — the
            // support ends at `n`, but the geometric series the envelope's tail
            // describes does not, so the sum over the support is always the
            // smaller of the two, by exactly the mass beyond `n`. Comparing
            // against that truncated sum with `≥` alone (the previous version of
            // this test) could never catch a cached mass that was too heavy: any
            // `e.mass_right` at or above the true value would still pass.
            //
            // So the reference here is the closed form itself, `f(edge)·r/(1−r)`
            // — the standard sum of a geometric series — recomputed from `pmf`
            // and `ratio` evaluated fresh (not from `e`'s own cached `f_right`,
            // `ratio_right`, `f_left`, `ratio_left` fields), and pinned on both
            // sides.
            let tail_closed_form = |f_edge: f64, r: f64| -> f64 {
                if (0.0..1.0).contains(&r) {
                    f_edge * r / (1.0 - r)
                } else {
                    0.0
                }
            };
            let want_right = tail_closed_form(pmf(e.right), ratio(e.right));
            let want_left = tail_closed_form(pmf(e.left), {
                let r = ratio(e.left - 1);
                if r > 0.0 { 1.0 / r } else { 0.0 }
            });
            // Measured, not assumed: both sides evaluate `f_edge·r/(1−r)` from
            // the same `f_edge` and `r`, in the same order, so on this grid the
            // two call sites agreed to the bit for all four `(n, p)` pairs — the
            // difference printed as exactly `0.0` every time this was checked.
            // The tolerance below is kept a few ulp wide rather than tightened to
            // an exact-equality assert, since bit-for-bit agreement on identical
            // floating-point operations is usual but not a guarantee this test
            // should lean its whole weight on.
            let tol = 4.0 * f64::EPSILON;
            assert!(
                (e.mass_right - want_right).abs() <= tol && (e.mass_left - want_left).abs() <= tol,
                "n = {n}, p = {p}: cached tails {} and {} against the closed form's \
                 {want_right} and {want_left}",
                e.mass_right,
                e.mass_left
            );
            // The truncated sum over the support is still checked, but now only
            // as a sanity bound in the direction it can actually inform: the
            // infinite series is never smaller than the part of it landing
            // inside `[0, n]`.
            assert!(
                e.mass_right >= right - 1e-12 && e.mass_left >= left - 1e-12,
                "n = {n}, p = {p}: tails {} and {} against the truncated sums \
                 {right} and {left}",
                e.mass_right,
                e.mass_left
            );
            // Sampling covers the whole support, both ends included.
            let mut rng = rng();
            let mut seen = vec![false; (n + 1) as usize];
            for _ in 0..20_000 {
                let k = e.sample(&mut rng, pmf);
                assert!((0..=n).contains(&k), "sampled {k} outside [0, {n}]");
                seen[k as usize] = true;
            }
            for k in 0..=n {
                if pmf(k) > 1e-3 {
                    assert!(seen[k as usize], "n = {n}, p = {p}: never sampled {k}");
                }
            }
        }
    }
    /// The envelope's tails are computed with `powi`, which squares repeatedly.
    /// An independent route — exponentiating `ln f(edge) + d·ln r` — rounds
    /// differently, so agreeing with it means the tail is not systematically off
    /// (an exponent off by one would show here wherever `r` is far from 1).
    #[test]
    fn envelope_tails_agree_with_an_independent_computation() {
        for (n, p) in [(20i64, 0.5), (200, 0.1), (1000, 0.5)] {
            let d = Builtin::binomial(n, p).unwrap();
            let pmf = |k: i64| d.log_prob(&int(k)).unwrap().exp();
            let mean = n as f64 * p;
            let mode = (((n as f64 + 1.0) * p).floor() as i64).clamp(0, n);
            let ratio = move |k: i64| {
                if k >= n {
                    0.0
                } else {
                    (n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p))
                }
            };
            let e = Envelope::new(
                mode,
                (mean * (1.0 - p)).sqrt(),
                n as f64,
                0,
                Some(n),
                pmf,
                ratio,
            );
            // The ratio is a closed form; here it is checked against the pmf it
            // claims to describe, which is an independent route to the same
            // number. The tolerance is the pmf's own error at this scale —
            // `4·ε·n·ln n`, the same form the margin uses — because that is what
            // the comparison can resolve: at n = 1000 the pmf ratio differs from
            // the closed form by 1.2·10⁻¹², and `lgamma(1001)` is 5900.
            let pmf_error = 4.0 * f64::EPSILON * n as f64 * (n as f64).ln();
            for k in 0..n {
                let (from_pmf, closed) = (pmf(k + 1) / pmf(k), ratio(k));
                assert!(
                    (from_pmf - closed).abs() <= pmf_error * closed,
                    "n = {n}, p = {p}: ratio({k}) = {closed}, the pmf says {from_pmf}"
                );
            }
            // A margin large enough to swallow real errors would defeat its own
            // purpose; at these scales it is a few ulp.
            assert!(
                e.margin < 1e-9,
                "n = {n}, p = {p}: margin {} is too coarse to be a safety net",
                e.margin
            );
            for k in 0..=n {
                let got = e.g(k);
                if got == 0.0 || (e.left..=e.right).contains(&k) {
                    continue;
                }
                // The same value through logarithms: `f(edge)·r^d`.
                let (edge, r) = if k > e.right {
                    (e.right, e.ratio_right)
                } else {
                    (e.left, e.ratio_left)
                };
                let steps = f64::from(u32::try_from((k - edge).abs()).unwrap());
                let want = (pmf(edge).ln() + steps * r.ln()).exp();
                // Derived on both sides. The `powi` route carries `4·ε·d` (the
                // derivation is in `Envelope::new`). The log route computes
                // `exp(ln f(edge) + d·ln r)`: the exponent's absolute error is at
                // most `3u·|ln g|`, and `|ln g| ≤ 744.44` — the log of the smallest
                // subnormal — so the relative error is under `1117·ε`; 2048 covers
                // it with room. This assumes the platform's `ln` and `exp` are
                // within an ulp, which is usual but is not a guarantee this project
                // owns; a gross violation would show up here as a failure, which is
                // the other reason the check exists. The tolerance
                // tightens as `d` shrinks, so the test keeps its teeth where the
                // tail is short.
                let tolerance = 4.0 * f64::EPSILON * steps + 2048.0 * f64::EPSILON;
                assert!(
                    (got - want).abs() <= tolerance * want.max(f64::MIN_POSITIVE),
                    "n = {n}, p = {p}, k = {k}: powi gives {got}, logs give {want}, \
                     tolerance {tolerance}"
                );
            }
        }
    }

    /// A density whose formula meets an infinity of each sign is K0514 naming the
    /// distribution and the point — and an observation of it says the same, with its
    /// own code rather than the K0512 a `NaN` weight used to become (stage 2 spec
    /// § 3.3). The question an empirical distribution cannot answer keeps K0513.
    #[test]
    fn a_density_with_no_value_is_refused_by_name() {
        let max = f64::MAX;
        let beta = Dist::Builtin(Builtin::beta(max, max).unwrap());
        let refusal = Undefined(
            "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5 \
             не определено"
                .to_string(),
        );
        assert_eq!(beta.log_prob(&float(0.5)), Err(refusal.clone()));
        assert_eq!(
            beta.observe_log_prob(&float(0.5)),
            Err(Fault::from(refusal))
        );
        // Outside the support there is no formula to fail: `-inf`, as always.
        assert_eq!(beta.log_prob(&float(1.5)), Ok(f64::NEG_INFINITY));

        let gamma = Dist::Builtin(Builtin::gamma(max, max).unwrap());
        assert!(gamma.log_prob(&float(1.0)).is_err());

        let ordinary = Dist::Builtin(Builtin::beta(2.0, 3.0).unwrap());
        assert_eq!(
            ordinary.observe_log_prob(&float(0.5)),
            Ok(ordinary.log_prob(&float(0.5)).unwrap())
        );
        let sampled = Dist::empirical(vec![(float(0.5), 0.0)], None).unwrap();
        assert_eq!(
            sampled.observe_log_prob(&float(0.5)).map_err(|f| f.code),
            Err(codes::OBSERVE_EMPIRICAL_CONTINUOUS)
        );
        assert_eq!(sampled.observable(&int(1)), Ok(()));
    }

    /// Every constructor refuses a `NaN` parameter itself and names it (K0506 at the
    /// call). No program can reach this any more — `0.0 / 0.0` stops at the division
    /// (stage 2 spec § 3.6) — so the guard is held here, where `NaN` can be passed in.
    #[test]
    fn every_constructor_refuses_a_nan_parameter_by_name() {
        let nan = f64::NAN;
        let cases: Vec<(&str, Result<Builtin<'static>, BuildError>, &[&str])> = vec![
            (
                "Bernoulli",
                Builtin::bernoulli(nan),
                &["`Bernoulli`", "`p`"],
            ),
            (
                "Categorical",
                Builtin::categorical(&[(int(1), nan)]),
                &["`Categorical`", "вес"],
            ),
            (
                "Binomial",
                Builtin::binomial(10, nan),
                &["`Binomial`", "`p`"],
            ),
            ("Poisson", Builtin::poisson(nan), &["`Poisson`", "`λ`"]),
            ("Normal μ", Builtin::normal(nan, 1.0), &["`Normal`", "`μ`"]),
            ("Normal σ", Builtin::normal(0.0, nan), &["`Normal`", "`σ`"]),
            (
                "Uniform a",
                Builtin::uniform(nan, 1.0),
                &["`Uniform`", "`a`"],
            ),
            (
                "Uniform b",
                Builtin::uniform(0.0, nan),
                &["`Uniform`", "`b`"],
            ),
            ("Beta α", Builtin::beta(nan, 1.0), &["`Beta`", "`α`"]),
            ("Beta β", Builtin::beta(1.0, nan), &["`Beta`", "`β`"]),
            ("Gamma k", Builtin::gamma(nan, 1.0), &["`Gamma`", "`k`"]),
            (
                "Gamma rate",
                Builtin::gamma(1.0, nan),
                &["`Gamma`", "`rate`"],
            ),
            (
                "Exponential",
                Builtin::exponential(nan),
                &["`Exponential`", "`rate`"],
            ),
        ];
        for (what, built, names) in cases {
            let message = built.expect_err(what);
            for name in names {
                assert!(message.contains(name), "{what}: {message}");
            }
        }
        // The tabular results refuse a `NaN` weight the same way.
        assert!(Dist::exact(vec![(int(1), nan)]).is_err());
        assert!(Dist::empirical(vec![(int(1), nan)], None).is_err());
        assert!(Dist::chain(vec![(int(1), nan)], 1.0).is_err());
    }

    /// `Beta(5e-324, 5e-324)` draws two gammas that underflow to zero, and `0 / 0` is
    /// not a value: the sampler answers K0514 naming the distribution, where it used
    /// to hand the program a `NaN` (stage 2 spec § 3.2).
    #[test]
    fn a_sampler_with_no_number_refuses_by_name() {
        let d = Builtin::beta(5e-324, 5e-324).unwrap();
        let mut rng = rng();
        let refused = d.sample(&mut rng).expect_err("0 / 0");
        assert_eq!(
            refused.0,
            "`Beta(5e-324, 5e-324)`: сэмплирование дало неопределённое значение"
        );
        // Every draw of an ordinary distribution is still a value.
        let ordinary = Builtin::beta(2.0, 3.0).unwrap();
        for _ in 0..100 {
            assert!(ordinary.sample(&mut rng).is_ok());
        }
    }

    fn program() -> Program {
        Program {
            enums: vec![],
            globals: vec![],
            main: kestrel_core::ir::Expr::Ret(kestrel_core::ir::Atom::Lit(
                kestrel_syntax::ast::Lit::Unit,
            )),
        }
    }

    /// A statistic with no answer is refused at the one door it passes to become a
    /// value, and the message names the query and the distribution.
    #[test]
    fn a_statistic_with_no_answer_is_refused_by_name() {
        let p = program();
        let d = Dist::Builtin(
            Builtin::categorical(&[(float(f64::INFINITY), 0.5), (float(f64::NEG_INFINITY), 0.5)])
                .unwrap(),
        );
        assert!(d.mean().is_nan(), "the statistic itself stays a plain f64");
        let refused = d.defined("mean", d.mean(), &p).expect_err("inf - inf");
        assert_eq!(
            refused.0,
            "`mean` от `Categorical([(-inf, 0.5), (inf, 0.5)])` не определено"
        );
        let sampled = Dist::empirical(vec![(int(1), 0.0)], None).unwrap();
        let refused = sampled.defined("ess", f64::NAN, &p).expect_err("NaN");
        assert_eq!(
            refused.0,
            "`ess` от выборочного распределения не определено"
        );
        assert_eq!(sampled.defined("ess", 1.0, &p).map(NotNan::get), Ok(1.0));
    }

    /// Printing a summary computes the mean, and a mean of `inf` and `-inf` stops the
    /// printing with K0514 instead of showing `NaN` (stage 2 spec § 3.2). The same
    /// values in a small table print, because a table computes no statistic.
    #[test]
    fn printing_a_summary_with_no_mean_is_refused() {
        let p = program();
        let mut points: Vec<(Value<'static>, f64)> =
            (0..30).map(|i| (float(f64::from(i)), 0.0)).collect();
        points.push((float(f64::INFINITY), 0.0));
        points.push((float(f64::NEG_INFINITY), 0.0));
        let wide = Dist::empirical(points, None).unwrap();
        let refused = print_dist(&wide, &p).expect_err("no mean");
        assert!(refused.0.contains("`mean`"), "{}", refused.0);
        let small = Dist::empirical(
            vec![(float(f64::INFINITY), 0.0), (float(f64::NEG_INFINITY), 0.0)],
            None,
        )
        .unwrap();
        let text = print_dist(&small, &p).expect("a table needs no statistic");
        assert!(text.contains("-inf") && !text.contains("NaN"), "{text}");
    }

    /// The zeros are one value in every canonical table, kept as `0.0` whichever came
    /// first (stage 2 spec § 3.4), and `log_prob` finds that row from either zero.
    #[test]
    fn the_zeros_merge_into_one_row_of_zero() {
        let p = program();
        for items in [
            vec![(float(-0.0), 0.5), (float(0.0), 0.5)],
            vec![(float(0.0), 0.5), (float(-0.0), 0.5)],
            vec![(float(-0.0), 1.0)],
        ] {
            let d = Dist::Builtin(Builtin::categorical(&items).unwrap());
            assert_eq!(print_dist(&d, &p).unwrap(), "Categorical([(0.0, 1.0)])");
            assert_eq!(d.log_prob(&float(-0.0)).unwrap(), 0.0);
            let exact = Dist::exact(items.iter().map(|(v, _)| (v.clone(), 0.0)).collect()).unwrap();
            let table = exact.table().unwrap().unwrap();
            assert_eq!(table.len(), 1);
            assert_eq!(print_value(&table[0].0, &p).unwrap(), "0.0");
            assert_eq!(exact.log_prob(&float(-0.0)).unwrap(), 0.0);
        }
    }

    /// A generator that replays the uniforms it is given and panics past their end, so
    /// a sampler under test can neither take more draws than the case allows nor
    /// reject forever. Each uniform must be a multiple of `2⁻⁵³`, the grid `unit`
    /// produces, and comes back from `unit` bit for bit.
    struct Script(std::collections::VecDeque<u64>);

    impl Script {
        fn of(units: &[f64]) -> Script {
            Script(
                units
                    .iter()
                    .map(|u| ((u * (1u64 << 53) as f64) as u64) << 11)
                    .collect(),
            )
        }
    }

    impl rand_core::TryRng for Script {
        type Error = std::convert::Infallible;

        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            unreachable!("the samplers draw only `next_u64`")
        }

        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            Ok(self
                .0
                .pop_front()
                .expect("the sampler drew past its script"))
        }

        fn try_fill_bytes(&mut self, _: &mut [u8]) -> Result<(), Self::Error> {
            unreachable!("the samplers draw only `next_u64`")
        }
    }

    fn as_int(v: &Value<'_>) -> i64 {
        match v {
            Value::Int(n) => *n,
            _ => panic!("an Int was expected"),
        }
    }

    /// The polar method takes the point strictly inside the unit circle and away from
    /// its centre: at `s = 0` and at `s = 1` it draws again, and the answer comes from
    /// the next pair.
    #[test]
    fn the_polar_method_rejects_the_centre_and_the_circle() {
        let want = 0.5 * (-2.0 * libm::log(0.25) / 0.25).sqrt();
        // (0.5, 0.5) is the centre, s = 0; (0.0, 0.5) is (-1, 0), s = 1.
        for first in [[0.5, 0.5], [0.0, 0.5]] {
            let mut rng = Script::of(&[first[0], first[1], 0.75, 0.5]);
            assert_eq!(
                std_normal(&mut rng).map(f64::to_bits),
                Some(want.to_bits()),
                "{first:?}"
            );
            assert!(rng.0.is_empty(), "both pairs are drawn");
        }
    }

    /// A rejection sampler that exhausts its bound gives no number: K0514 naming the
    /// distribution and its parameters, never a panic (stage 2 spec § 3.1 p. 6). One
    /// round fewer and the same script still yields a draw, so the bound is exactly
    /// `MAX_REJECTIONS` rounds.
    #[test]
    fn an_exhausted_rejection_sampler_is_refused_by_name() {
        let refused = |sig: &str| {
            Err(Undefined(format!(
                "`{sig}`: сэмплирование не дало числа — алгоритм отверг \
                 {MAX_REJECTIONS} кандидатов подряд"
            )))
        };
        // The draw as its bits, so a refusal and a number compare in one assertion.
        let drawn = |r: Result<Value<'_>, Undefined>| {
            r.map(|v| match v {
                Value::Float(x) => x.get().to_bits(),
                _ => panic!("a Float was expected"),
            })
        };
        let script = |rounds: &[(usize, &[f64])]| {
            let units: Vec<f64> = rounds
                .iter()
                .flat_map(|(n, round)| round.repeat(*n))
                .collect();
            Script::of(&units)
        };
        // The polar method: (0.5, 0.5) is the centre of the circle, rejected every
        // round; (0.75, 0.5) is accepted.
        let centre: &[f64] = &[0.5, 0.5];
        let normal = Builtin::normal(0.0, 1.0).unwrap();
        let mut rng = script(&[(MAX_REJECTIONS, centre)]);
        assert_eq!(drawn(normal.sample(&mut rng)), refused("Normal(0.0, 1.0)"));
        assert!(rng.0.is_empty(), "every round is drawn");
        let mut rng = script(&[(MAX_REJECTIONS - 1, centre), (1, &[0.75, 0.5])]);
        let want = 0.5 * (-2.0 * libm::log(0.25) / 0.25).sqrt();
        assert_eq!(drawn(normal.sample(&mut rng)), Ok(want.to_bits()));
        assert!(rng.0.is_empty(), "the last round accepts");

        // Marsaglia–Tsang: the polar point (-0.0001, 0) gives x ≈ -6.07, so
        // `1 + c·x = 1 + x/√(9d)` is negative at every shape below 4.4 and the
        // candidate is rejected; the point
        // (0, 0.5) gives x = 0, v = 1, which `u = ½` accepts with the draw `d`.
        let negative: &[f64] = &[0.49995, 0.5];
        let gamma = Builtin::gamma(1.0, 1.0).unwrap();
        let mut rng = script(&[(MAX_REJECTIONS, negative)]);
        assert_eq!(drawn(gamma.sample(&mut rng)), refused("Gamma(1.0, 1.0)"));
        assert!(rng.0.is_empty(), "every candidate is drawn");
        let mut rng = script(&[(MAX_REJECTIONS - 1, negative), (1, &[0.5, 0.75, 0.5])]);
        assert_eq!(
            drawn(gamma.sample(&mut rng)),
            Ok((1.0 - 1.0 / 3.0_f64).to_bits())
        );
        assert!(rng.0.is_empty(), "the last candidate is accepted");
        // The normal inside Marsaglia–Tsang is refused the same way.
        let mut rng = script(&[(MAX_REJECTIONS, centre)]);
        assert_eq!(drawn(gamma.sample(&mut rng)), refused("Gamma(1.0, 1.0)"));
        // The boost for `shape < 1` draws `Gamma(shape + 1)` first.
        let small = Builtin::gamma(0.5, 2.0).unwrap();
        let mut rng = script(&[(MAX_REJECTIONS, negative)]);
        assert_eq!(drawn(small.sample(&mut rng)), refused("Gamma(0.5, 2.0)"));
        // `Beta` draws two gammas, and either may be the one refused.
        let beta = Builtin::beta(2.0, 3.0).unwrap();
        let mut rng = script(&[(MAX_REJECTIONS, negative)]);
        assert_eq!(drawn(beta.sample(&mut rng)), refused("Beta(2.0, 3.0)"));
        let mut rng = script(&[(1, &[0.5, 0.75, 0.5]), (MAX_REJECTIONS, negative)]);
        assert_eq!(drawn(beta.sample(&mut rng)), refused("Beta(2.0, 3.0)"));
        assert!(rng.0.is_empty(), "the second gamma is drawn to exhaustion");
    }

    /// Marsaglia–Tsang accepts strictly below its bound: at `x = 0`, `v = 1` the bound
    /// is `0 + d − d + 0 = 0`, so `u = 1` (`ln u = 0`) is rejected and `u = ½` is not.
    #[test]
    fn marsaglia_tsang_accepts_strictly_below_its_bound() {
        assert!(!marsaglia_tsang_accepts(1.0, 0.0, 2.0, 1.0));
        assert!(marsaglia_tsang_accepts(0.5, 0.0, 2.0, 1.0));
        // `x²/2` raises the bound and `−d·v + d·ln v` lowers it: against ln ½ ≈ −0.69
        // the bound is ≈ 0.46 at (x, v) = (1, 1.2) and ≈ −1.80 at (0, 3).
        assert!(marsaglia_tsang_accepts(0.5, 1.0, 2.0, 1.2));
        assert!(!marsaglia_tsang_accepts(0.5, 0.0, 2.0, 3.0));
    }

    /// The crossover of `count_quantile` lies strictly below `10⁻¹²`.
    #[test]
    fn the_log_space_walk_starts_strictly_below_the_crossover() {
        assert!(!in_log_space(1e-12));
        assert!(in_log_space(9.99e-13));
        assert!(!in_log_space(0.5));
    }

    /// The envelope is the mode's height on `[left, right]`, edges included, and a
    /// geometric tail beyond each edge. At the edges themselves the pmf is lower than at
    /// the mode, so a tail that started one step early would be visible.
    #[test]
    fn the_envelope_is_flat_up_to_and_including_its_edges() {
        let (n, p) = (40i64, 0.75);
        let d = Builtin::binomial(n, p).unwrap();
        let pmf = |k: i64| d.log_prob(&int(k)).unwrap().exp();
        let ratio = move |k: i64| (n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p));
        let mode = 30;
        let e = Envelope::new(
            mode,
            (n as f64 * p * (1.0 - p)).sqrt(),
            n as f64,
            0,
            Some(n),
            pmf,
            ratio,
        );
        assert!(pmf(e.left) < pmf(mode) && pmf(e.right) < pmf(mode));
        assert_eq!(e.g(e.left), pmf(mode));
        assert_eq!(e.g(mode), pmf(mode));
        assert_eq!(e.g(e.right), pmf(mode));
        close(
            e.g(e.right + 1),
            pmf(e.right) * ratio(e.right),
            1e-15,
            "right tail",
        );
        close(
            e.g(e.left - 1),
            pmf(e.left) / ratio(e.left - 1),
            1e-15,
            "left tail",
        );
    }

    /// A categorical draw is `u < acc`: a uniform exactly on the boundary between two
    /// values belongs to the second.
    #[test]
    fn a_uniform_on_a_categorical_boundary_picks_the_next_value() {
        let d = Builtin::categorical(&[(int(1), 1.0), (int(2), 1.0)]).unwrap();
        assert_eq!(as_int(&d.sample(&mut Script::of(&[0.5])).unwrap()), 2);
        assert_eq!(as_int(&d.sample(&mut Script::of(&[0.0])).unwrap()), 1);
    }

    /// A narrow `Binomial` walks outward from its mode `⌊(n + 1)p⌋`, so the smallest
    /// uniform lands there: for `Binomial(2, 0.4)` that is `1`, the most probable count
    /// (`⌊np⌋` would be `0`).
    #[test]
    fn a_narrow_binomial_walks_out_from_its_mode() {
        let d = Builtin::binomial(2, 0.4).unwrap();
        assert_eq!(as_int(&d.sample(&mut Script::of(&[0.0])).unwrap()), 1);
    }

    /// A sum that reaches an infinity is that infinity, not the `NaN` of its own
    /// compensation term, and a sum of both infinities has no value.
    #[test]
    fn a_compensated_sum_keeps_the_ieee_infinities() {
        let sum = |xs: &[f64]| compensated_sum(xs.iter().copied());
        assert_eq!(sum(&[1.0, f64::INFINITY]), f64::INFINITY);
        assert_eq!(sum(&[f64::NEG_INFINITY, 1.0]), f64::NEG_INFINITY);
        assert_eq!(sum(&[f64::MAX, f64::MAX]), f64::INFINITY);
        assert!(sum(&[f64::INFINITY, f64::NEG_INFINITY]).is_nan());
        assert_eq!(sum(&[0.1, 0.2, 0.3]), 0.6);
    }
}
