//! Numerics the distributions need (plan-4 spec § 4, § 6). Everything here is
//! implemented from series and iterations rather than from tables of magic
//! constants, so every value can be checked against an independent reference.

use crate::error::Undefined;

/// `log(Γ(x))` for `x > 0` — Lanczos approximation, g = 7, 9 coefficients.
///
/// Distribution parameters are validated before a `Dist` exists, and the prelude
/// `lgamma` answers `±0` and negative arguments itself (stage 2 spec § 4.1), so `x`
/// is always positive and the reflection formula is not needed.
pub fn lgamma(x: f64) -> f64 {
    debug_assert!(x > 0.0, "lgamma is only defined here for x > 0");
    if x.is_infinite() {
        return f64::INFINITY;
    }
    // Below ½ the series loses `x` itself: it is evaluated at `x - 1`, and `x - 1 + 1`
    // keeps only the bits of `x` above `2^-53`, so `lgamma(1e-10)` was off in the
    // seventh digit and anything below `1e-16` gave `inf` (`G[1] / 0`) instead of
    // about `-ln x`. `Γ(x) = Γ(x + 1) / x` moves the argument into `[1, 1.5)`, where
    // the series is exact enough, and `ln x` is computed from `x` without rounding.
    if x < 0.5 {
        return lgamma(x + 1.0) - libm::log(x);
    }
    // Γ(1) = Γ(2) = 1 exactly. The series is accurate but not exact there, and
    // these two points carry the binomial coefficients of small counts, where a
    // stray 1e-16 would leave an `Enumerate` table summing to just under one.
    if x == 1.0 || x == 2.0 {
        return 0.0;
    }
    // Stirling's series is both faster and accurate enough once x is large.
    if x > 1e8 {
        return stirling_lgamma(x);
    }
    // Lanczos coefficients for g = 7, written in the shortest form that round
    // trips through f64.
    const G: [f64; 9] = [
        0.9999999999998099,
        676.5203681218851,
        -1259.1392167224028,
        771.3234287776531,
        -176.6150291621406,
        12.507343278686905,
        -0.13857109526572012,
        9.984369578019572e-6,
        1.5056327351493116e-7,
    ];
    // Γ(x) = Γ(x+1)/x, so shift the argument into the range the series covers.
    let x = x - 1.0;
    let mut series = G[0];
    for (i, g) in G.iter().enumerate().skip(1) {
        series += g / (x + i as f64);
    }
    let t = x + 7.5;
    // log(√(2π)) = 0.9189385332046727
    0.9189385332046727 + (x + 0.5) * libm::log(t) - t + libm::log(series)
}

/// `log(Γ(x))` for large `x`: Stirling's series, which needs only a handful of
/// terms once `x` is big.
fn stirling_lgamma(x: f64) -> f64 {
    let inv = 1.0 / x;
    let inv2 = inv * inv;
    // x·ln x − x + ½·ln(2π/x) + 1/(12x) − 1/(360x³) + 1/(1260x⁵)
    x * libm::log(x) - x
        + 0.5 * libm::log(std::f64::consts::TAU * inv)
        + inv / 12.0 * (1.0 - inv2 / 30.0 + inv2 * inv2 / 105.0)
}

/// `x`, or P0514 with the message `what` builds when `x` is `NaN` — the guard the
/// machine and the strategies put where an internal number could stop being one
/// (stage 2 spec § 3.3). `what` names the operation, and runs only on refusal.
pub fn defined(x: f64, what: impl FnOnce() -> String) -> Result<f64, Undefined> {
    if x.is_nan() {
        Err(Undefined(what()))
    } else {
        Ok(x)
    }
}

/// `a + b` of two log weights, or P0514 naming `what` when the sum has no value:
/// `inf + -inf`, a certainty met by an impossibility.
pub fn add_log_weights(a: f64, b: f64, what: &str) -> Result<f64, Undefined> {
    defined(a + b, || format!("{what}: `{a:?} + {b:?}` не определено"))
}

/// `log(Σ exp(xs))`, computed by subtracting the maximum. `-inf` entries do not
/// contribute; an all-`-inf` slice gives `-inf`.
///
/// A `NaN` entry gives `NaN`: an undefined term makes the sum undefined, and the
/// caller's guard reports it. `f64::max` skips a `NaN`, so without the check a lone
/// `NaN` would come out as `-inf` — "every weight is zero", the wrong diagnosis.
pub fn logsumexp(xs: &[f64]) -> f64 {
    if xs.iter().any(|x| x.is_nan()) {
        return f64::NAN;
    }
    let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if max == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    let sum: f64 = xs.iter().map(|x| libm::exp(x - max)).sum();
    max + libm::log(sum)
}

/// `log(mean(exp(xs)))` — the log evidence of importance sampling.
///
/// The mean of nothing is undefined, so an empty slice gives `NaN` rather than a
/// number that would quietly pass for evidence. Callers never hit it: a strategy
/// is validated to run at least once.
pub fn logmeanexp(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return f64::NAN;
    }
    logsumexp(xs) - libm::log(xs.len() as f64)
}

/// The error function, accurate to a few ulp: Taylor series near zero,
/// `1 - erfc` from the continued fraction further out.
pub fn erf(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let ax = x.abs();
    if ax < 2.0 {
        // erf(x) = 2/√π · Σ (-1)^n x^(2n+1) / (n!(2n+1))
        let mut term = x;
        let mut sum = x;
        let x2 = x * x;
        for n in 1..200 {
            term *= -x2 / n as f64;
            let add = term / (2 * n + 1) as f64;
            sum += add;
            if add.abs() <= f64::EPSILON * sum.abs() {
                break;
            }
        }
        std::f64::consts::FRAC_2_SQRT_PI * sum
    } else {
        x.signum() * (1.0 - erfc_large(ax))
    }
}

/// The complementary error function.
pub fn erfc(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    if x.abs() < 2.0 {
        1.0 - erf(x)
    } else if x > 0.0 {
        erfc_large(x)
    } else {
        2.0 - erfc_large(-x)
    }
}

