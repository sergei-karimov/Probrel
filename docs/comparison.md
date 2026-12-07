# Probrel and other probabilistic programming systems

Revision: **2026-12-07**. Versions are the latest releases on that date, taken
from each project's package registry or release page. This page answers "when
to use which system", not "which one wins". It contains no performance claims:
nothing here has been measured by a published benchmark.

| system | version on 2026-12-07 | documentation |
|---|---|---|
| Stan (CmdStan) | 2.40.0 | <https://mc-stan.org/docs/> |
| PyMC | 6.4.0 | <https://www.pymc.io/> |
| NumPyro | 0.22.0 | <https://num.pyro.ai/> |
| Turing.jl | 0.49.0 | <https://turinglang.org/docs/> |
| Gen.jl | 0.4.9 | <https://www.gen.dev/docs/> |
| WebPPL | 0.9.15 | <http://docs.webppl.org/> |
| Probrel | 0.2.1 | [`README.md`](../README.md) |

## When to use which

<!-- non-goals:start -->
- **Stan, PyMC, NumPyro** — mature continuous statistics: automatic
  differentiation, NUTS and other gradient-based samplers, large models and data,
  and a large ecosystem. Choose them for regression, hierarchical models with
  continuous parameters, and any workload that needs tensors or a GPU.
- **Turing.jl, Gen.jl** — probabilistic programming inside a host language
  (Julia) with its whole ecosystem, and richer programmable inference: custom
  proposals, involutive MCMC, incremental computation. Choose them when the
  model must live next to other Julia code or needs inference Probrel does not
  have.
- **WebPPL** — the closest model of nested inference and an easy interactive
  environment in JavaScript. Choose it for quick exploration and teaching when
  static types are not needed.
<!-- non-goals:end -->

- **Probrel** — a small standalone typed core with explicit effects, explicit
  inference strategies and deterministic, bounded runs with stable diagnostics.
  Choose it for small discrete or dynamic models — hidden states, recursion,
  agents reasoning about agents — that must be checked, reproduced and reviewed.
  See [`why-probrel.md`](why-probrel.md).

## What each system costs you, compared with Probrel

| system | what Probrel does differently | what you give up with Probrel |
|---|---|---|
| Stan | a model is a program: branching, recursion and discrete latent variables are written directly | gradient-based inference and years of numerical refinement |
| PyMC, NumPyro | a separate language with static types and effects instead of a Python library | the Python ecosystem and autodiff |
| Turing.jl, Gen.jl | static types and a deliberately small core | programmable inference, autodiff and the Julia ecosystem |
| WebPPL | the same idea of inference as an expression, with types and checked effects | brevity of a dynamic language |
