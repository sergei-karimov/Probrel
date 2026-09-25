//! Numerics the distributions need (plan-4 spec § 4, § 6). Everything here is
//! implemented from series and iterations rather than from tables of magic
//! constants, so every value can be checked against an independent reference.

/// `log(Γ(x))` for `x > 0` — Lanczos approximation, g = 7, 9 coefficients.
///
/// Distribution parameters are validated before a `Dist` exists, so `x` is
/// always positive and the reflection formula is not needed.
pub fn lgamma(x: f64) -> f64 {
    debug_assert!(x > 0.0, "lgamma is only defined here for x > 0");
    if x.is_infinite() {
        return f64::INFINITY;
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
    0.9189385332046727 + (x + 0.5) * t.ln() - t + series.ln()
}

/// `log(Γ(x))` for large `x`: Stirling's series, which needs only a handful of
/// terms once `x` is big.
fn stirling_lgamma(x: f64) -> f64 {
    let inv = 1.0 / x;
    let inv2 = inv * inv;
    // x·ln x − x + ½·ln(2π/x) + 1/(12x) − 1/(360x³) + 1/(1260x⁵)
    x * x.ln() - x
        + 0.5 * (std::f64::consts::TAU * inv).ln()
        + inv / 12.0 * (1.0 - inv2 / 30.0 + inv2 * inv2 / 105.0)
}

/// `log(Σ exp(xs))`, computed by subtracting the maximum. `-inf` entries do not
/// contribute; an all-`-inf` slice gives `-inf`.
pub fn logsumexp(xs: &[f64]) -> f64 {
    let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if max == f64::NEG_INFINITY {
        return f64::NEG_INFINITY;
    }
    if max == f64::INFINITY {
        return f64::INFINITY;
    }
    let sum: f64 = xs.iter().map(|x| (x - max).exp()).sum();
    max + sum.ln()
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
    logsumexp(xs) - (xs.len() as f64).ln()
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
    x * (-x2).exp() / std::f64::consts::PI.sqrt() * f
}

/// The standard normal cumulative distribution function.
pub fn norm_cdf(x: f64) -> f64 {
    0.5 * erfc(-x / std::f64::consts::SQRT_2)
}

/// The standard normal density.
pub fn norm_pdf(x: f64) -> f64 {
    (-0.5 * x * x).exp() / std::f64::consts::TAU.sqrt()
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
    // Initial guess from the tail asymptotic: with the first correction term it
    // is already accurate to ~1e-3 even at p = 1e-300, where the plain
    // √(-2 ln p) is off by 0.12.
    let t = (-2.0 * p.ln()).sqrt();
    let guess = -(t - (t.ln() + 0.5 * std::f64::consts::TAU.ln()) / t);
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

#[cfg(test)]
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
}