/// `erfc(x)` for `x ≥ 2` via the continued fraction
/// `erfc(x) = exp(-x²)/(x√π) · 1/(1 + 1/(2x²)/(1 + 2/(2x²)/(1 + …)))`,
/// evaluated with the modified Lentz algorithm.
fn erfc_large(x: f64) -> f64 {
    let x2 = x * x;
    if x2 > 750.0 {
        return 0.0; // exp(-x²) underflows
    }
    let tiny = 1e-300;
    let mut f = tiny;
    let mut c = f;
    let mut d = 0.0;
    for n in 0..300 {
        let (a, b) = if n == 0 {
            (1.0, x2)
        } else {
            (n as f64 / 2.0, if n % 2 == 1 { 1.0 } else { x2 })
        };
        d = b + a * d;
        if d == 0.0 {
            d = tiny;
        }
        c = b + a / c;
        if c == 0.0 {
            c = tiny;
        }
        d = 1.0 / d;
        let delta = c * d;
        f *= delta;
        if (delta - 1.0).abs() < 1e-17 {
            break;
        }
    }
    x * libm::exp(-x2) / std::f64::consts::PI.sqrt() * f
}

/// The standard normal cumulative distribution function.
pub fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

/// The standard normal density.
pub fn norm_pdf(x: f64) -> f64 {
    libm::exp(-0.5 * x * x) / std::f64::consts::TAU.sqrt()
}

/// `Φ⁻¹(p)` — the standard normal quantile. A coarse initial guess refined by
/// Newton steps on `norm_cdf`, bracketed so a bad step cannot escape.
///
/// `p = 0` gives `-inf` and `p = 1` gives `+inf`: those are the exact bounds of
/// the support (plan-4 spec § 6).
pub fn norm_inv(p: f64) -> f64 {
    debug_assert!((0.0..=1.0).contains(&p), "p must be a probability");
    if p <= 0.0 {
        return f64::NEG_INFINITY;
    }
    if p >= 1.0 {
        return f64::INFINITY;
    }
    if p == 0.5 {
        return 0.0;
    }
    // Symmetry keeps the iteration in the well-conditioned lower tail.
    if p > 0.5 {
        return -norm_inv(1.0 - p);
    }
    let guess = tail_guess(p);
    // The bracket goes around the guess rather than around the whole axis. Deep
    // in the tail the density underflows and bisection is the only tool left, and
    // bisecting (-40, 0) from there would throw the guess away — at p = 1e-315
    // the first midpoint is -19, from which Newton crawls back by 0.05 a step and
    // never arrives. Φ(-40) underflows to zero, so -40 still brackets every
    // probability a f64 can hold, and Φ(0) = 0.5 > p because p < 0.5 here.
    let mut lo = (guess - 1.0).max(-40.0);
    for _ in 0..64 {
        if lo <= -40.0 || norm_cdf(lo) < p {
            break;
        }
        lo = (lo - 1.0).max(-40.0);
    }
    let mut hi = (guess + 1.0).min(0.0);
    for _ in 0..64 {
        if hi >= 0.0 || norm_cdf(hi) > p {
            break;
        }
        hi = (hi + 1.0).min(0.0);
    }
    let mut x = if guess > lo && guess < hi {
        guess
    } else {
        0.5 * (lo + hi)
    };
    for _ in 0..200 {
        let err = norm_cdf(x) - p;
        // An exact hit is the answer; bisection would only walk away from it, and
        // deep in the tail — where the density underflows and only bisection is
        // left — few values of `p` are representable, so this case is common.
        if err == 0.0 {
            return x;
        }
        if err > 0.0 {
            hi = x;
        } else {
            lo = x;
        }
        let density = norm_pdf(x);
        // Deep in the tail the density underflows and Newton has nothing to work
        // with; bisection still converges, so keep going instead of giving up on
        // a coarse guess.
        if density <= f64::MIN_POSITIVE {
            let next = 0.5 * (lo + hi);
            if (hi - lo) <= 1e-15 * x.abs().max(1e-300) {
                return next;
            }
            x = next;
            continue;
        }
        let step = err / density;
        // Stop *before* touching x: once the step is negligible the current x is
        // the answer, and a bisection fallback would throw it away.
        if step.abs() <= 1e-15 * x.abs().max(1e-300) {
            break;
        }
        let next = x - step;
        // Keep Newton inside the bracket; bisect only when it leaves.
        x = if next > lo && next < hi {
            next
        } else {
            0.5 * (lo + hi)
        };
    }
    x
}

/// The initial guess of [`norm_inv`] for `p < ½`, from the tail asymptotic: with the
/// first correction term it is already accurate to ~1e-3 even at p = 1e-300, where the
/// plain √(-2 ln p) is off by 0.12. Only the speed of `norm_inv` depends on it — the
/// bracketed Newton walk reaches the same root from any guess — so its accuracy is
/// checked on its own.
fn tail_guess(p: f64) -> f64 {
    let t = (-2.0 * libm::log(p)).sqrt();
    -(t - (libm::log(t) + 0.5 * libm::log(std::f64::consts::TAU)) / t)
}

/// The regularized incomplete beta function `I_x(a, b)` — the CDF of
/// `Beta(a, b)`.
///
/// Plan 5 needs it as a test instrument: without the exact posterior CDF there is
/// no Kolmogorov–Smirnov test of `MH` on a continuous model, and that is the only
/// check that looks at a whole distribution rather than at its mean. It is not a
/// user-facing quantile: for that the *inverse* is needed, and its contract —
/// edges, accuracy in the tails — has not been designed (plan-5 spec § 7.1).
pub fn betainc(x: f64, a: f64, b: f64) -> f64 {
    debug_assert!(a > 0.0 && b > 0.0, "the shape parameters must be positive");
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    // The continued fraction converges quickly only on one side of the mean, so
    // the other side is reached through `I_x(a,b) = 1 − I_{1−x}(b,a)`.
    let front = libm::exp(
        lgamma(a + b) - lgamma(a) - lgamma(b) + a * libm::log(x) + b * libm::log(1.0 - x),
    );
    if x < (a + 1.0) / (a + b + 2.0) {
        front * betacf(x, a, b) / a
    } else {
        1.0 - front * betacf(1.0 - x, b, a) / b
    }
}

