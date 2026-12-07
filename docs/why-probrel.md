# Why Probrel

**Probrel is a typed, deterministic probabilistic programming DSL for small,
auditable models with discrete and dynamic structure.**

Probrel is not a replacement for Python, Julia or R, and not a statistics
platform. It is a small standalone language in which a model is a program, the
inference strategy is part of that program, and a run is reproducible and
bounded.

## Who it is for

In priority order:

1. Researchers and teachers of probabilistic programming who need a small core
   with explicit semantics.
2. Engineers describing small structured models of risk, sequences, agents and
   hidden discrete states.
3. Builders of AI systems who need a checkable DSL for models written by an
   agent.
4. Developers of inference algorithms who use the machine/trace boundary as a
   research platform.

If you need ordinary regression, large tensors, gradient-based samplers or a
notebook-first workflow, use Stan, PyMC, NumPyro or Turing instead — see
[`comparison.md`](comparison.md).

## What Probrel is good at

Models that are easier to write as a program than as a formula or a graph:

- exact inference on discrete models (`Enumerate`);
- conditioning on data: rates, proportions, membership in a mixture component;
- structural and recursive models — trees, grammars, chains of states;
- sequential models and filtering (`SMC`);
- agents reasoning about agents, through nested `infer`;
- research and teaching: a small core with explicit semantics.

## What sets it apart

1. **Typed effects.** A `fn` cannot `sample` or `observe`; a `model` can. The
   compiler checks this.
2. **Dynamic structure.** Branching, recursion and the number of random choices
   may depend on earlier choices.
3. **Inference is explicit.** The strategy is written in the program, and the
   result `Dist<T>` is an ordinary typed value.
4. **Deterministic boundary.** Seed, limits, stable diagnostics and the absence
   of `NaN` make a run fit for tests, review and an agent feedback loop.

Static typing alone is not the point: the value is the combination of types,
trace semantics, explicit inference and reproducibility.

## What Probrel promises, and how each promise is checked

| promise | checked by |
|---|---|
| models and pure functions have different types | [`examples/invalid_effect.probrel`](../examples/invalid_effect.probrel) (`P0301`), `crates/probrel-types/tests/effects.rs` |
| discrete hidden values are written directly | [`examples/victim_or_perp.probrel`](../examples/victim_or_perp.probrel), `criterion_1_exact_inference_matches_analysis` in `crates/probrel-cli/tests/criteria.rs` |
| branching, recursion and a variable number of choices are legal | [`examples/recursive_tree.probrel`](../examples/recursive_tree.probrel), `recursive_tree_posterior_matches_the_catalan_formula` |
| `infer` and nested `infer` are expressions | [`examples/nested_agents.probrel`](../examples/nested_agents.probrel), `nested_agents_choice_matches_the_observer_posterior`, `criterion_5_nested_inference_matches_its_analytic_answer` |
| the same seed on one platform and the pinned toolchain (`rust-toolchain.toml`) reproduces the result | seeded hashes in `crates/probrel-cli/tests/determinism.rs`, run in CI on Linux x86_64 |
| an undefined number never passes as `NaN` | `P0514`, `crates/probrel-machine/tests/errors.rs` |
| each execution is bounded by explicit budgets | `--fuel` steps per execution (`P0504`), `--max-paths` completed `Enumerate` paths (`P0508`, [`examples/bounded_failure.probrel`](../examples/bounded_failure.probrel)), nesting depth 16 (`P0509`) |
| diagnostics have a stable code and span | code registry in `crates/probrel-types/src/codes.rs` and `crates/probrel-machine/src/error.rs`, [`conformance.md`](conformance.md) |

The words are used with qualifiers:

- **exact** — only for `Enumerate` on a finite discrete support;
- **safe** — only about forbidden effects, `NaN` and unbounded runs within the
  stated limits, never about the mathematical correctness of a model;
- **auditable** — source, strategy, seed, limits and runtime version can be
  stored and replayed; this is not a regulatory certification;
- **fast** — Probrel makes no performance claims until a published benchmark
  measures them.

## What determinism and types guarantee — and what they don't

They guarantee that a checked program cannot hide randomness in a pure
function, that a run with the same seed on the same platform and toolchain
prints the same output, that each execution stops within its step budget with a
stable diagnostic, and that no `NaN` reaches the output.

The budgets bound each execution, not the total running time. `--fuel` counts
the steps of one execution, and `--max-paths` counts the paths `Enumerate` has
completed, not the branches `condition` or `factor` cut off. So `Enumerate` over a
model with unbounded recursion — such as
[`examples/recursive_tree.probrel`](../examples/recursive_tree.probrel) — may run
for a very long time before any limit fires; use a sampling strategy there, or
lower `--fuel`.

They do not guarantee that priors are sensible, that observations are true,
that the chosen strategy has converged (sampling strategies report `ess` and
`log Z` for that), or that the model answers the question someone meant to ask.

## AI agents

Probrel is designed for evaluation as a target for AI agents: an agent can
generate a model and use the stable diagnostics of `probrel check` and
`probrel run` to repair it inside a bounded execution loop. No results of such
an evaluation are published yet, so Probrel makes no claims about how well
agents do this. A probability computed by a Probrel model is a property of the
model, not a confidence score of an LLM, and a model written by an agent still
needs human review before anyone acts on it.

## Non-goals

<!-- non-goals:start -->
- a general-purpose application language or a replacement for Python, Julia or R;
- a platform for training or running neural networks;
- a tensor or GPU framework;
- a big-data system or a distributed runtime;
- a universal ETL runtime with its own network, database, CSV, regex or UI toolkit;
- a competitor to Stan or PyMC for continuous differentiable models (no autodiff, no HMC/NUTS, no variational inference);
- a way to turn an LLM's confidence into a calibrated probability;
- an automatic proof that a probabilistic model is correct;
- a decision-making system that runs without human review.
<!-- non-goals:end -->
