//! Sequential Monte Carlo — a bootstrap particle filter, as § 7.1 of the main
//! spec specifies it and § 5 of the plan-5 design fills in.
//!
//! Particles advance together, each stopping at the next `observe` or `factor`.
//! They may meet a different number of those: the intermediate target of step `k`
//! is a particle's prefix weighted by the likelihoods it has met so far, and the
//! transition kernel is running the program forward, so the increment is exactly
//! the weight of the barrier just crossed. Alignment affects only the variance.

use std::rc::Rc;

use kestrel_machine::num::logsumexp;
use kestrel_machine::value::ModelValue;
use kestrel_machine::{Dist, Machine, RuntimeError, Value, codes};
use kestrel_syntax::Span;
use rand_chacha::ChaCha20Rng;
use rand_core::{Rng, SeedableRng};

use crate::driver::{Context, Driver, Halt, Run, Source};

/// A particle is either still running — with its own remaining fuel, because the
/// step limit is per execution and a particle's execution spans every barrier it
/// crosses (§ 7.6) — or finished with a value.
enum Particle<'p> {
    Running { machine: Machine<'p>, fuel: u64 },
    Done(Value<'p>),
}

impl<'p> Particle<'p> {
    fn is_done(&self) -> bool {
        matches!(self, Particle::Done(_))
    }
}

impl<'p> Driver<'p, '_, '_> {
    /// `SMC(n)`: `n` particles, advanced barrier by barrier, resampled when they
    /// degenerate. Returns their values with the weights they ended with, and the
    /// evidence accumulated along the way.
    pub(crate) fn sequential(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        n: usize,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        let mut rng = ChaCha20Rng::from_seed(seed);
        let mut particles: Vec<Particle<'p>> = (0..n)
            .map(|_| Particle::Running {
                machine: Machine::start_model(self.program, model),
                fuel: self.limits.fuel,
            })
            .collect();
        // Normalized log weights: `log(1/n)` to begin with, and normalized again
        // after every step.
        let start = -(n as f64).ln();
        let mut log_w = vec![start; n];
        let mut log_z = 0.0;
        let mut step = 0usize;

        while particles.iter().any(|p| !p.is_done()) {
            step += 1;
            let mut log_alpha = vec![0.0; n];
            for (i, particle) in particles.iter_mut().enumerate() {
                // A particle that is already finished carries weight 1 through the
                // step: its own target stopped changing when it stopped running.
                let Particle::Running { machine, fuel } = particle else {
                    continue;
                };
                let run_as = Run {
                    source: Source::Fresh,
                    weighted: true,
                    barrier: true,
                };
                let mut ctx = Context {
                    rng: &mut rng,
                    seed,
                    depth,
                };
                match self.run_once(machine.clone(), *fuel, &mut ctx, &run_as, None)? {
                    Halt::Done { value, .. } => *particle = Particle::Done(value),
                    Halt::Barrier {
                        log_alpha: alpha,
                        machine: next,
                        fuel: left,
                    } => {
                        log_alpha[i] = alpha;
                        *particle = Particle::Running {
                            machine: next,
                            fuel: left,
                        };
                    }
                }
            }

            let combined: Vec<f64> = log_w.iter().zip(&log_alpha).map(|(w, a)| w + a).collect();
            let total = logsumexp(&combined);
            if total == f64::NEG_INFINITY {
                return Err(RuntimeError::new(
                    codes::ZERO_LIKELIHOOD,
                    format!(
                        "апостериорное распределение не определено: стратегия `SMC` \
                         получила вес `-inf` у всех {n} частиц на шаге {step}"
                    ),
                    span,
                ));
            }
            // The evidence grows by what this step contributed, before the weights
            // are normalized — which is why resampling below leaves it alone: the
            // contribution is already counted, and a running product of normalized
            // weights would count the old likelihoods again.
            log_z += total;
            for (w, c) in log_w.iter_mut().zip(&combined) {
                *w = c - total;
            }

            // Systematic resampling, once the weights have collapsed onto too few
            // particles. One uniform for the whole operation, not `n`: cheaper, and
            // with lower variance than drawing each index on its own.
            let ess = 1.0 / log_w.iter().map(|w| (2.0 * w).exp()).sum::<f64>();
            if ess < n as f64 / 2.0 && particles.iter().any(|p| !p.is_done()) {
                resample(&mut particles, &mut log_w, &mut rng);
            }
        }

        let points: Vec<(Value<'p>, f64)> = particles
            .into_iter()
            .zip(&log_w)
            .map(|(p, w)| match p {
                Particle::Done(value) => (value, *w),
                Particle::Running { .. } => unreachable!("the loop ends when all are done"),
            })
            .collect();
        Dist::empirical(points, Some(log_z))
            .map(Rc::new)
            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
    }
}

/// Systematic resampling: one uniform offset, then `n` equally spaced points
/// through the cumulative weights. Copying a particle is two `Rc` clones for a
/// running one and a value clone for a finished one.
fn resample<'p>(particles: &mut Vec<Particle<'p>>, log_w: &mut [f64], rng: &mut ChaCha20Rng) {
    let n = particles.len();
    let chosen = systematic_indices(log_w, unit(rng));
    let copies: Vec<Particle<'p>> = chosen
        .iter()
        .map(|i| match &particles[*i] {
            Particle::Done(value) => Particle::Done(value.clone()),
            Particle::Running { machine, fuel } => Particle::Running {
                machine: machine.clone(),
                fuel: *fuel,
            },
        })
        .collect();
    *particles = copies;
    let equal = -(n as f64).ln();
    for w in log_w.iter_mut() {
        *w = equal;
    }
}

/// Which particle each of the `n` equally spaced points lands on, for a given
/// uniform `u ∈ [0, 1)`. The one uniform of the whole operation enters only here,
/// which is what lets the test below walk every offset instead of a few seeds.
///
/// The comparison is `n·C_j − i ≤ u`, with the boundary scaled by `n` and the
/// point's index moved to its side. Written the natural way — point `u/n + i/n`
/// against boundary `C_j` — two roundings decide cases they should not: for `u`
/// near one, `u/n` rounds up to `1/n` itself, and `u + i` rounds up to `i + 1`,
/// either of which costs a particle the copy its weight guarantees. In this form
/// the only rounding is in the accumulated boundary: subtracting an integer no
/// larger than it is exact, and the test below holds the counts to `⌊n·w⌋ ≤ count ≤
/// ⌈n·w⌉` at every offset that exists.
fn systematic_indices(log_w: &[f64], u: f64) -> Vec<usize> {
    let n = log_w.len();
    let mut chosen: Vec<usize> = Vec::with_capacity(n);
    // Σ n·w over the particles the walk has already passed.
    let mut cumulative = 0.0;
    let mut index = 0usize;
    for i in 0..n {
        // `<=`, not `<`: with a zero-weight particle at the front and an offset of
        // exactly zero — which `unit` can return — a strict comparison would leave
        // the walk on a particle that has no weight at all, and copy it. A particle
        // with no weight is precisely what resampling exists to drop.
        while index + 1 < n && cumulative + log_w[index].exp() * n as f64 - i as f64 <= u {
            cumulative += log_w[index].exp() * n as f64;
            index += 1;
        }
        chosen.push(index);
    }
    chosen
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defining property of systematic resampling: with one uniform for the
    /// whole operation, a particle of weight `w` gets `⌊n·w⌋` or `⌈n·w⌉` copies —
    /// never a random count, and never any at all when `w` is zero. Multinomial
    /// resampling, which draws `n` independent uniforms, has the same mean and a
    /// larger variance, and nothing else in the suite tells the two apart: the
    /// criteria's spread bound is far too coarse for the 1.45× it costs, and the
    /// golden outputs only notice that the stream of numbers changed.
    ///
    /// **Why this covers every offset, not just the ones tried.** The index a point
    /// lands on is a step function of the offset: point `i` moves off particle `j`
    /// exactly when `n·C_j − i` reaches `u`, where `C_j` is the cumulative weight
    /// through `j`. Between two neighbouring such values every point keeps its
    /// particle, so the counts are constant there. The test walks every one of those
    /// values, both neighbours of each in `f64`, a point strictly inside every gap
    /// between them, and both ends of the range `unit` can return — which is every
    /// case there is, rather than a grid that steps over them. A grid of 10⁻⁴ would
    /// miss, for instance, the boundary at `u = 0.03072` of the sixty-four-particle
    /// case below.
    ///
    /// The boundaries are accumulated by the same arithmetic as the walk —
    /// `exp(log w)·n`, added in the same order — because a boundary reconstructed
    /// differently can sit an ulp away from where the walk actually turns, and the
    /// offset that separates them would then go untested. For the same reason the
    /// expected number of copies is bracketed by the walk's own span for a particle,
    /// `C_j − C_{j−1}`, with no slack: a span that is exactly an integer pins the
    /// count to it, and a zero span to zero.
    #[test]
    fn every_offset_gives_each_particle_its_weight_in_copies() {
        let cases: [&[f64]; 6] = [
            &[0.25; 4],
            &[0.5, 0.0, 0.5, 0.0],
            // A zero weight at the front, which is the case the `<=` of the walk
            // exists for: at an offset of exactly zero — which `unit` returns —
            // a strict comparison would copy a particle with no weight at all.
            &[0.0, 0.5, 0.5, 0.0],
            &[0.75, 0.25],
            &[0.1, 0.2, 0.3, 0.4],
            // Sixty-four particles with linearly growing weights: the walk visits
            // every kind of step, from several points inside one particle to several
            // particles skipped between points.
            &[
                0.00048, 0.00096, 0.00144, 0.00192, 0.00240, 0.00288, 0.00337, 0.00385, 0.00433,
                0.00481, 0.00529, 0.00577, 0.00625, 0.00673, 0.00721, 0.00769, 0.00817, 0.00865,
                0.00913, 0.00962, 0.01010, 0.01058, 0.01106, 0.01154, 0.01202, 0.01250, 0.01298,
                0.01346, 0.01394, 0.01442, 0.01490, 0.01538, 0.01587, 0.01635, 0.01683, 0.01731,
                0.01779, 0.01827, 0.01875, 0.01923, 0.01971, 0.02019, 0.02067, 0.02115, 0.02163,
                0.02212, 0.02260, 0.02308, 0.02356, 0.02404, 0.02452, 0.02500, 0.02548, 0.02596,
                0.02644, 0.02692, 0.02740, 0.02788, 0.02837, 0.02885, 0.02933, 0.02981, 0.03029,
                0.03077,
            ],
        ];
        // The largest value `unit` can return: it is a multiple of 2⁻⁵³.
        let top = 1.0 - f64::powi(2.0, -53);
        for weights in cases {
            let n = weights.len();
            let total: f64 = weights.iter().sum();
            assert!(
                (total - 1.0).abs() < 1e-12,
                "weights must sum to one: {total}"
            );
            let log_w: Vec<f64> = weights.iter().map(|w| w.ln()).collect();

            // The walk's own cumulative weights, scaled by `n`: `scaled[j]` is the
            // boundary after particle `j`, accumulated exactly as `systematic_indices`
            // accumulates it.
            let mut scaled: Vec<f64> = Vec::with_capacity(n);
            let mut acc = 0.0;
            for w in &log_w {
                acc += w.exp() * n as f64;
                scaled.push(acc);
            }

            // Every offset at which some point changes particle, in order.
            let mut boundaries: Vec<f64> = vec![0.0, top];
            for bound in &scaled {
                for i in 0..n {
                    let u = bound - i as f64;
                    if (0.0..=top).contains(&u) {
                        boundaries.push(u);
                    }
                }
            }
            boundaries.sort_by(f64::total_cmp);
            boundaries.dedup();

            // Each boundary, its two neighbours in `f64`, and one point strictly
            // inside every gap: the counts cannot change anywhere else.
            let mut offsets: Vec<f64> = Vec::new();
            for (k, u) in boundaries.iter().enumerate() {
                offsets.extend([u.next_down(), *u, u.next_up()]);
                if let Some(next) = boundaries.get(k + 1) {
                    offsets.push(0.5 * (u + next));
                }
            }
            offsets.retain(|u| (0.0..=top).contains(u));

            for u in &offsets {
                let chosen = systematic_indices(&log_w, *u);
                assert_eq!(chosen.len(), n, "one point per particle, offset {u}");
                let mut counts = vec![0usize; n];
                for i in &chosen {
                    counts[*i] += 1;
                }
                assert_eq!(counts.iter().sum::<usize>(), n, "offset {u}");
                for (j, count) in counts.iter().enumerate() {
                    let span = scaled[j] - if j == 0 { 0.0 } else { scaled[j - 1] };
                    let low = span.floor().max(0.0) as usize;
                    let high = span.ceil().max(0.0) as usize;
                    assert!(
                        *count >= low && *count <= high,
                        "offset {u}, particle {j} of scaled weight {span}: {count} \
                         copies, expected between {low} and {high}"
                    );
                }
            }
        }
    }

    /// What `resample` does around the choice of indices: copies the particles it
    /// was given, and leaves the weights equal — which is what makes the counts the
    /// whole of the particles' information afterwards.
    #[test]
    fn resampling_copies_particles_and_levels_their_weights() {
        let n = 4;
        let mut particles: Vec<Particle<'static>> = (0..n)
            .map(|i| Particle::Done(Value::Int(i as i64)))
            .collect();
        let mut log_w: Vec<f64> = [0.5_f64, 0.0, 0.5, 0.0].iter().map(|w| w.ln()).collect();
        let mut rng = ChaCha20Rng::from_seed([7; 32]);
        resample(&mut particles, &mut log_w, &mut rng);
        let mut counts = vec![0usize; n];
        for p in &particles {
            match p {
                Particle::Done(Value::Int(i)) => counts[*i as usize] += 1,
                _ => panic!("resampling returned something it was not given"),
            }
        }
        // Two particles hold all the weight, so each is copied twice and the empty
        // ones are dropped — whatever the uniform was.
        assert_eq!(counts, vec![2, 0, 2, 0]);
        assert!(
            log_w.iter().all(|w| *w == -(n as f64).ln()),
            "weights after resampling: {log_w:?}"
        );
    }
}