/// The continued fraction of `I_x(a, b)`, by the modified Lentz method: every
/// step is a multiplication, so a term that would divide by zero is nudged to
/// `TINY` instead of ending the iteration.
fn betacf(x: f64, a: f64, b: f64) -> f64 {
    const TINY: f64 = 1e-300;
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < TINY {
        d = TINY;
    }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..=300u32 {
        let m = f64::from(m);
        let m2 = 2.0 * m;
        for aa in [
            m * (b - m) * x / ((qam + m2) * (a + m2)),
            -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2)),
        ] {
            d = 1.0 + aa * d;
            if d.abs() < TINY {
                d = TINY;
            }
            c = 1.0 + aa / c;
            if c.abs() < TINY {
                c = TINY;
            }
            d = 1.0 / d;
            h *= d * c;
        }
        // The two half-steps above end with `d * c`; convergence is judged on the
        // second of them, which is the one that completes a full term.
        if (d * c - 1.0).abs() < 1e-16 {
            break;
        }
    }
    h
}

/// The Kolmogorov distribution `Q(λ)`: the probability that a
/// Kolmogorov–Smirnov statistic exceeds `λ` by chance.
///
/// Two series, because one of them is useless on each side. The alternating form
/// `2 Σ (−1)^{j−1} exp(−2 j² λ²)` converges in a few terms for `λ ≥ 1` and not at
/// all for small `λ`: at `λ = 0.001` two hundred terms give 0.077 where the answer
/// is 1. Its theta-transform counterpart converges the other way round:
///
/// ```text
/// Q(λ) = 1 − (√(2π)/λ) Σ_{k≥1} exp(−(2k−1)²π²/(8λ²))
/// ```
///
/// The two agree to the last bit or two over the whole middle range — checked at
/// λ = 0.05 … 1.5, where the largest disagreement is 4.4·10⁻¹⁶ — so the crossover
/// at 1 is a matter of convergence speed, not of accuracy.
pub fn kolmogorov_q(lambda: f64) -> f64 {
    if lambda <= 0.0 {
        return 1.0;
    }
    if lambda < 1.0 {
        let mut sum = 0.0;
        for k in 1..=100u32 {
            let odd = f64::from(2 * k - 1);
            let term = libm::exp(
                -odd * odd * std::f64::consts::PI * std::f64::consts::PI / (8.0 * lambda * lambda),
            );
            sum += term;
            if term < 1e-18 {
                break;
            }
        }
        return (1.0 - (std::f64::consts::TAU).sqrt() / lambda * sum).clamp(0.0, 1.0);
    }
    let mut sum = 0.0;
    for j in 1..=200u32 {
        let j = f64::from(j);
        let term = libm::exp(-2.0 * j * j * lambda * lambda);
        sum += if j as u32 % 2 == 1 { term } else { -term };
        if term < 1e-18 {
            break;
        }
    }
    (2.0 * sum).clamp(0.0, 1.0)
}

/// The Kolmogorov–Smirnov statistic of a sample against a continuous `cdf`:
/// `D = max |F_n − F|`, taken on both sides of every step of the empirical CDF.
///
/// The sample must be sorted; sorting is the caller's job because the caller
/// usually has it sorted already.
pub fn ks_statistic(sorted: &[f64], cdf: impl Fn(f64) -> f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let n_f = n as f64;
    let mut d: f64 = 0.0;
    for (i, x) in sorted.iter().enumerate() {
        let f = cdf(*x);
        let above = (i + 1) as f64 / n_f - f;
        let below = f - i as f64 / n_f;
        d = d.max(above).max(below);
    }
    d
}

/// The p-value of a KS statistic, with Stephens' finite-sample correction.
pub fn ks_p_value(d: f64, n: usize) -> f64 {
    if n == 0 {
        return 1.0;
    }
    let n_f = (n as f64).sqrt();
    kolmogorov_q((n_f + 0.12 + 0.11 / n_f) * d)
}

/// The effective sample size of a Markov chain, by the initial positive sequence
/// (Geyer): `n / (1 + 2 Σ ρ_t)`, where the sum stops at the first pair of
/// autocorrelations whose total is not positive.
///
/// A chain's points are not independent, so reporting their count as the sample
/// size overstates the precision — often by two orders of magnitude. This is the
/// number `MH` reports from `.ess` (plan-5 spec § 4.4).
///
/// A chain that never moved has zero variance and gets `1`: one point, repeated.
/// Reaching the lag limit only shows that every pair evaluated up to it was
/// positive, not that the next one would be too; if positive pair totals
/// persist past the cap, the truncation understates `Σρ` and biases the
/// estimate upward, so a chain that hits the cap may be mixing worse than the
/// number returned suggests.
pub fn chain_ess(xs: &[f64]) -> f64 {
    let n = xs.len();
    if n < 2 {
        return n as f64;
    }
    let n_f = n as f64;
    // Plain summation: an ESS is a diagnostic, and its own last digits do not
    // change any decision that reads it.
    let mean = xs.iter().sum::<f64>() / n_f;
    let gamma = |t: usize| -> f64 {
        let mut acc = 0.0;
        for i in 0..n - t {
            acc += (xs[i] - mean) * (xs[i + t] - mean);
        }
        acc / n_f
    };
    let g0 = gamma(0);
    if g0 <= 0.0 {
        return 1.0;
    }
    // For a chain that mixes, the true autocorrelation at large lags is near
    // zero while the estimator's error is not, so further terms add noise
    // rather than information; running to `n` lags would also cost O(n²),
    // where 2000 already cost `n · 2000` multiplications. For a chain that
    // does not mix, those terms are not noise, and cutting them is what the
    // doc comment above warns about: the estimate then reads high.
    let lag_max = (n / 4).min(2000);
    let mut sum = 0.0;
    let mut t = 1;
    while t < lag_max {
        let pair = gamma(t) + gamma(t + 1);
        if pair <= 0.0 {
            break;
        }
        sum += pair;
        t += 2;
    }
    (n_f / (1.0 + 2.0 * sum / g0)).clamp(1.0, n_f)
}

#[cfg(test)]
// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    /// Reference values from an independent implementation, with the relative
    /// error the plan-4 spec § 4 demands.
    #[test]
    fn lgamma_matches_the_reference_table() {
        let reference: [(f64, f64); 8] = [
            (0.5, 0.572_364_942_924_700_4),
            (1.0, 0.0),
            (1.5, -0.120_782_237_635_245_43),
            (2.0, 0.0),
            (3.0, std::f64::consts::LN_2),
            (10.0, 12.801_827_480_081_467),
            (100.0, 359.134_205_369_575_4),
            (1e6, 12_815_504.569_147_613),
        ];
        for (x, want) in reference {
            let got = lgamma(x);
            // Relative error, with an absolute floor at the zeros of lgamma
            // (x = 1 and x = 2), where a relative bound is meaningless.
            let tol = 1e-13 * want.abs().max(1.0);
            assert!(
                (got - want).abs() <= tol,
                "lgamma({x}) = {got}, want {want}"
            );
        }
        assert_eq!(lgamma(f64::INFINITY), f64::INFINITY);
    }

    /// Below ½ the series alone lost `x` (`lgamma(1e-10)` off in the seventh digit,
    /// `inf` below `1e-16`); `lgamma(x + 1) - ln x` keeps it. Near zero
    /// `lgamma(x) = -ln x - γx + O(x²)`, so `-ln x` is the reference to the last bit
    /// once `γx` is below half an ulp of it.
    #[test]
    fn lgamma_keeps_tiny_arguments() {
        // Expected bits are fixed, not computed on the host: `f64::ln` is
        // platform-dependent. Validated with Python 3 `mpmath` 1.3.0 at 300 bits:
        // for each x, both `-ln x` and `loggamma(x)` (they differ by less than
        // half an ulp here) round to the same f64, and these are its bits.
        let reference: [(f64, u64); 4] = [
            (5e-324, 0x4087_4385_446d_71c3),            // 744.4400719213812
            (f64::MIN_POSITIVE, 0x4086_232b_dd7a_bcd2), // 708.3964185322641
            (1e-300, 0x4085_9634_47f8_7fb5),            // 690.7755278982137
            (1e-20, 0x4047_069e_2aa2_aa5b),             // 46.051701859880914
        ];
        for (x, bits) in reference {
            assert_eq!(lgamma(x).to_bits(), bits, "lgamma({x})");
        }
        // Python's `math.lgamma` (the C library's): 23.025850929882736, 1.0957979948180754.
        let reference = [
            (1e-10, 23.025_850_929_882_736),
            (0.3, 1.095_797_994_818_075_4),
        ];
        for (x, want) in reference {
            let got = lgamma(x);
            assert!(
                (got - want).abs() <= 1e-14 * want,
                "lgamma({x}) = {got}, want {want}"
            );
        }
        // Continuous across the switch at ½.
        let below = lgamma(0.5 - f64::EPSILON / 4.0);
        let at = lgamma(0.5);
        assert!((below - at).abs() < 1e-14, "{below} vs {at}");
    }

    /// The Stirling branch must join the Lanczos branch smoothly.
    #[test]
    fn lgamma_branches_agree_at_the_switch() {
        let x = 1e8;
        let lanczos = lgamma(x);
        let stirling = stirling_lgamma(x);
        assert!(
            (lanczos - stirling).abs() / lanczos.abs() < 1e-14,
            "{lanczos} vs {stirling}"
        );
    }

    #[test]
    fn logsumexp_handles_extremes() {
        assert!((logsumexp(&[0.0, 0.0]) - 2f64.ln()).abs() < 1e-15);
        assert_eq!(logsumexp(&[]), f64::NEG_INFINITY);
        assert_eq!(logsumexp(&[f64::NEG_INFINITY; 3]), f64::NEG_INFINITY);
        // Weights 700 orders of magnitude apart must not overflow or underflow.
        let far = [0.0, -1600.0];
        assert!((logsumexp(&far) - 0.0).abs() < 1e-12);
        let big = [1000.0, 1000.0];
        assert!((logsumexp(&big) - (1000.0 + 2f64.ln())).abs() < 1e-12);
        assert!((logmeanexp(&[0.0, 0.0]) - 0.0).abs() < 1e-15);
        // All weights zero: no evidence, but a definite answer.
        assert_eq!(logmeanexp(&[f64::NEG_INFINITY; 4]), f64::NEG_INFINITY);
        // The mean of nothing is undefined, and says so instead of returning a
        // number that would pass for evidence.
        assert!(logmeanexp(&[]).is_nan());
    }

    /// An undefined weight makes the sum undefined. Each position matters: `f64::max`
    /// skips a `NaN`, so a lone one used to give `-inf`, and one beside `inf` used to
    /// give `inf`.
    #[test]
    fn logsumexp_propagates_nan() {
        assert!(logsumexp(&[f64::NAN]).is_nan());
        assert!(logsumexp(&[0.0, f64::NAN]).is_nan());
        assert!(logsumexp(&[f64::NAN, f64::INFINITY]).is_nan());
        assert!(logsumexp(&[f64::NEG_INFINITY, f64::NAN]).is_nan());
        assert!(logmeanexp(&[f64::NAN, 0.0]).is_nan());
    }

    #[test]
    fn defined_refuses_only_nan() {
        assert_eq!(defined(1.5, || unreachable!()), Ok(1.5));
        assert_eq!(defined(f64::INFINITY, || unreachable!()), Ok(f64::INFINITY));
        assert_eq!(
            defined(f64::NAN, || "операция".to_string()),
            Err(Undefined("операция".to_string()))
        );
    }

    #[test]
    fn adding_log_weights_refuses_only_inf_plus_neg_inf() {
        assert_eq!(add_log_weights(-1.0, -2.5, "вес"), Ok(-3.5));
        assert_eq!(
            add_log_weights(f64::NEG_INFINITY, -1.0, "вес"),
            Ok(f64::NEG_INFINITY)
        );
        assert_eq!(
            add_log_weights(f64::INFINITY, 1.0, "вес"),
            Ok(f64::INFINITY)
        );
        assert_eq!(
            add_log_weights(f64::INFINITY, f64::NEG_INFINITY, "сложение весов"),
            Err(Undefined(
                "сложение весов: `inf + -inf` не определено".to_string()
            ))
        );
    }

    #[test]
    fn erf_matches_reference_values() {
        let reference: [(f64, f64); 6] = [
            (0.0, 0.0),
            (0.5, 0.520_499_877_813_046_9),
            (1.0, 0.842_700_792_949_714_9),
            (2.0, 0.995_322_265_018_952_7),
            (3.0, 0.999_977_909_503_001_4),
            (5.0, 0.999_999_999_998_462_5),
        ];
        for (x, want) in reference {
            assert!(
                (erf(x) - want).abs() <= 1e-14,
                "erf({x}) = {}, want {want}",
                erf(x)
            );
            assert!((erf(-x) + want).abs() <= 1e-14, "erf is odd");
        }
        assert!((erfc(2.0) - (1.0 - 0.995_322_265_018_952_7)).abs() < 1e-16);
        // erfc(20) ≈ 5.4e-176 is representable; erfc(30) ≈ 2.6e-393 is not.
        assert!(erfc(20.0) > 0.0 && erfc(20.0) < 1e-175);
        assert_eq!(erfc(30.0), 0.0);
    }

    /// `norm_pdf` only steers the Newton steps of `norm_inv`, which reach the same root
    /// with any slope, so it is checked against its closed form directly.
    #[test]
    fn norm_pdf_matches_its_closed_form() {
        for (x, want) in [
            (0.0, 0.398_942_280_401_432_7),
            (1.0, 0.241_970_724_519_143_37),
            (-2.0, 0.053_990_966_513_188_06),
        ] {
            let got = norm_pdf(x);
            assert!(
                (got - want).abs() <= 2e-16 * want,
                "norm_pdf({x}) = {got}, want {want}"
            );
        }
    }

    /// The tail guess of `norm_inv` is as close as its comment says: within 1e-3 of the
    /// quantile from 1e-100 down, within 1e-2 already at 1e-10. A guess that loses the
    /// correction term is off by 0.12 or more at every one of these points.
    #[test]
    fn the_tail_guess_is_close_to_the_quantile() {
        for (p, want, tol) in [
            (1e-10, -6.361_340_902_404_056, 1e-2),
            (1e-20, -9.262340089798407, 1e-2),
            (1e-100, -21.273453560965322, 1e-3),
            (1e-300, -37.0470962993612, 1e-3),
        ] {
            let got = tail_guess(p);
            assert!(
                (got - want).abs() <= tol,
                "tail_guess({p}) = {got}, want {want} ± {tol}"
            );
        }
    }

    #[test]
    fn norm_cdf_and_inv_are_inverses() {
        let reference: [(f64, f64); 9] = [
            (0.5, 0.0),
            (0.975, 1.959_963_984_540_054),
            (0.95, 1.644_853_626_951_472_7),
            (0.025, -1.959_963_984_540_054),
            (1e-10, -6.361_340_902_404_056),
            // Deep tail: the crude asymptotic guess alone is off by 0.12 here.
            (1e-20, -9.262340089798407),
            (1e-100, -21.273453560965322),
            (1e-300, -37.0470962993612),
            // Not the mirror image of the row above: `1.0 - 1e-10` is not
            // representable, so its own quantile is what must be checked.
            (1.0 - 1e-10, 6.361340889697423),
        ];
        for (p, want) in reference {
            let got = norm_inv(p);
            assert!(
                (got - want).abs() <= 1e-12 * want.abs().max(1e-12),
                "norm_inv({p}) = {got}, want {want}"
            );
        }
        // Round trip over the whole useful range.
        for i in 1..1000 {
            let p = i as f64 / 1000.0;
            let round = norm_cdf(norm_inv(p));
            assert!((round - p).abs() < 1e-13, "p = {p}, round = {round}");
        }
        assert_eq!(norm_inv(0.0), f64::NEG_INFINITY);
        assert_eq!(norm_inv(1.0), f64::INFINITY);
    }

    /// Below about `1e-308` the density at the answer underflows, so Newton has
    /// nothing to work with and only bisection is left. There is no reference
    /// table down here — subnormal probabilities are too coarse for one — so the
    /// check is the defining relation `Φ(Φ⁻¹(p)) = p` plus monotonicity.
    #[test]
    fn norm_inv_survives_where_the_density_underflows() {
        let mut previous = norm_inv(1e-300);
        for p in [1e-310, 1e-315, 1e-320, 5e-324] {
            let x = norm_inv(p);
            assert!(
                norm_pdf(x) <= f64::MIN_POSITIVE,
                "p = {p}: the density has not underflowed, this is not the bisection path"
            );
            assert!(x < previous, "p = {p}: the quantile must keep falling");
            assert!((-40.0..-37.0).contains(&x), "p = {p}: x = {x}");
            let round = norm_cdf(x);
            // A subnormal `p` has only a handful of significant bits, so the round
            // trip is checked within a factor, not to the last ulp.
            assert!(
                round > 0.0 && (round / p).ln().abs() < 0.1,
                "p = {p}: round trip gave {round}"
            );
            previous = x;
        }
    }
    /// Closed forms, so the table can be recomputed without running this code:
    /// `I_x(a,1) = x^a`, `I_x(1,b) = 1 − (1−x)^b`, `I_x(½,½) = (2/π)·arcsin√x`,
    /// and for integer shapes the binomial sum.
    ///
    /// The tolerance is measured, not guessed: run against these seven
    /// references, the worst relative error was 2.436e-15, at `(x, a, b) =
    /// (0.6, 8, 4)`. The bound below, 5e-14, is a ~20× margin over that.
    #[test]
    fn betainc_matches_closed_forms() {
        let reference: [(f64, f64, f64, f64); 7] = [
            (0.5, 2.0, 2.0, 0.5),
            (0.25, 2.0, 1.0, 0.0625),
            (0.2, 1.0, 3.0, 0.488),
            (0.3, 0.5, 0.5, 0.369_010_119_565_545_36),
            (0.6, 8.0, 4.0, 0.296_284_262_399_999_94),
            (0.9, 8.0, 4.0, 0.981_465_238_800_000_4),
            (0.05, 2.0, 8.0, 0.071_211_396_195_312_5),
        ];
        for (x, a, b, want) in reference {
            let got = betainc(x, a, b);
            assert!(
                (got - want).abs() <= 5e-14 * want.abs(),
                "betainc({x}, {a}, {b}) = {got}, want {want}"
            );
        }
        // The edges are exact, not approached.
        assert_eq!(betainc(0.0, 2.0, 3.0), 0.0);
        assert_eq!(betainc(1.0, 2.0, 3.0), 1.0);
        // The reflection the implementation switches on must hold across it.
        for (a, b) in [(2.0, 3.0), (0.5, 7.0), (8.0, 4.0), (30.0, 30.0)] {
            for i in 1..20 {
                let x = f64::from(i) / 20.0;
                let (left, right) = (betainc(x, a, b), betainc(1.0 - x, b, a));
                assert!(
                    (left + right - 1.0).abs() < 1e-12,
                    "I_{x}({a},{b}) + I_{}({b},{a}) = {}",
                    1.0 - x,
                    left + right
                );
            }
        }
    }

    /// The direct, textbook definition of the Kolmogorov distribution:
    /// `Q(λ) = 2·Σ_{j≥1} (−1)^{j−1}·exp(−2j²λ²)`, summed until a term falls
    /// below `1e-18`. This is written independently of `kolmogorov_q`'s own
    /// two-branch arrangement — it calls neither branch — so it is an outside
    /// reference for both, not a restatement of the one branch it happens to
    /// resemble.
    fn direct_kolmogorov_q(lambda: f64) -> f64 {
        let mut sum = 0.0;
        for j in 1..=100_000u32 {
            let j_f = f64::from(j);
            let term = (-2.0 * j_f * j_f * lambda * lambda).exp();
            sum += if j % 2 == 1 { term } else { -term };
            if term < 1e-18 {
                break;
            }
        }
        2.0 * sum
    }

    /// The theta-transformed form of the same distribution:
    /// `Q(λ) = 1 − (√(2π)/λ)·Σ_{k≥1} exp(−(2k−1)²π²/(8λ²))`. `kolmogorov_q`
    /// uses this exact form for λ < 1 and the alternating sum above for λ ≥ 1,
    /// so this helper is the oracle for the branch that does *not* compute
    /// it — the λ ≥ 1 branch — the same way `direct_kolmogorov_q` is the
    /// oracle for λ < 1. Checking a branch against a transcription of its own
    /// formula would not catch a bug in that formula; checking it against the
    /// other series would.
    fn direct_theta_kolmogorov_q(lambda: f64) -> f64 {
        let mut sum = 0.0;
        for k in 1..=1000u32 {
            let odd = f64::from(2 * k - 1);
            let term = (-odd * odd * std::f64::consts::PI * std::f64::consts::PI
                / (8.0 * lambda * lambda))
                .exp();
            sum += term;
            if term < 1e-18 {
                break;
            }
        }
        (1.0 - (std::f64::consts::TAU).sqrt() / lambda * sum).clamp(0.0, 1.0)
    }

    /// The series is checked against the KS critical values every table of the
    /// test prints: `Q(1.358) ≈ 0.05`, `Q(1.628) ≈ 0.01`, `Q(1.224) ≈ 0.10`.
    /// Those come from a published table of KS critical values, not from this
    /// series or from this test.
    #[test]
    fn kolmogorov_q_matches_the_critical_values() {
        // The published critical values are themselves rounded to four digits, so
        // λ carries ±5e-4, which moves `Q` by about 2e-4. The tolerance is that
        // rounding, not a guess about the series.
        for (lambda, want) in [(1.358, 0.05), (1.628, 0.01), (1.224, 0.10)] {
            let got = kolmogorov_q(lambda);
            assert!(
                (got - want).abs() < 2e-4,
                "Q({lambda}) = {got}, the tabulated critical value is {want}"
            );
        }
        // `kolmogorov_q` computes the alternating sum itself for λ < 1 (it uses
        // the theta form there instead), so `direct_kolmogorov_q` is a genuine
        // outside reference for this branch. Measured against it at these five
        // λ, the worst relative disagreement was 3.331e-16 (at λ = 0.2); the
        // bound below, 1e-13, is a ~300× margin over that.
        for lambda in [0.2, 0.4, 0.5, 0.6, 0.8] {
            let got = kolmogorov_q(lambda);
            let want = direct_kolmogorov_q(lambda);
            assert!(
                (got - want).abs() <= 1e-13 * want.abs(),
                "Q({lambda}) = {got}, direct sum gives {want}"
            );
        }
        // Symmetrically, `kolmogorov_q` computes the theta form itself for
        // λ ≥ 1 (it uses the alternating sum there instead), so
        // `direct_theta_kolmogorov_q` is the outside reference for this branch
        // — checking it against `direct_kolmogorov_q` instead would just be
        // comparing the implementation's own alternating sum to a second copy
        // of it. Measured against the theta form at these three λ, the worst
        // relative disagreement was 3.620e-14 (at λ = 2.0, where `Q` itself is
        // tiny and more sensitive to cancellation); the bound below, 1e-12, is
        // a ~28× margin over that.
        for lambda in [1.0, 1.5, 2.0] {
            let got = kolmogorov_q(lambda);
            let want = direct_theta_kolmogorov_q(lambda);
            assert!(
                (got - want).abs() <= 1e-12 * want.abs(),
                "Q({lambda}) = {got}, theta sum gives {want}"
            );
        }
        assert_eq!(kolmogorov_q(0.0), 1.0);
        assert!(kolmogorov_q(10.0) < 1e-80);
        // Small `λ` is where the alternating series fails: it gives 0.077 at
        // λ = 0.001, and a KS test would report a vanishing p-value for a sample
        // that fits its distribution perfectly.
        for lambda in [1e-6, 1e-3, 0.01, 0.05] {
            let q = kolmogorov_q(lambda);
            assert!(
                (q - 1.0).abs() < 1e-12,
                "Q({lambda}) = {q}, a tiny statistic cannot be significant"
            );
        }
        // Monotone, as a tail probability must be.
        let mut previous = 1.0;
        for step in 1..=60 {
            let q = kolmogorov_q(f64::from(step) / 20.0);
            assert!(
                q <= previous,
                "Q is not monotone at {}",
                f64::from(step) / 20.0
            );
            previous = q;
        }
    }

    /// `kolmogorov_q` switches branch at λ = 1: below it, the theta form; at
    /// and above it, the alternating sum. Each side is checked against the
    /// *other* series, for the same reason as in the test above — measured at
    /// these three λ, the worst relative disagreement was 6.168e-16 (at
    /// λ = 1 − 1e-6, against the alternating sum); the bound below, 1e-13, is
    /// a ~160× margin over that.
    #[test]
    fn kolmogorov_q_agrees_across_the_branch_switch_at_one() {
        for (lambda, want) in [
            (1.0 - 1e-6, direct_kolmogorov_q(1.0 - 1e-6)),
            (1.0, direct_theta_kolmogorov_q(1.0)),
            (1.0 + 1e-6, direct_theta_kolmogorov_q(1.0 + 1e-6)),
        ] {
            let got = kolmogorov_q(lambda);
            assert!(
                (got - want).abs() <= 1e-13 * want.abs(),
                "Q({lambda}) = {got}, the other series gives {want}"
            );
        }
    }

    /// `D` is the largest gap between the empirical and the true CDF, taken on
    /// both sides of every jump. For `sample` below, that maximum is 0.2,
    /// reached from *above*, at `x = 0.2` (the second point, one-based rank 2):
    /// the true CDF has only reached 0.2 there, but the empirical CDF has
    /// already jumped to `2/5 = 0.4`, a gap of `0.4 − 0.2 = 0.2`. Every other
    /// point gives at most 0.1 on either side — at `x = 0.9` in particular, both
    /// sides give 0.1, not 0.2.
    #[test]
    fn ks_statistic_measures_both_sides_of_the_jump() {
        let sample = [0.1, 0.2, 0.5, 0.7, 0.9];
        let d = ks_statistic(&sample, |x| x);
        assert!((d - 0.2).abs() < 1e-15, "D = {d}");
        // The mirror case, from *below*: a sample skewed high under the uniform
        // CDF. Just before its first jump the empirical CDF is still 0, but the
        // true CDF has already reached 0.5, so `D = 0.5 − 0 = 0.5` at `x = 0.5`.
        let skewed_high = [0.5, 0.6, 0.7, 0.8, 0.9];
        let d = ks_statistic(&skewed_high, |x| x);
        assert!((d - 0.5).abs() < 1e-15, "D = {d}");
        // A sample that is obviously not uniform is rejected at any usual level.
        let clumped = [0.01, 0.02, 0.03, 0.04, 0.05];
        let d = ks_statistic(&clumped, |x| x);
        assert!(ks_p_value(d, clumped.len()) < 0.01, "D = {d}");
        // The same sample against its own distribution is not.
        assert!(ks_p_value(ks_statistic(&sample, |x| x), sample.len()) > 0.5);
    }

    /// AR(1) has a known effective sample size: `n·(1−ρ)/(1+ρ)`. The chain is
    /// built from `norm_inv` of a fixed ChaCha20 stream, so the test is
    /// deterministic.
    ///
    /// The tolerance is the estimator's own spread, re-measured here: running
    /// this same construction offline over fifty seeds (0..50, n = 20 000) per
    /// ρ, the worst relative deviation from the AR(1) formula was 7.3 % at
    /// ρ = 0, 9.4 % at ρ = 0.5 and 20.7 % at ρ = 0.9. The test below runs three
    /// of those fifty seeds, for speed; 25 % leaves headroom over the worst of
    /// the fifty without accepting an estimator that is wrong by a factor.
    #[test]
    fn chain_ess_matches_the_ar1_answer() {
        use rand_chacha::ChaCha20Rng;
        use rand_core::{Rng, SeedableRng};

        let n = 20_000;
        for (rho, want) in [(0.0_f64, 20000.0), (0.5, 6666.7), (0.9, 1052.6)] {
            for seed in 0..3u64 {
                let mut rng = ChaCha20Rng::seed_from_u64(seed);
                let mut x = 0.0;
                let mut chain = Vec::with_capacity(n);
                let sd = (1.0 - rho * rho).sqrt();
                for _ in 0..n {
                    let u = (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
                    x = rho * x + sd * norm_inv(u.max(f64::MIN_POSITIVE));
                    chain.push(x);
                }
                let got = chain_ess(&chain);
                assert!(
                    (got - want).abs() <= 0.25 * want,
                    "ρ = {rho}, seed {seed}: ESS = {got}, theory {want}"
                );
            }
        }
        // A chain that never moved has one effective point, not `n`.
        assert_eq!(chain_ess(&[3.0; 500]), 1.0);
        // An anti-correlated chain is more informative than independent draws,
        // but a sample of `n` points cannot be worth more than `n`.
        let alternating: Vec<f64> = (0..1000).map(|i| f64::from(i % 2)).collect();
        assert_eq!(chain_ess(&alternating), 1000.0);
        assert_eq!(chain_ess(&[]), 0.0);
        assert_eq!(chain_ess(&[1.0]), 1.0);
    }

    /// `chain_ess` sums *sample* autocorrelations up to a lag cap of
    /// `min(n/4, 2000)`. The reasoning for why that cap biases the result
    /// upward runs on the *population* autocorrelation: a true AR(1) with
    /// ρ > 0 has `ρ(t) = ρ^t > 0` at every lag, so every lag the cap omits
    /// would only ever add a positive term, and a smaller `Σρ` gives a larger
    /// `n / (1 + 2Σρ)`. But `chain_ess` sums the *sample* autocorrelation,
    /// which is noisy — on one realization a capped estimate could in
    /// principle land on either side of the population ESS, so asserting
    /// `chain_ess ≥ true_ess` is not actually guaranteed by anything checked
    /// here.
    ///
    /// What *is* exact on a single realization, no statistics involved, is a
    /// direct comparison of two sums `Σρ`, both computed by this test's own
    /// arithmetic on the same chain: `geyer_sum(chain, capped)` and
    /// `geyer_sum(chain, None)`. An earlier version of this test instead
    /// recovered the capped sum by inverting `chain_ess`'s *returned* ESS —
    /// but that inversion is only as sound as the implementation's own `γ(0)`:
    /// if `chain_ess` scaled `γ(0)` by some constant, the inversion would
    /// recover that same constant times the true sum, and the comparison
    /// could pass on a wrong implementation. Computing both sums independently
    /// in the test avoids that; the comparison below is a statement about the
    /// two walks and nothing about `chain_ess` yet.
    ///
    /// The lag at which the uncapped walk stops is not enough to establish
    /// that comparison by itself — the walk advances two lags at a time, so
    /// it can stop just past the cap having *rejected* the very next pair,
    /// contributing nothing beyond what the capped walk already had, and the
    /// two sums would then be equal despite the stop lag being larger. So the
    /// stop lag is used only for what it does show, that the uncapped walk
    /// kept going past the cap rather than stopping at or before it; the sum
    /// comparison is the actual evidence, asserted directly.
    ///
    /// Separately, `chain_ess(&chain)` itself is checked against the ESS this
    /// test's own capped sum gives by the same formula `chain_ess` uses,
    /// `n / (1 + 2·capped_sum/γ(0))` clamped to `[1, n]` — this is what ties
    /// the implementation to the reference. What that pins is the ratio
    /// `Σρ/γ(0)`, which is exactly what the ESS formula depends on: a `γ(0)`
    /// wrong *relative* to the `γ(t)` changes that ratio and fails this
    /// assertion — that is the only way a wrong `γ(0)` can change an ESS in
    /// the first place. A uniform rescaling of every autocovariance, `γ(0)`
    /// included, leaves `Σρ/γ(0)` and so every ESS unchanged; such an
    /// implementation is not wrong, and this assertion does not, and should
    /// not, tell it apart from the reference. Measured on this chain across
    /// the three seeds below, the two sides came back bit-identical (both
    /// accumulate the same sums in the same order here, though neither side
    /// promises to keep doing so); the tolerance below, a relative `1e-12`,
    /// is comfortably above that measured zero, to allow for the possibility
    /// that a future change reorders the arithmetic slightly without being a
    /// bug.
    #[test]
    fn chain_ess_is_bounded_below_by_the_uncapped_walk_when_the_cap_binds() {
        use rand_chacha::ChaCha20Rng;
        use rand_core::{Rng, SeedableRng};

        /// The same Geyer initial-positive-sequence walk as `chain_ess`:
        /// identical pairing, identical stopping rule, identical `γ(0)`.
        /// `lag_cap`, when given, is the same kind of limit `chain_ess`
        /// itself computes as `min(n/4, 2000)`; `None` lifts it entirely, so
        /// the walk runs until a pair turns non-positive or the chain runs
        /// out. Returns the sum `Σρ` accumulated, `γ(0)` (so the caller can
        /// turn the sum into an ESS with `chain_ess`'s own formula), and the
        /// lag at which the walk stopped — which shows only that the walk
        /// did or did not continue past a given cap, not by itself how much,
        /// if anything, it added past that point.
        fn geyer_sum(xs: &[f64], lag_cap: Option<usize>) -> (f64, f64, usize) {
            let n = xs.len();
            let n_f = n as f64;
            let mean = xs.iter().sum::<f64>() / n_f;
            let gamma = |t: usize| -> f64 {
                let mut acc = 0.0;
                for i in 0..n - t {
                    acc += (xs[i] - mean) * (xs[i + t] - mean);
                }
                acc / n_f
            };
            let g0 = gamma(0);
            let mut sum = 0.0;
            let mut t = 1;
            while t + 1 < n && lag_cap.is_none_or(|cap| t < cap) {
                let pair = gamma(t) + gamma(t + 1);
                if pair <= 0.0 {
                    break;
                }
                sum += pair;
                t += 2;
            }
            (sum, g0, t)
        }

        let n = 20_000;
        // ρ = 0.999 (used in an earlier round of this test) turned out not to
        // reliably bind the cap: measured over ten seeds, its uncapped walk
        // stopped past lag 2000 on only 2 of them — the *sample* autocorrelation
        // is noisy enough to turn negative well before the *population* one
        // would, which is exactly this test's point. ρ = 0.9999 measured 10/10.
        let rho = 0.9999_f64;
        let n_f = n as f64;
        // The same cap `chain_ess` computes internally, for this `n`.
        let lag_max = (n / 4).min(2000);
        for seed in 0..3u64 {
            let mut rng = ChaCha20Rng::seed_from_u64(seed);
            let mut x = 0.0;
            let mut chain = Vec::with_capacity(n);
            let sd = (1.0 - rho * rho).sqrt();
            for _ in 0..n {
                let u = (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
                x = rho * x + sd * norm_inv(u.max(f64::MIN_POSITIVE));
                chain.push(x);
            }
            let (capped_sum, g0, _) = geyer_sum(&chain, Some(lag_max));
            let (uncapped_sum, _, stopped_at) = geyer_sum(&chain, None);
            let capped_ess = (n_f / (1.0 + 2.0 * capped_sum / g0)).clamp(1.0, n_f);
            let uncapped_ess = (n_f / (1.0 + 2.0 * uncapped_sum / g0)).clamp(1.0, n_f);
            // Only shows the uncapped walk kept going past the cap; the sum
            // comparison below is what shows it actually added something.
            assert!(
                stopped_at > lag_max,
                "seed {seed}: the uncapped walk stopped at lag {stopped_at}, \
                 at or before the cap {lag_max} — the cap never bound on this \
                 chain, so it does not exercise the case under test"
            );
            assert!(
                uncapped_sum > capped_sum,
                "seed {seed}: the uncapped Σρ {uncapped_sum} is not strictly \
                 greater than the capped Σρ {capped_sum}, both computed here \
                 on the same chain — lifting the cap did not add a strictly \
                 positive contribution"
            );
            assert!(
                capped_ess > 1.0 && capped_ess < n_f,
                "seed {seed}: this test's own capped ESS {capped_ess} sits on \
                 the clamp boundary [1, {n}]"
            );
            assert!(
                uncapped_ess > 1.0 && uncapped_ess < n_f,
                "seed {seed}: this test's own uncapped ESS {uncapped_ess} \
                 sits on the clamp boundary [1, {n}]"
            );
            // The tie to the implementation: `chain_ess` must agree with this
            // test's own capped estimate, computed independently above.
            let got = chain_ess(&chain);
            assert!(
                (got - capped_ess).abs() <= 1e-12 * capped_ess,
                "seed {seed}: chain_ess(&chain) = {got}, this test's own \
                 capped estimate from the same chain is {capped_ess}"
            );
            assert!(
                (1.0..=n_f).contains(&got),
                "seed {seed}: ESS = {got}, outside [1, {n}]"
            );
        }
    }
}
