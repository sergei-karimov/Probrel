# Kestrel stage 2 — математика без `NaN` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ни одно значение `Float` в Kestrel не бывает `NaN` (новый код `K0514`), перевод в `Int` не возвращает молча другое число, четырнадцать новых числовых функций и побитовый детерминизм трансцендентных функций через `libm`.

**Architecture:** Инвариант держит тип: `Value::Float(NotNan)`. Сэмплеры, плотности, статистики и печать распределений становятся fallible и сообщают `K0514` в месте возникновения; внутренние числа стратегий проверяются там же. Трансцендентные функции считает закреплённый `libm`, toolchain закреплён файлом.

**Tech Stack:** Rust workspace (`kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-infer`, `kestrel-cli`), `libm` 0.2.16, insta, cargo-mutants.

**Spec:** `docs/superpowers/specs/2026-10-30-kestrel-stage-2-math-design.md`

**Как получен план.** Весь код написан и проверен в отдельном клоне, разложен на шесть коммитов, после каждого из которых проходят `fmt`, `clippy -D warnings` и все тесты; план сгенерирован из этих коммитов скриптом, а затем повторён на чистом клоне с побайтовым совпадением итогового дерева. Дифф каждой задачи разделён на тесты и реализацию: шаг «тест падает» проверен при повторе. Исполнитель применяет диффы (`git apply`), а не пишет код заново; расхождение с диффом — повод остановиться и сообщить.

## Global Constraints

- Базовый коммит: `7c0a7fa` (ветка `stage-2-math`).
- `libm` закреплён `=0.2.16`, `default-features = false`; `sqrt`, `+ - * /`, `floor`, `ceil`, `trunc`, `round`, `abs` — аппаратные.
- Toolchain — `1.97.1` из `rust-toolchain.toml`; `rust-version = "1.85"` в `Cargo.toml` не меняется.
- `K0514` — «вычисление не дало допустимого числа»; `K0501` сохраняет смысл (Int, включая `div_floor`/`mod_floor` и перевод `Float` → `Int`); `K0506` — неверные параметры.
- Каждое сообщение `K0514` называет операцию и аргументы.
- `K0514`/`K0501` внутри `infer` прерывают весь вывод; частица или предложение MH молча не отбрасываются.
- Изменённые golden-файлы и снимки перечислены в задачах с причиной; молча снимки не перезаписываются.
- Проверка после каждой задачи: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`.
- Mutation gate по диффу этапа — ноль выживших и ноль таймаутов; `docs/mutation-baseline.txt` не растёт.

## Review Focus

- Печать распределения, у которого статистика не определена (сводка результата `infer` с `inf` и `-inf`): `K0514` на `print`/`to_string`, а не строка `NaN` — ячейки `numbers` с `print`/`to_string` результата `Importance`.
- `observe` на распределении с крайними параметрами (`Beta(MAX, MAX)`) под каждой стратегией: `K0514`, не `K0512` — `internal_numbers_are_undefined_where_they_arise`.
- Нули: `-0.0` и `0.0` в одной таблице `Categorical`/`Enumerate` — одна строка `0.0`; `sort` сохраняет знаки и порядок равных.
- Перевод в `Int` на границах: `9223372036854775807.0` — `K0501`, `-9223372036854775808.0` — допустимо, половины округляются от нуля.
- Значение нулевого веса с бесконечностью (отвергнутый наблюдением сэмпл) не делает `mean`/`variance` неопределёнными — `moments_of_inference_results_are_the_ieee_answers`.

## File Map

| Файл | Задача | Что меняется |
|---|---|---|
| `.github/workflows/ci.yml` | 1 | код |
| `.github/workflows/long-run.yml` | 1 | код |
| `Cargo.lock` | 1 | код |
| `Cargo.toml` | 1 | код |
| `clippy.toml` | 1 | код |
| `crates/kestrel-cli/tests/criteria.rs` | 1 | тест |
| `crates/kestrel-cli/tests/determinism.rs` | 1 | тест |
| `crates/kestrel-cli/tests/determinism/enumerate.ksr` | 1 | тест |
| `crates/kestrel-cli/tests/determinism/forward.ksr` | 1 | тест |
| `crates/kestrel-cli/tests/determinism/importance.ksr` | 1 | тест |
| `crates/kestrel-cli/tests/determinism/mh.ksr` | 1 | тест |
| `crates/kestrel-cli/tests/determinism/smc.ksr` | 1 | тест |
| `crates/kestrel-cli/tests/programs/inference.expected` | 1 | тест |
| `crates/kestrel-infer/Cargo.toml` | 1 | код |
| `crates/kestrel-infer/src/mh.rs` | 1 | код |
| `crates/kestrel-infer/src/smc.rs` | 1 | код |
| `crates/kestrel-infer/tests/conformance/lists.rs` | 1 | тест |
| `crates/kestrel-infer/tests/conformance/main.rs` | 1 | тест |
| `crates/kestrel-infer/tests/cyber_loss.rs` | 1 | тест |
| `crates/kestrel-infer/tests/smc.rs` | 1 | тест |
| `crates/kestrel-infer/tests/statistical.rs` | 1 | тест |
| `crates/kestrel-infer/tests/strategies.rs` | 1 | тест |
| `crates/kestrel-machine/Cargo.toml` | 1 | код |
| `crates/kestrel-machine/src/dist.rs` | 1 | код |
| `crates/kestrel-machine/src/lib.rs` | 1 | код |
| `crates/kestrel-machine/src/libm_corpus.rs` | 1 | код |
| `crates/kestrel-machine/src/num.rs` | 1 | код |
| `crates/kestrel-machine/src/prim.rs` | 1 | код |
| `rust-toolchain.toml` | 1 | код |
| `crates/kestrel-infer/src/driver.rs` | 2 | код |
| `crates/kestrel-infer/src/mh.rs` | 2 | код |
| `crates/kestrel-infer/tests/conformance/boundaries.rs` | 2 | тест |
| `crates/kestrel-infer/tests/conformance/main.rs` | 2 | тест |
| `crates/kestrel-infer/tests/conformance/numbers.rs` | 2 | тест |
| `crates/kestrel-infer/tests/conformance/witnesses.rs` | 2 | тест |
| `crates/kestrel-infer/tests/statistical.rs` | 2 | тест |
| `crates/kestrel-machine/src/dist.rs` | 2 | код |
| `crates/kestrel-machine/src/error.rs` | 2 | код |
| `crates/kestrel-machine/src/machine.rs` | 2 | код |
| `crates/kestrel-machine/src/prim.rs` | 2 | код |
| `crates/kestrel-machine/src/value.rs` | 2 | код |
| `crates/kestrel-machine/tests/errors.rs` | 2 | тест |
| `crates/kestrel-infer/src/driver.rs` | 3 | код |
| `crates/kestrel-infer/src/mh.rs` | 3 | код |
| `crates/kestrel-infer/src/smc.rs` | 3 | код |
| `crates/kestrel-infer/src/trace.rs` | 3 | код |
| `crates/kestrel-infer/tests/conformance/numbers.rs` | 3 | тест |
| `crates/kestrel-infer/tests/conformance/points.rs` | 3 | тест |
| `crates/kestrel-machine/src/dist.rs` | 3 | код |
| `crates/kestrel-machine/src/error.rs` | 3 | код |
| `crates/kestrel-machine/src/num.rs` | 3 | код |
| `crates/kestrel-machine/src/prim.rs` | 3 | код |
| `crates/kestrel-core/src/lower.rs` | 4 | код |
| `crates/kestrel-core/src/prim.rs` | 4 | код |
| `crates/kestrel-infer/tests/conformance/lists.rs` | 4 | тест |
| `crates/kestrel-infer/tests/conformance/numbers.rs` | 4 | тест |
| `crates/kestrel-machine/src/libm_corpus.rs` | 4 | код |
| `crates/kestrel-machine/src/num.rs` | 4 | код |
| `crates/kestrel-machine/src/prim.rs` | 4 | код |
| `crates/kestrel-types/src/prelude.rs` | 4 | код |
| `crates/kestrel-types/tests/prelude.rs` | 4 | тест |
| `README.md` | 5 | код |
| `crates/kestrel-cli/tests/programs/logit_regression.expected` | 5 | тест |
| `crates/kestrel-cli/tests/programs/logit_regression.ksr` | 5 | тест |
| `crates/kestrel-cli/tests/cli.rs` | 6 | тест |
| `crates/kestrel-infer/src/mh.rs` | 6 | код |
| `crates/kestrel-infer/tests/conformance/numbers.rs` | 6 | тест |
| `crates/kestrel-machine/src/dist.rs` | 6 | код |
| `crates/kestrel-machine/src/num.rs` | 6 | код |
| `crates/kestrel-machine/src/prim.rs` | 6 | код |
| `crates/kestrel-machine/src/value.rs` | 6 | код |

### Task 1: Трансцендентные функции через `libm`, закреплённый toolchain

Спецификация § 5. Все вызовы `exp`/`ln`/`ln_1p`/`exp_m1`/`log2`/`log10`/`powf`/`powi` вне тестов (`kestrel-machine/src/{dist,num,prim}.rs`, `kestrel-infer/src/{smc,mh}.rs`, включая Ланцош-`lgamma`) идут через `libm = "=0.2.16"` без default features; `sqrt`, арифметика и округления остаются аппаратными. `powi` тоже уходит на `libm::pow`: он не округляется корректно. `clippy.toml` запрещает std-методы, чтобы новый вызов не проскочил; тестовый код, считающий эталоны, разрешает lint явно. `rust-toolchain.toml` закрепляет `1.97.1`, CI ставит toolchain из этого файла (`rustup toolchain install --no-self-update`). Корпус `libm_corpus.rs` (модуль юнит-тестов, не отдельная цель — чтобы mutation gate не линковал лишнее) закрепляет `to_bits()` на границах; `tests/determinism.rs` закрепляет FNV-1a-хэш вывода seeded `infer` для каждой стратегии. Изменились два ожидаемых значения, оба на один ulp: `inference.expected` (Enumerate над Poisson, ближе к аналитическому) и ячейка `option_is_a_full_built_in_type` (`0.3` → `0.29999999999999993`: `libm::exp(ln 0.3)`). Скорость сэмплирования до/после — 2.85 с / 2.88 с, разницы нет.

**Files:**
- Code: `.github/workflows/ci.yml`
- Code: `.github/workflows/long-run.yml`
- Code: `Cargo.lock`
- Code: `Cargo.toml`
- Code: `clippy.toml`
- Code: `crates/kestrel-infer/Cargo.toml`
- Code: `crates/kestrel-infer/src/mh.rs`
- Code: `crates/kestrel-infer/src/smc.rs`
- Code: `crates/kestrel-machine/Cargo.toml`
- Code: `crates/kestrel-machine/src/dist.rs`
- Code: `crates/kestrel-machine/src/lib.rs`
- Code: `crates/kestrel-machine/src/libm_corpus.rs`
- Code: `crates/kestrel-machine/src/num.rs`
- Code: `crates/kestrel-machine/src/prim.rs`
- Code: `rust-toolchain.toml`
- Test: `crates/kestrel-cli/tests/criteria.rs`
- Test: `crates/kestrel-cli/tests/determinism.rs`
- Test: `crates/kestrel-cli/tests/determinism/enumerate.ksr`
- Test: `crates/kestrel-cli/tests/determinism/forward.ksr`
- Test: `crates/kestrel-cli/tests/determinism/importance.ksr`
- Test: `crates/kestrel-cli/tests/determinism/mh.ksr`
- Test: `crates/kestrel-cli/tests/determinism/smc.ksr`
- Test: `crates/kestrel-cli/tests/programs/inference.expected`
- Test: `crates/kestrel-infer/tests/conformance/lists.rs`
- Test: `crates/kestrel-infer/tests/conformance/main.rs`
- Test: `crates/kestrel-infer/tests/cyber_loss.rs`
- Test: `crates/kestrel-infer/tests/smc.rs`
- Test: `crates/kestrel-infer/tests/statistical.rs`
- Test: `crates/kestrel-infer/tests/strategies.rs`

**Interfaces:**
- Consumes: —
- Produces: workspace-зависимость `libm`; `clippy.toml` с `disallowed-methods`; `rust-toolchain.toml`; `kestrel_machine::libm_corpus` (cfg(test)); `crates/kestrel-cli/tests/determinism{.rs,/*.ksr}`.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-cli/tests/criteria.rs b/crates/kestrel-cli/tests/criteria.rs
index a827d822eb8a1b7cb13a003bf9ee7df8a5a90646..e619095b0af9373f8eb0518e2d195c820fe0fa82 100644
--- a/crates/kestrel-cli/tests/criteria.rs
+++ b/crates/kestrel-cli/tests/criteria.rs
@@ -8,6 +8,10 @@
 //! is checked here is that the example still produces the quantity that test
 //! judges.
 
+// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
+// (clippy.toml) binds the code under test, and an independent oracle is a feature.
+#![allow(clippy::disallowed_methods)]
+
 use std::path::{Path, PathBuf};
 use std::process::Command;
 
diff --git a/crates/kestrel-cli/tests/determinism.rs b/crates/kestrel-cli/tests/determinism.rs
new file mode 100644
index 0000000000000000000000000000000000000000..77c58065e3032400b319111e54553de63f09cee1
--- /dev/null
+++ b/crates/kestrel-cli/tests/determinism.rs
@@ -0,0 +1,73 @@
+//! The seeded half of the determinism corpus of stage 2 spec § 5: for each
+//! strategy, a program from `tests/determinism/` runs through the binary with a
+//! fixed seed, and a hash of everything it prints is pinned.
+//!
+//! **What it protects.** The guarantee that the same seed prints the same bits on
+//! macOS aarch64 and Linux x86_64 rests on construction — transcendental
+//! functions go through pure-Rust `libm` (clippy.toml forbids the std methods),
+//! the toolchain is pinned in `rust-toolchain.toml`. The programs print floats
+//! in full (shortest round-trip form), so one ulp anywhere in a sampler, a
+//! density, a weight or an acceptance test changes the hash. The hashes are
+//! pinned on the development machine (macOS aarch64) and must pass unchanged in
+//! CI (Linux x86_64); a mismatch on one platform means the construction broke
+//! somewhere. A deliberate change of a sampler changes the hashes too: then the
+//! failure prints the new output, and the new hash goes in with the reason.
+//!
+//! The bit corpus of the functions themselves is in
+//! `crates/kestrel-machine/src/libm_corpus.rs`.
+
+use std::path::Path;
+use std::process::Command;
+
+const SEED: &str = "7";
+
+/// `(program, FNV-1a 64 of its stdout)`, pinned on macOS aarch64.
+const PINNED: [(&str, u64); 5] = [
+    ("forward", 0x1f6b_a2f6_9485_463d),
+    ("importance", 0xc3c3_30cc_d6f8_61dd),
+    ("enumerate", 0xc0f2_805e_63f0_243c),
+    ("mh", 0x10a9_18e7_d681_fd79),
+    ("smc", 0x628f_939e_5aca_3f09),
+];
+
+/// FNV-1a, 64 bits: written out here so that the pinned values depend on
+/// nothing but these few lines.
+fn fnv1a(bytes: &[u8]) -> u64 {
+    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
+    for byte in bytes {
+        hash ^= u64::from(*byte);
+        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
+    }
+    hash
+}
+
+#[test]
+fn fnv1a_is_the_reference_function() {
+    // Published test vectors of FNV-1a 64.
+    assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
+    assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
+    assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
+}
+
+#[test]
+fn seeded_infer_prints_the_pinned_bits_for_every_strategy() {
+    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/determinism");
+    let mut failures = Vec::new();
+    for (name, want) in PINNED {
+        let path = dir.join(format!("{name}.ksr"));
+        let out = Command::new(env!("CARGO_BIN_EXE_kestrel"))
+            .args(["run", path.to_str().expect("utf-8 path"), "--seed", SEED])
+            .output()
+            .expect("run kestrel");
+        let stderr = String::from_utf8_lossy(&out.stderr);
+        assert_eq!(out.status.code(), Some(0), "{name}: {stderr}");
+        let got = fnv1a(&out.stdout);
+        if got != want {
+            failures.push(format!(
+                "{name}: hash {got:#018x}, pinned {want:#018x}; output:\n{}",
+                String::from_utf8_lossy(&out.stdout)
+            ));
+        }
+    }
+    assert!(failures.is_empty(), "{}", failures.join("\n"));
+}
diff --git a/crates/kestrel-cli/tests/determinism/enumerate.ksr b/crates/kestrel-cli/tests/determinism/enumerate.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..42ed15837ad7c099520f1c478d1b236dcc050476
--- /dev/null
+++ b/crates/kestrel-cli/tests/determinism/enumerate.ksr
@@ -0,0 +1,19 @@
+// Корпус детерминизма (этап 2, § 5): Enumerate — log_prob Poisson и Binomial
+// (ln, lgamma), logsumexp при нормировке, печать таблицы.
+enum Role { Victim, Perpetrator }
+model who(calls: List<Int>) -> (Role, Int) {
+    let role = sample(Categorical([(Victim, 0.3), (Perpetrator, 0.7)]))
+    let rate = match role {
+        Victim => 3.0
+        Perpetrator => 8.0
+    }
+    let k = sample(Binomial(6, 0.35))
+    for c in calls {
+        observe(Poisson(rate + to_float(k)), c)
+    }
+    (role, k)
+}
+let d = infer(Enumerate, who([6, 7, 9, 12]))
+print(d.table)
+print(d.log_evidence)
+print(d)
diff --git a/crates/kestrel-cli/tests/determinism/forward.ksr b/crates/kestrel-cli/tests/determinism/forward.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..9885c244d35dfb17ec22712d3fd63c106ae9adad
--- /dev/null
+++ b/crates/kestrel-cli/tests/determinism/forward.ksr
@@ -0,0 +1,16 @@
+// Корпус детерминизма (этап 2, § 5): Forward по Normal, Gamma (форма < 1 — ветка
+// с pow), Beta, Exponential, Poisson, Binomial и exp/log/pow в теле модели.
+model draw() -> Float {
+    let a = sample(Normal(1.0, 2.0))
+    let b = sample(Gamma(0.5, 2.0))
+    let c = sample(Beta(2.0, 5.0))
+    let e = sample(Exponential(3.0))
+    let k = sample(Poisson(40.0))
+    let n = sample(Binomial(200, 0.3))
+    a + b + c + e + pow(c, 1.5) + exp(-e) + log(b + 1.0) + to_float(k + n)
+}
+let d = infer(Forward(2000), draw())
+print(d.mean)
+print(d.variance)
+print(d.quantile(0.9))
+print(take(d.samples, 5))
diff --git a/crates/kestrel-cli/tests/determinism/importance.ksr b/crates/kestrel-cli/tests/determinism/importance.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..272393ae93902865cfec67a90a14cf4dbe99e8d7
--- /dev/null
+++ b/crates/kestrel-cli/tests/determinism/importance.ksr
@@ -0,0 +1,20 @@
+// Корпус детерминизма (этап 2, § 5): Importance — веса из log_prob Normal и
+// Binomial (ln, lgamma), нормировка весов, log Z и ESS.
+model fit(xs: List<Float>, counts: List<Int>) -> Float {
+    let mu = sample(Normal(0.0, 5.0))
+    let s = sample(Gamma(2.0, 1.0))
+    let p = sample(Beta(2.0, 2.0))
+    for x in xs {
+        observe(Normal(mu, s), x)
+    }
+    for c in counts {
+        observe(Binomial(10, p), c)
+    }
+    mu + p
+}
+let d = infer(Importance(3000), fit([1.2, 0.4, 2.1, 1.7], [3, 4, 6]))
+print(d.mean)
+print(d.variance)
+print(d.quantile(0.25))
+print(d.log_evidence)
+print(d.ess)
diff --git a/crates/kestrel-cli/tests/determinism/mh.ksr b/crates/kestrel-cli/tests/determinism/mh.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..04e8029bbec3abf4848af900c2b3b0fc663c6c2e
--- /dev/null
+++ b/crates/kestrel-cli/tests/determinism/mh.ksr
@@ -0,0 +1,18 @@
+// Корпус детерминизма (этап 2, § 5): MH — вероятность принятия (ln u < log α),
+// плотности Beta, Bernoulli и Normal, ESS цепочки.
+model coin(flips: List<Bool>, ys: List<Float>) -> Float {
+    let p = sample(Beta(1.0, 1.0))
+    let mu = sample(Normal(0.0, 3.0))
+    for f in flips {
+        observe(Bernoulli(p), f)
+    }
+    for y in ys {
+        observe(Normal(mu, 1.0), y)
+    }
+    p + mu
+}
+let d = infer(MH(3000, 300), coin([true, true, false, true, false, true, true], [0.9, 1.4, 0.2]))
+print(d.mean)
+print(d.variance)
+print(d.quantile(0.5))
+print(d.ess)
diff --git a/crates/kestrel-cli/tests/determinism/smc.ksr b/crates/kestrel-cli/tests/determinism/smc.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..4815444eef9fb05b45a0c3f9597b1ccd27508d49
--- /dev/null
+++ b/crates/kestrel-cli/tests/determinism/smc.ksr
@@ -0,0 +1,36 @@
+// Корпус детерминизма (этап 2, § 5): SMC — перевыборка по exp весов, log Z,
+// Poisson с параметром из Gamma.
+enum Threat { Calm, Planning, Imminent }
+fn step(s: Threat) -> List<(Threat, Float)> {
+    match s {
+        Calm => [(Calm, 0.8), (Planning, 0.2)]
+        Planning => [(Calm, 0.1), (Planning, 0.7), (Imminent, 0.2)]
+        Imminent => [(Planning, 0.3), (Imminent, 0.7)]
+    }
+}
+fn rate(s: Threat) -> Float {
+    match s {
+        Calm => 1.0
+        Planning => 4.0
+        Imminent => 9.0
+    }
+}
+model track(state: Threat, days: List<Int>, level: Float) -> Float {
+    observe(Poisson(rate(state) * level), head(days))
+    let rest = tail(days)
+    if is_empty(rest) {
+        level
+    } else {
+        track(sample(Categorical(step(state))), rest, level)
+    }
+}
+model watch(days: List<Int>) -> Float {
+    let level = sample(Gamma(4.0, 0.25))
+    track(sample(Categorical([(Calm, 0.9), (Planning, 0.1)])), days, level)
+}
+let d = infer(SMC(1000), watch([1, 0, 2, 5, 4, 8, 11]))
+print(d.mean)
+print(d.variance)
+print(d.log_evidence)
+print(d.ess)
+print(take(d.samples, 5))
diff --git a/crates/kestrel-cli/tests/programs/inference.expected b/crates/kestrel-cli/tests/programs/inference.expected
index ea5291746619107b2d63fc1fe5c7e09beb0114d3..0a19cf4aaa86b8ee343e651d46b3410b5d995e45 100644
--- a/crates/kestrel-cli/tests/programs/inference.expected
+++ b/crates/kestrel-cli/tests/programs/inference.expected
@@ -1,4 +1,4 @@
-0.0013883588819953827
+0.0013883588819953777
 -6.8502839932154
 точное распределение: 2 значений, log Z = -6.8503
   Victim       0.0014
diff --git a/crates/kestrel-infer/tests/conformance/lists.rs b/crates/kestrel-infer/tests/conformance/lists.rs
index 1901d7ada4eae17042fe6033d080d6ae04f217f1..10609640f25ac37da33075630c12d2019ead99d8 100644
--- a/crates/kestrel-infer/tests/conformance/lists.rs
+++ b/crates/kestrel-infer/tests/conformance/lists.rs
@@ -570,9 +570,11 @@ fn option_is_a_full_built_in_type() {
             "record R { o: Option<Int> }\nprint(R { o: Some(2) }.o)\n",
             Ok("Some(2)\n"),
         ),
+        // The weight is stored as `ln 0.3` and printed as `exp(ln 0.3)`; `libm::exp`
+        // (stage 2 spec § 5) lands one ulp below 0.3 where the platform `exp` hit it.
         (
             "model pick() -> Option<Int> {\n    if sample(Bernoulli(0.3)) { Some(1) } else { None }\n}\nprint(infer(Enumerate, pick()).table)\n",
-            Ok("[(None, 0.7), (Some(1), 0.3)]\n"),
+            Ok("[(None, 0.7), (Some(1), 0.29999999999999993)]\n"),
         ),
         (
             "print(xs_count())\nfn xs_count() -> Int { [1, 2].count(|x| x > 1) }\n",
diff --git a/crates/kestrel-infer/tests/conformance/main.rs b/crates/kestrel-infer/tests/conformance/main.rs
index 1c5a402fb62401d8e33d29d64b2f3054f709eeff..4b982a24c8ff0bd0d812fb2de7d7652ac0d7277f 100644
--- a/crates/kestrel-infer/tests/conformance/main.rs
+++ b/crates/kestrel-infer/tests/conformance/main.rs
@@ -26,6 +26,10 @@
 //! - `witnesses` — программа-свидетель на каждый код ошибки;
 //! - `codes` — что каждый код объявлен через макрос-регистр.
 
+// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
+// (clippy.toml) binds the code under test, and an independent oracle is a feature.
+#![allow(clippy::disallowed_methods)]
+
 #[macro_use]
 mod support;
 
diff --git a/crates/kestrel-infer/tests/cyber_loss.rs b/crates/kestrel-infer/tests/cyber_loss.rs
index e0b3d92ff19500a3841d3e08f93af28174f75402..e3e5577e99cf90fc5915e33404ff8499719e516b 100644
--- a/crates/kestrel-infer/tests/cyber_loss.rs
+++ b/crates/kestrel-infer/tests/cyber_loss.rs
@@ -1,3 +1,7 @@
+// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
+// (clippy.toml) binds the code under test, and an independent oracle is a feature.
+#![allow(clippy::disallowed_methods)]
+
 mod common;
 
 use common::{numbers, out_seeded};
diff --git a/crates/kestrel-infer/tests/smc.rs b/crates/kestrel-infer/tests/smc.rs
index 344a5c8af94f5f3a006be3318a84f75360773300..cbba9ea1b88083cd2dc45aeb2d7e998a94ea8b9c 100644
--- a/crates/kestrel-infer/tests/smc.rs
+++ b/crates/kestrel-infer/tests/smc.rs
@@ -1,6 +1,10 @@
 //! `SMC`: particles against exact answers, the evidence it reports, and the cases
 //! the filter's argument is about (plan-5 design § 5, § 9.1).
 
+// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
+// (clippy.toml) binds the code under test, and an independent oracle is a feature.
+#![allow(clippy::disallowed_methods)]
+
 mod common;
 
 use common::{
diff --git a/crates/kestrel-infer/tests/statistical.rs b/crates/kestrel-infer/tests/statistical.rs
index aec82094a9b829f5f920d1c902f4b6bc9b9b2145..5b291d277535fc9f6e6827ba696f732273d0421b 100644
--- a/crates/kestrel-infer/tests/statistical.rs
+++ b/crates/kestrel-infer/tests/statistical.rs
@@ -14,6 +14,10 @@
 //! before a merge. Every one of them is
 //! deterministic — the seeds are fixed — so a failure is a defect, never weather.
 
+// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
+// (clippy.toml) binds the code under test, and an independent oracle is a feature.
+#![allow(clippy::disallowed_methods)]
+
 mod common;
 
 use common::{numbers, out_seeded, with_inferred};
diff --git a/crates/kestrel-infer/tests/strategies.rs b/crates/kestrel-infer/tests/strategies.rs
index dd62c0170a62c8f802f3d0a21e8060b19f59bde2..ae24697255393c879df1bd9e8ca1326cee331911 100644
--- a/crates/kestrel-infer/tests/strategies.rs
+++ b/crates/kestrel-infer/tests/strategies.rs
@@ -3,6 +3,10 @@
 //! this file, and the shared contracts — limits, error codes, seeds — covering
 //! all five.
 
+// Reference values may use the std `f64` methods: the libm rule of stage 2 spec § 5
+// (clippy.toml) binds the code under test, and an independent oracle is a feature.
+#![allow(clippy::disallowed_methods)]
+
 mod common;
 
 use common::{close, err, numbers, out, run_with};
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-cli --test determinism`
Expected: FAIL — `seeded_infer_prints_the_pinned_bits_for_every_strategy` — хэши закреплены для `libm`, а машина ещё считает системной библиотекой.

- [ ] **Step 3: Реализация**

```diff
diff --git a/.github/workflows/ci.yml b/.github/workflows/ci.yml
index 90bec4a69e4777776e362d7b53c92493269279ae..41f187f1a9a7119616292cdf561477c17d5fa19b 100644
--- a/.github/workflows/ci.yml
+++ b/.github/workflows/ci.yml
@@ -22,9 +22,12 @@ jobs:
     timeout-minutes: 20
     steps:
       - uses: actions/checkout@v4
-      - uses: dtolnay/rust-toolchain@stable
-        with:
-          components: rustfmt, clippy
+      # Toolchain — из `rust-toolchain.toml`, единственного места, где записана версия
+      # (спецификация этапа 2, § 5). `rustup` на раннере уже есть; без аргументов
+      # `rustup toolchain install` ставит именно ту версию и компоненты, что в файле.
+      # Шаг стоит до кэша: ключ `rust-cache` включает версию `rustc`.
+      - name: Toolchain из rust-toolchain.toml
+        run: rustup toolchain install --no-self-update && rustc --version
       - uses: Swatinem/rust-cache@v2
       - name: Формат
         run: cargo fmt --all -- --check
@@ -55,7 +58,12 @@ jobs:
       - uses: actions/checkout@v4
         with:
           fetch-depth: 0
-      - uses: dtolnay/rust-toolchain@stable
+      # Toolchain — из `rust-toolchain.toml`, единственного места, где записана версия
+      # (спецификация этапа 2, § 5). `rustup` на раннере уже есть; без аргументов
+      # `rustup toolchain install` ставит именно ту версию и компоненты, что в файле.
+      # Шаг стоит до кэша: ключ `rust-cache` включает версию `rustc`.
+      - name: Toolchain из rust-toolchain.toml
+        run: rustup toolchain install --no-self-update && rustc --version
       - uses: Swatinem/rust-cache@v2
       - name: Установить cargo-mutants
         run: cargo install cargo-mutants --locked
diff --git a/.github/workflows/long-run.yml b/.github/workflows/long-run.yml
index 080d57b17537ed792d46775cb3f0f32de9f8940b..2c4b33168f2d11648a6676323aae2e1f4f1bf75a 100644
--- a/.github/workflows/long-run.yml
+++ b/.github/workflows/long-run.yml
@@ -29,7 +29,12 @@ jobs:
     timeout-minutes: 60
     steps:
       - uses: actions/checkout@v4
-      - uses: dtolnay/rust-toolchain@stable
+      # Toolchain — из `rust-toolchain.toml`, единственного места, где записана версия
+      # (спецификация этапа 2, § 5). `rustup` на раннере уже есть; без аргументов
+      # `rustup toolchain install` ставит именно ту версию и компоненты, что в файле.
+      # Шаг стоит до кэша: ключ `rust-cache` включает версию `rustc`.
+      - name: Toolchain из rust-toolchain.toml
+        run: rustup toolchain install --no-self-update && rustc --version
       - uses: Swatinem/rust-cache@v2
       # В release: в debug те же тесты идут минутами и объявленный ESS перестаёт быть
       # достижимым за разумное время.
@@ -46,7 +51,12 @@ jobs:
         shard: [1, 2, 3, 4]
     steps:
       - uses: actions/checkout@v4
-      - uses: dtolnay/rust-toolchain@stable
+      # Toolchain — из `rust-toolchain.toml`, единственного места, где записана версия
+      # (спецификация этапа 2, § 5). `rustup` на раннере уже есть; без аргументов
+      # `rustup toolchain install` ставит именно ту версию и компоненты, что в файле.
+      # Шаг стоит до кэша: ключ `rust-cache` включает версию `rustc`.
+      - name: Toolchain из rust-toolchain.toml
+        run: rustup toolchain install --no-self-update && rustc --version
       - uses: Swatinem/rust-cache@v2
       - name: Установить cargo-mutants
         run: cargo install cargo-mutants --locked
diff --git a/Cargo.lock b/Cargo.lock
index be54119b3651daea1983741c23f574e0e7c938ad..66e188c2a6d558cc9e6922fe3759f0123fdcfbf4 100644
--- a/Cargo.lock
+++ b/Cargo.lock
@@ -240,6 +240,7 @@ dependencies = [
  "kestrel-machine",
  "kestrel-syntax",
  "kestrel-types",
+ "libm",
  "rand_chacha",
  "rand_core",
  "siphasher",
@@ -253,6 +254,7 @@ dependencies = [
  "kestrel-core",
  "kestrel-syntax",
  "kestrel-types",
+ "libm",
  "rand_chacha",
  "rand_core",
 ]
@@ -280,6 +282,12 @@ version = "0.2.189"
 source = "registry+https://github.com/rust-lang/crates.io-index"
 checksum = "3eaf3ede3fee6db1a4c2ee091bf8a8b4dccdc6d17f656fb07896ee72867612f2"
 
+[[package]]
+name = "libm"
+version = "0.2.16"
+source = "registry+https://github.com/rust-lang/crates.io-index"
+checksum = "b6d2cec3eae94f9f509c767b45932f1ada8350c4bdb85af2fcab4a3c14807981"
+
 [[package]]
 name = "linux-raw-sys"
 version = "0.12.1"
diff --git a/Cargo.toml b/Cargo.toml
index c3a01efbdc1b4d143b635bc85bcd7172be5ff737..4a7e1d97ac583cd01351161a2549e2626fb2f946 100644
--- a/Cargo.toml
+++ b/Cargo.toml
@@ -21,3 +21,7 @@ rand_core = "0.10"
 rand_chacha = "0.10"
 siphasher = "1.0"
 serde_json = "1.0"
+# Transcendental functions in pure Rust, the same code on every platform (stage 2
+# spec § 5). Exact version and no `arch` feature: the guarantee is the code, not
+# the crate name.
+libm = { version = "=0.2.16", default-features = false }
diff --git a/clippy.toml b/clippy.toml
new file mode 100644
index 0000000000000000000000000000000000000000..1ef17dabca72f27c78f7e66978417ae673946ae0
--- /dev/null
+++ b/clippy.toml
@@ -0,0 +1,36 @@
+# Stage 2 spec § 5: transcendental functions go through the `libm` crate, never the
+# platform math library behind the std `f64` methods — the same seed must print the same
+# bits on macOS aarch64 and Linux x86_64. `sqrt`, `floor`, `ceil`, `trunc`, `round`, `abs`
+# stay: IEEE 754 fixes their result exactly. `powi` is here too: it is not correctly
+# rounded and its expansion is up to the compiler; use `libm::pow`. `mul_add` is a fused
+# operation the hardware may or may not have. Tests may use the std methods to compute
+# reference values (they allow the lint at the crate level).
+disallowed-methods = [
+    { path = "f64::exp", reason = "use libm::exp — stage 2 spec § 5" },
+    { path = "f64::exp2", reason = "use libm::exp2 — stage 2 spec § 5" },
+    { path = "f64::exp_m1", reason = "use libm::expm1 — stage 2 spec § 5" },
+    { path = "f64::ln", reason = "use libm::log — stage 2 spec § 5" },
+    { path = "f64::ln_1p", reason = "use libm::log1p — stage 2 spec § 5" },
+    { path = "f64::log", reason = "use libm::log (with a base: log(x) / log(b)) — stage 2 spec § 5" },
+    { path = "f64::log2", reason = "use libm::log2 — stage 2 spec § 5" },
+    { path = "f64::log10", reason = "use libm::log10 — stage 2 spec § 5" },
+    { path = "f64::powf", reason = "use libm::pow — stage 2 spec § 5" },
+    { path = "f64::powi", reason = "use libm::pow — stage 2 spec § 5" },
+    { path = "f64::sin", reason = "use libm::sin — stage 2 spec § 5" },
+    { path = "f64::cos", reason = "use libm::cos — stage 2 spec § 5" },
+    { path = "f64::tan", reason = "use libm::tan — stage 2 spec § 5" },
+    { path = "f64::sin_cos", reason = "use libm::sin_cos — stage 2 spec § 5" },
+    { path = "f64::asin", reason = "use libm::asin — stage 2 spec § 5" },
+    { path = "f64::acos", reason = "use libm::acos — stage 2 spec § 5" },
+    { path = "f64::atan", reason = "use libm::atan — stage 2 spec § 5" },
+    { path = "f64::atan2", reason = "use libm::atan2 — stage 2 spec § 5" },
+    { path = "f64::sinh", reason = "use libm::sinh — stage 2 spec § 5" },
+    { path = "f64::cosh", reason = "use libm::cosh — stage 2 spec § 5" },
+    { path = "f64::tanh", reason = "use libm::tanh — stage 2 spec § 5" },
+    { path = "f64::asinh", reason = "use libm::asinh — stage 2 spec § 5" },
+    { path = "f64::acosh", reason = "use libm::acosh — stage 2 spec § 5" },
+    { path = "f64::atanh", reason = "use libm::atanh — stage 2 spec § 5" },
+    { path = "f64::cbrt", reason = "use libm::cbrt — stage 2 spec § 5" },
+    { path = "f64::hypot", reason = "use libm::hypot — stage 2 spec § 5" },
+    { path = "f64::mul_add", reason = "use libm::fma — stage 2 spec § 5" },
+]
diff --git a/crates/kestrel-infer/Cargo.toml b/crates/kestrel-infer/Cargo.toml
index 0b171f70d95e7705638abf5b946d4a639bdd65ef..4409ccbccc61c7fa25ec89dff9dfccd5cff78fb8 100644
--- a/crates/kestrel-infer/Cargo.toml
+++ b/crates/kestrel-infer/Cargo.toml
@@ -10,6 +10,8 @@ kestrel-machine.workspace = true
 kestrel-syntax.workspace = true
 rand_chacha.workspace = true
 rand_core.workspace = true
+# `exp`, `ln`, `pow` through `libm`, never the platform math library.
+libm.workspace = true
 siphasher.workspace = true
 
 [dev-dependencies]
diff --git a/crates/kestrel-infer/src/mh.rs b/crates/kestrel-infer/src/mh.rs
index 51a3d8674d8d87b9ef6872c6deede9a443e87460..ac70e854f170bf3da0f6dbc03427da3d69bf162b 100644
--- a/crates/kestrel-infer/src/mh.rs
+++ b/crates/kestrel-infer/src/mh.rs
@@ -163,10 +163,10 @@ impl<'p> Driver<'p, '_, '_> {
             .filter(|a| **a == site || !proposed.contains(a))
             .cloned()
             .collect();
-        let log_q_fwd = -(trace.len() as f64).ln() + proposed.log_density_at(proposed.fresh());
-        let log_q_rev = -(proposed.len() as f64).ln() + trace.log_density_at(&stale);
+        let log_q_fwd = -libm::log(trace.len() as f64) + proposed.log_density_at(proposed.fresh());
+        let log_q_rev = -libm::log(proposed.len() as f64) + trace.log_density_at(&stale);
         let log_alpha = proposed.log_gamma() - trace.log_gamma() + log_q_rev - log_q_fwd;
-        let accept = log_alpha >= 0.0 || unit(rng).ln() < log_alpha;
+        let accept = log_alpha >= 0.0 || libm::log(unit(rng)) < log_alpha;
         Ok(accept.then_some((value, proposed)))
     }
 }
@@ -253,6 +253,8 @@ fn unit(rng: &mut ChaCha20Rng) -> f64 {
 }
 
 #[cfg(test)]
+// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
+#[allow(clippy::disallowed_methods)]
 mod tests {
     use super::*;
     use kestrel_core::ir::Tag;
diff --git a/crates/kestrel-infer/src/smc.rs b/crates/kestrel-infer/src/smc.rs
index 7b3d4a21bb40f25be3f0a13c49a1812627eba422..f5dbb1aa7ff8e5de5b454a43ff7708388eb81abd 100644
--- a/crates/kestrel-infer/src/smc.rs
+++ b/crates/kestrel-infer/src/smc.rs
@@ -53,7 +53,7 @@ impl<'p> Driver<'p, '_, '_> {
             .collect();
         // Normalized log weights: `log(1/n)` to begin with, and normalized again
         // after every step.
-        let start = -(n as f64).ln();
+        let start = -libm::log(n as f64);
         let mut log_w = vec![start; n];
         let mut log_z = 0.0;
         let mut step = 0usize;
@@ -153,7 +153,7 @@ fn resample<'p>(particles: &mut Vec<Particle<'p>>, log_w: &mut [f64], rng: &mut
         })
         .collect();
     *particles = copies;
-    let equal = -(n as f64).ln();
+    let equal = -libm::log(n as f64);
     for w in log_w.iter_mut() {
         *w = equal;
     }
@@ -182,8 +182,8 @@ fn systematic_indices(log_w: &[f64], u: f64) -> Vec<usize> {
         // exactly zero — which `unit` can return — a strict comparison would leave
         // the walk on a particle that has no weight at all, and copy it. A particle
         // with no weight is precisely what resampling exists to drop.
-        while index + 1 < n && cumulative + log_w[index].exp() * n as f64 - i as f64 <= u {
-            cumulative += log_w[index].exp() * n as f64;
+        while index + 1 < n && cumulative + libm::exp(log_w[index]) * n as f64 - i as f64 <= u {
+            cumulative += libm::exp(log_w[index]) * n as f64;
             index += 1;
         }
         chosen.push(index);
@@ -202,7 +202,7 @@ fn systematic_indices(log_w: &[f64], u: f64) -> Vec<usize> {
 /// statistical consequences. A decision worth making is worth naming.
 fn should_resample(log_w: &[f64], any_running: bool) -> bool {
     let n = log_w.len();
-    let ess = 1.0 / log_w.iter().map(|w| (2.0 * w).exp()).sum::<f64>();
+    let ess = 1.0 / log_w.iter().map(|w| libm::exp(2.0 * w)).sum::<f64>();
     ess < n as f64 / 2.0 && any_running
 }
 
@@ -211,6 +211,8 @@ fn unit(rng: &mut ChaCha20Rng) -> f64 {
 }
 
 #[cfg(test)]
+// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
+#[allow(clippy::disallowed_methods)]
 mod tests {
     use super::*;
 
diff --git a/crates/kestrel-machine/Cargo.toml b/crates/kestrel-machine/Cargo.toml
index 204e61f8984c7a58dae44b72642626212e59c60c..6f604fa65e99ac98ced2c2d475cfd1c95529d1bf 100644
--- a/crates/kestrel-machine/Cargo.toml
+++ b/crates/kestrel-machine/Cargo.toml
@@ -10,6 +10,8 @@ kestrel-syntax.workspace = true
 # Only the `RngCore` trait: the machine never creates a generator, the inference
 # driver passes one in.
 rand_core.workspace = true
+# `exp`, `ln`, `pow` through `libm`, never the platform math library.
+libm.workspace = true
 
 [dev-dependencies]
 # Only the tests compile programs from source; the machine itself never
diff --git a/crates/kestrel-machine/src/dist.rs b/crates/kestrel-machine/src/dist.rs
index 17054de183f7a07e6b1c67bdcb147ee21bcb037e..31c88a0c60eae5188d6e5a2287b092169754fe3c 100644
--- a/crates/kestrel-machine/src/dist.rs
+++ b/crates/kestrel-machine/src/dist.rs
@@ -325,9 +325,9 @@ fn no_negative_zero(x: f64) -> f64 {
 fn log_width(a: f64, b: f64) -> f64 {
     let width = b - a;
     if width.is_finite() {
-        width.ln()
+        libm::log(width)
     } else {
-        (0.5 * b - 0.5 * a).ln() + std::f64::consts::LN_2
+        libm::log(0.5 * b - 0.5 * a) + std::f64::consts::LN_2
     }
 }
 
@@ -391,7 +391,7 @@ fn std_normal(rng: &mut dyn Rng) -> f64 {
         let v = 2.0 * unit(rng) - 1.0;
         let s = u * u + v * v;
         if s > 0.0 && s < 1.0 {
-            return u * (-2.0 * s.ln() / s).sqrt();
+            return u * (-2.0 * libm::log(s) / s).sqrt();
         }
     }
 }
@@ -450,7 +450,7 @@ fn count_quantile(
     // A `q` this small lives where linear sums have no digits left; the log-space
     // walk answers it exactly.
     if q < 1e-12 {
-        let log_q = q.ln();
+        let log_q = libm::log(q);
         let mut log_f = log_pmf(from);
         let mut log_acc = f64::NEG_INFINITY;
         let mut k = from;
@@ -463,14 +463,14 @@ fn count_quantile(
             if r <= 0.0 {
                 return k as f64;
             }
-            log_f += r.ln();
+            log_f += libm::log(r);
             k += 1;
         }
     }
     // The walk starts at the mode, never at an edge of the window: forty sigma
     // out the pmf is below `1e-300` and underflows to zero, and a recurrence that
     // starts from zero stays there.
-    let at_mode = log_pmf(mode).exp();
+    let at_mode = libm::exp(log_pmf(mode));
     // Everything strictly below the mode, by walking down: `f(k−1) = f(k)/r(k−1)`.
     let mut below = 0.0;
     let mut f = at_mode;
@@ -630,15 +630,15 @@ impl Envelope {
     ///   carries `u` otherwise, and two multiplications and a division add three
     ///   more, so `|δ_r| ≤ 4u`. The **left** tail uses the reciprocal
     ///   `1/r(left−1)`, one division more: `2u` for `Poisson`, `5u` for `Binomial`.
-    /// - `r^d` through `powi`, which squares repeatedly: at most `2·log₂ d`
-    ///   multiplications, so `(1+u)^{2log₂ d} − 1 ≈ 2u·log₂ d`, on top of the
-    ///   ratio's own error amplified by the exponent, `d·|δ_r| ≤ 4u·d`.
+    /// - `r^d` through `libm::pow` (not `powi`, whose repeated squaring is
+    ///   neither correctly rounded nor the same code on every platform): its error
+    ///   is below one ulp, so at most `2u`, on top of the ratio's own error
+    ///   amplified by the exponent, `d·|δ_r| ≤ 4u·d`.
     /// - one multiplication by `f(edge)` and two in the acceptance test: `3u`.
     ///
-    /// Total `≤ 5u·d + 2u·log₂ d + 3u` in the worst case (the left tail of a
-    /// `Binomial`), and since `4ε·d = 8u·d` and `128ε = 256u ≥ 2u·log₂ d + 3u` for
-    /// every `d` an `f64` can hold, the term `4·ε·(d_max + 32)` covers all of it
-    /// with room. `d` is bounded too, and by the
+    /// Total `≤ 5u·d + 5u` in the worst case (the left tail of a `Binomial`),
+    /// and since `4ε·d = 8u·d` and `128ε = 256u ≥ 5u`, the term
+    /// `4·ε·(d_max + 32)` covers all of it with room. `d` is bounded too, and by the
     /// generator rather than by taste: `unit` returns a multiple of `2⁻⁵³`, so the
     /// smallest positive uniform is `2⁻⁵³` and `j = ⌊ln u / ln r⌋` can never exceed
     /// `ln(2⁻⁵³)/ln r` — 186 steps at λ = 30, 374 281 at λ = 10⁸, about 37 σ at
@@ -697,7 +697,7 @@ impl Envelope {
         let max_steps = |r: f64| {
             const U_MIN: f64 = 1.0 / (1u64 << 53) as f64;
             if r > 0.0 && r < 1.0 {
-                (U_MIN.ln() / r.ln()).ceil()
+                (libm::log(U_MIN) / libm::log(r)).ceil()
             } else {
                 0.0
             }
@@ -715,7 +715,7 @@ impl Envelope {
             mass_flat: (right - left + 1) as f64 * f_mode,
             mass_right: tail(f_right, ratio_right),
             mass_left: tail(f_left, ratio_left),
-            margin: 16.0 * f64::EPSILON * scale * scale.max(2.0).ln()
+            margin: 16.0 * f64::EPSILON * scale * libm::log(scale.max(2.0))
                 + 4.0 * f64::EPSILON * (max_steps(ratio_right).max(max_steps(ratio_left)) + 32.0),
         }
     }
@@ -724,9 +724,9 @@ impl Envelope {
         if k >= self.left && k <= self.right {
             self.f_mode
         } else if k > self.right {
-            self.f_right * self.ratio_right.powi((k - self.right) as i32)
+            self.f_right * libm::pow(self.ratio_right, (k - self.right) as f64)
         } else {
-            self.f_left * self.ratio_left.powi((self.left - k) as i32)
+            self.f_left * libm::pow(self.ratio_left, (self.left - k) as f64)
         }
     }
 
@@ -742,10 +742,10 @@ impl Envelope {
                 self.left + (unit(rng) * width) as i64
             } else if piece < self.mass_flat + self.mass_right {
                 // Geometric with ratio `ratio_right`, starting one past the piece.
-                let j = (unit_open(rng).ln() / self.ratio_right.ln()) as i64;
+                let j = (libm::log(unit_open(rng)) / libm::log(self.ratio_right)) as i64;
                 self.right.saturating_add(1).saturating_add(j)
             } else {
-                let j = (unit_open(rng).ln() / self.ratio_left.ln()) as i64;
+                let j = (libm::log(unit_open(rng)) / libm::log(self.ratio_left)) as i64;
                 self.left.saturating_sub(1).saturating_sub(j)
             };
             if k < self.lo || self.hi.is_some_and(|h| k > h) {
@@ -815,7 +815,7 @@ fn sample_outward(
 fn std_gamma(rng: &mut dyn Rng, shape: f64) -> f64 {
     if shape < 1.0 {
         let g = std_gamma(rng, shape + 1.0);
-        return g * unit_open(rng).powf(1.0 / shape);
+        return g * libm::pow(unit_open(rng), 1.0 / shape);
     }
     let d = shape - 1.0 / 3.0;
     let c = 1.0 / (9.0 * d).sqrt();
@@ -827,7 +827,7 @@ fn std_gamma(rng: &mut dyn Rng, shape: f64) -> f64 {
         }
         let v = v * v * v;
         let u = unit_open(rng);
-        if u.ln() < 0.5 * x * x + d - d * v + d * (v.ln()) {
+        if libm::log(u) < 0.5 * x * x + d - d * v + d * (libm::log(v)) {
             return d * v;
         }
     }
@@ -847,7 +847,11 @@ fn numeric(v: &Value<'_>) -> f64 {
 
 /// `log(x)` that stays `-inf` instead of producing `NaN` at zero.
 fn ln_or_neg_inf(x: f64) -> f64 {
-    if x > 0.0 { x.ln() } else { f64::NEG_INFINITY }
+    if x > 0.0 {
+        libm::log(x)
+    } else {
+        f64::NEG_INFINITY
+    }
 }
 
 impl<'p> Builtin<'p> {
@@ -875,7 +879,7 @@ impl<'p> Builtin<'p> {
                 // The span is computed in i128: `UniformInt(i64::MIN, i64::MAX)`
                 // is a valid distribution whose width overflows i64.
                 Value::Int(k) if k >= lo && k <= hi => {
-                    no_negative_zero(-((int_span(*lo, *hi) as f64).ln()))
+                    no_negative_zero(-(libm::log(int_span(*lo, *hi) as f64)))
                 }
                 _ => f64::NEG_INFINITY,
             },
@@ -898,13 +902,13 @@ impl<'p> Builtin<'p> {
             Builtin::Poisson(lambda) => match v {
                 Value::Int(k) if *k >= 0 => {
                     let k = *k as f64;
-                    k * lambda.ln() - lambda - lgamma(k + 1.0)
+                    k * libm::log(*lambda) - lambda - lgamma(k + 1.0)
                 }
                 _ => f64::NEG_INFINITY,
             },
             Builtin::Normal(mu, sigma) => {
                 let z = (numeric(v) - mu) / sigma;
-                -0.5 * z * z - sigma.ln() - 0.5 * std::f64::consts::TAU.ln()
+                -0.5 * z * z - libm::log(*sigma) - 0.5 * libm::log(std::f64::consts::TAU)
             }
             Builtin::Uniform(a, b) => {
                 let x = numeric(v);
@@ -919,7 +923,9 @@ impl<'p> Builtin<'p> {
                 if x <= 0.0 || x >= 1.0 {
                     return f64::NEG_INFINITY;
                 }
-                (alpha - 1.0) * x.ln() + (beta - 1.0) * (1.0 - x).ln() + lgamma(alpha + beta)
+                (alpha - 1.0) * libm::log(x)
+                    + (beta - 1.0) * libm::log(1.0 - x)
+                    + lgamma(alpha + beta)
                     - lgamma(*alpha)
                     - lgamma(*beta)
             }
@@ -928,14 +934,14 @@ impl<'p> Builtin<'p> {
                 if x <= 0.0 {
                     return f64::NEG_INFINITY;
                 }
-                shape * rate.ln() + (shape - 1.0) * x.ln() - rate * x - lgamma(*shape)
+                shape * libm::log(*rate) + (shape - 1.0) * libm::log(x) - rate * x - lgamma(*shape)
             }
             Builtin::Exponential(rate) => {
                 let x = numeric(v);
                 if x < 0.0 {
                     f64::NEG_INFINITY
                 } else {
-                    rate.ln() - rate * x
+                    libm::log(*rate) - rate * x
                 }
             }
         }
@@ -976,7 +982,7 @@ impl<'p> Builtin<'p> {
             }
             Builtin::Binomial(n, p) => {
                 let mode = (((*n as f64 + 1.0) * p).floor() as i64).clamp(0, *n);
-                let pmf = |k: i64| self.log_prob(&Value::Int(k)).exp();
+                let pmf = |k: i64| libm::exp(self.log_prob(&Value::Int(k)));
                 let mean = *n as f64 * p;
                 if mean.min(*n as f64 - mean) < 10.0 {
                     // A narrow distribution: the walk touches a handful of terms,
@@ -997,7 +1003,7 @@ impl<'p> Builtin<'p> {
             Builtin::Poisson(lambda) => {
                 if *lambda < 30.0 {
                     // Knuth: multiply uniforms until the product drops below e^-λ.
-                    let limit = (-lambda).exp();
+                    let limit = libm::exp(-lambda);
                     let mut product = unit_open(rng);
                     let mut k = 0i64;
                     while product > limit {
@@ -1008,7 +1014,7 @@ impl<'p> Builtin<'p> {
                 } else {
                     // Above 30 the walk from the mode costs O(√λ) pmf evaluations
                     // per draw; the envelope costs about 1.28 attempts at any λ.
-                    let pmf = |k: i64| self.log_prob(&Value::Int(k)).exp();
+                    let pmf = |k: i64| libm::exp(self.log_prob(&Value::Int(k)));
                     let envelope = Envelope::new(
                         lambda.floor() as i64,
                         lambda.sqrt(),
@@ -1032,7 +1038,7 @@ impl<'p> Builtin<'p> {
                 Value::Float(x / (x + y))
             }
             Builtin::Gamma(shape, rate) => Value::Float(std_gamma(rng, *shape) / rate),
-            Builtin::Exponential(rate) => Value::Float(-unit_open(rng).ln() / rate),
+            Builtin::Exponential(rate) => Value::Float(-libm::log(unit_open(rng)) / rate),
         }
     }
 
@@ -1061,7 +1067,7 @@ impl<'p> Builtin<'p> {
                     .collect(),
             ),
             Builtin::UniformInt(lo, hi) => {
-                let log_p = no_negative_zero(-((int_span(*lo, *hi) as f64).ln()));
+                let log_p = no_negative_zero(-(libm::log(int_span(*lo, *hi) as f64)));
                 Some((*lo..=*hi).map(|k| (Value::Int(k), log_p)).collect())
             }
             Builtin::Binomial(n, _) => Some(
@@ -1226,7 +1232,7 @@ impl<'p> Builtin<'p> {
                     // `-ln(1)/rate`, which is negative zero, and a loss printed as
                     // `-0.0` sends its reader looking for a sign error that is not
                     // there. Every other value is unchanged — adding zero is exact.
-                    no_negative_zero(-(1.0 - q).ln() / rate)
+                    no_negative_zero(-libm::log(1.0 - q) / rate)
                 }
             }
             Builtin::Beta(..) | Builtin::Gamma(..) => return None,
@@ -1240,7 +1246,7 @@ fn discrete_quantile(support: &[(Value<'_>, f64)], q: f64) -> f64 {
     let mut acc = 0.0;
     let mut last = None;
     for (v, log_p) in support {
-        let p = log_p.exp();
+        let p = libm::exp(*log_p);
         // A zero-probability entry is not an answer: at q = 0 the quantile is the
         // smallest value that can actually occur.
         if p <= 0.0 {
@@ -1303,7 +1309,7 @@ impl<'p> Dist<'p> {
     /// that are all the same.
     pub fn chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Self, BuildError> {
         check_weights(&points)?;
-        let total = (points.len() as f64).ln();
+        let total = libm::log(points.len() as f64);
         let points = points
             .into_iter()
             .map(|(v, _)| (v, -total))
@@ -1466,7 +1472,7 @@ impl<'p> Dist<'p> {
                 // it is the familiar `1 / Σw²`; with weights that sum to one only up to
                 // the rounding of `exp(ln w)`, it is the form that still answers `n` for
                 // `n` equal weights.
-                let sum_sq = compensated_sum(points.iter().map(|(_, w)| (2.0 * w).exp()));
+                let sum_sq = compensated_sum(points.iter().map(|(_, w)| libm::exp(2.0 * w)));
                 let total = total_weight(points);
                 Some(normalized(total * total, sum_sq))
             }
@@ -1487,7 +1493,7 @@ impl<'p> Dist<'p> {
         };
         Some(Ok(log_table
             .into_iter()
-            .map(|(v, log_p)| (v, log_p.exp()))
+            .map(|(v, log_p)| (v, libm::exp(log_p)))
             .collect()))
     }
 
@@ -1507,13 +1513,13 @@ impl<'p> Dist<'p> {
             Dist::Exact { table, .. } => Some(
                 table
                     .iter()
-                    .map(|(v, log_p)| (v.clone(), log_p.exp()))
+                    .map(|(v, log_p)| (v.clone(), libm::exp(*log_p)))
                     .collect(),
             ),
             Dist::Empirical { points, .. } => Some(
                 points
                     .iter()
-                    .map(|(v, log_w)| (v.clone(), log_w.exp()))
+                    .map(|(v, log_w)| (v.clone(), libm::exp(*log_w)))
                     .collect(),
             ),
         }
@@ -1575,7 +1581,7 @@ fn pick<'p>(points: &[(Value<'p>, f64)], rng: &mut dyn Rng) -> Value<'p> {
     let mut acc = 0.0;
     let mut last = None;
     for (v, log_w) in points {
-        let w = log_w.exp();
+        let w = libm::exp(*log_w);
         if w <= 0.0 {
             continue;
         }
@@ -1625,7 +1631,7 @@ fn compensated_sum(terms: impl Iterator<Item = f64>) -> f64 {
 /// starting value, vacuously), and there is no code path that reaches it with an
 /// unvalidated weight to say what would happen instead.
 fn total_weight(points: &[(Value<'_>, f64)]) -> f64 {
-    compensated_sum(points.iter().map(|(_, log_w)| log_w.exp()))
+    compensated_sum(points.iter().map(|(_, log_w)| libm::exp(*log_w)))
 }
 
 /// Divides by the total weight when there is one to divide by. A total of zero means
@@ -1672,13 +1678,17 @@ fn weighted_mean(points: &[(Value<'_>, f64)]) -> f64 {
     if !base.is_finite() {
         // Shifting by an infinity would turn every difference into `NaN`, and shifting
         // by a `NaN` already is one; the plain form at least answers the infinity.
-        let sum = compensated_sum(points.iter().map(|(v, log_w)| numeric(v) * log_w.exp()));
+        let sum = compensated_sum(
+            points
+                .iter()
+                .map(|(v, log_w)| numeric(v) * libm::exp(*log_w)),
+        );
         return normalized(sum, total_weight(points));
     }
     let offset = compensated_sum(
         points
             .iter()
-            .map(|(v, log_w)| (numeric(v) - base) * log_w.exp()),
+            .map(|(v, log_w)| (numeric(v) - base) * libm::exp(*log_w)),
     );
     base + normalized(offset, total_weight(points))
 }
@@ -1687,7 +1697,7 @@ fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
     let mean = weighted_mean(points);
     let sum = compensated_sum(points.iter().map(|(v, log_w)| {
         let d = numeric(v) - mean;
-        d * d * log_w.exp()
+        d * d * libm::exp(*log_w)
     }));
     normalized(sum, total_weight(points))
 }
@@ -1697,7 +1707,7 @@ fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
 fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
     let mut sorted: Vec<(f64, f64)> = points
         .iter()
-        .map(|(v, log_w)| (numeric(v), log_w.exp()))
+        .map(|(v, log_w)| (numeric(v), libm::exp(*log_w)))
         .collect();
     sorted.sort_by(|(a, _), (b, _)| a.total_cmp(b));
     let mut acc = 0.0;
@@ -1835,7 +1845,7 @@ fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> String {
             }
             _ => points
                 .iter()
-                .map(|(v, log_w)| (v.clone(), log_w.exp()))
+                .map(|(v, log_w)| (v.clone(), libm::exp(*log_w)))
                 .collect(),
         };
         let shown = table.len().min(max_rows);
@@ -1868,7 +1878,7 @@ fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> String {
 fn histogram(points: &[(Value<'_>, f64)], bins: usize) -> String {
     let xs: Vec<(f64, f64)> = points
         .iter()
-        .map(|(v, log_w)| (numeric(v), log_w.exp()))
+        .map(|(v, log_w)| (numeric(v), libm::exp(*log_w)))
         .collect();
     let lo = xs.iter().map(|(x, _)| *x).fold(f64::INFINITY, f64::min);
     let hi = xs.iter().map(|(x, _)| *x).fold(f64::NEG_INFINITY, f64::max);
@@ -1914,6 +1924,8 @@ fn histogram(points: &[(Value<'_>, f64)], bins: usize) -> String {
 }
 
 #[cfg(test)]
+// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
+#[allow(clippy::disallowed_methods)]
 mod tests {
     use rand_chacha::ChaCha20Rng;
     use rand_core::SeedableRng;
diff --git a/crates/kestrel-machine/src/lib.rs b/crates/kestrel-machine/src/lib.rs
index 800639d89c2fa9bd2271477bcfa11c14908ca4b0..b092e6f677cd4e20ef292c2e5cac4e28d5d20b83 100644
--- a/crates/kestrel-machine/src/lib.rs
+++ b/crates/kestrel-machine/src/lib.rs
@@ -7,6 +7,8 @@
 pub mod addr;
 pub mod dist;
 pub mod error;
+#[cfg(test)]
+mod libm_corpus;
 mod list;
 mod machine;
 pub mod num;
diff --git a/crates/kestrel-machine/src/libm_corpus.rs b/crates/kestrel-machine/src/libm_corpus.rs
new file mode 100644
index 0000000000000000000000000000000000000000..cca45491fcf3b36ad80ac5d40921191e1a6127fe
--- /dev/null
+++ b/crates/kestrel-machine/src/libm_corpus.rs
@@ -0,0 +1,379 @@
+//! The bit corpus of stage 2 spec § 5: `to_bits()` of every transcendental
+//! function Kestrel computes, on a fixed set of inputs that includes the
+//! boundaries of § 4 (`0`, `-0.0`, `±inf`, subnormals, the largest finite, `1`
+//! and its neighbours, the overflow and underflow edges of `exp`).
+//!
+//! **What it protects.** The guarantee that a seeded `infer` prints the same bits
+//! on macOS aarch64 and Linux x86_64 rests on construction: both run the same
+//! pure-Rust `libm` code (exact version, no `arch` feature), never the platform
+//! math library. A finite corpus cannot prove that for all inputs; it catches
+//! the construction breaking — a `libm` upgrade, the `arch` feature switched on,
+//! a platform-specific branch, a std method slipping back in under `lgamma`. The
+//! table is pinned on the development machine (macOS aarch64) and must pass
+//! unchanged in CI (Linux x86_64); a mismatch on one platform means the bits are
+//! no longer the same code's bits.
+//!
+//! A `NaN` result is pinned as `NaN`, not by its bits: the sign of a default `NaN`
+//! is a property of the hardware (x86 sets it, aarch64 does not), and Kestrel
+//! never lets a `NaN` reach a program value anyway (§ 3).
+//!
+//! It lives in the crate's unit tests rather than in `tests/`: one more
+//! integration target is one more link for every mutant of the mutation gate.
+
+use crate::num::lgamma;
+
+/// Inputs for the one-argument functions.
+const UNARY: [f64; 26] = [
+    0.0,
+    -0.0,
+    f64::INFINITY,
+    f64::NEG_INFINITY,
+    5e-324,            // smallest subnormal
+    f64::MIN_POSITIVE, // smallest normal
+    1e-300,
+    1e-10,
+    0.3,
+    0.5,
+    0.9999999999999999, // 1 − ε/2
+    1.0,
+    1.0000000000000002, // 1 + ε
+    2.0,
+    10.0,
+    709.782712893384, // largest x with finite exp(x)
+    710.0,
+    -745.1332191019411, // smallest x with exp(x) > 0
+    -746.0,
+    1e300,
+    f64::MAX,
+    -1e-10,
+    -0.5,
+    -1.0,
+    -2.0,
+    -f64::MAX,
+];
+
+/// Inputs for `lgamma`, which is defined here only for `x > 0` (§ 4.1).
+const LGAMMA: [f64; 21] = [
+    5e-324,
+    f64::MIN_POSITIVE,
+    1e-300,
+    1e-10,
+    0.3,
+    0.5,
+    0.9999999999999999,
+    1.0,
+    1.0000000000000002,
+    1.5,
+    2.0,
+    2.5,
+    10.0,
+    100.5,
+    171.6,
+    1e7,
+    1e8,
+    1.5e8, // past the switch to Stirling's series
+    1e300,
+    f64::MAX,
+    f64::INFINITY,
+];
+
+/// `(x, y)` for `pow`: the special cases § 4.2 fixes, the `NaN` case it turns
+/// into an error, and ordinary points (the `Poisson` envelope's `r^d`).
+const POW: [(f64, f64); 30] = [
+    (2.0, 0.0),
+    (f64::INFINITY, -0.0),
+    (f64::NEG_INFINITY, 0.0),
+    (1.0, f64::INFINITY),
+    (1.0, -7.5),
+    (-1.0, f64::INFINITY),
+    (-1.0, f64::NEG_INFINITY),
+    (0.0, -3.0),
+    (-0.0, -3.0),
+    (0.0, -2.0),
+    (-0.0, -2.0),
+    (-0.0, -0.5),
+    (2.0, f64::INFINITY),
+    (0.5, f64::INFINITY),
+    (2.0, f64::NEG_INFINITY),
+    (f64::NEG_INFINITY, 3.0),
+    (f64::NEG_INFINITY, 2.0),
+    (f64::NEG_INFINITY, -3.0),
+    (-2.0, 3.0),
+    (-8.0, 1.0 / 3.0),
+    (2.0, 0.5),
+    (10.0, -300.0),
+    (2.0, 1024.0),
+    (2.0, -1075.0),
+    (0.3, 2.5),
+    (1.0000000000000002, 1e16),
+    (0.9, 50.0),
+    (0.75, 374281.0),
+    (5e-324, 0.5),
+    (f64::MAX, 0.5),
+];
+
+fn bits(y: f64) -> String {
+    if y.is_nan() {
+        "NaN".to_string()
+    } else {
+        format!("{:#018x}", y.to_bits())
+    }
+}
+
+/// One line per evaluation: `name(input) = bits`.
+fn corpus() -> Vec<String> {
+    type Unary = (&'static str, fn(f64) -> f64);
+    let unary: [Unary; 6] = [
+        ("exp", libm::exp),
+        ("log", libm::log),
+        ("log1p", libm::log1p),
+        ("expm1", libm::expm1),
+        ("log2", libm::log2),
+        ("log10", libm::log10),
+    ];
+    let mut lines = Vec::new();
+    for (name, f) in unary {
+        for x in UNARY {
+            lines.push(format!("{name}({x:?}) = {}", bits(f(x))));
+        }
+    }
+    for x in LGAMMA {
+        lines.push(format!("lgamma({x:?}) = {}", bits(lgamma(x))));
+    }
+    for (x, y) in POW {
+        lines.push(format!("pow({x:?}, {y:?}) = {}", bits(libm::pow(x, y))));
+    }
+    lines
+}
+
+/// Pinned on macOS aarch64 with `libm` 0.2.16 (no `arch`) and Rust 1.97.1.
+const PINNED: &str = "\
+exp(0.0) = 0x3ff0000000000000
+exp(-0.0) = 0x3ff0000000000000
+exp(inf) = 0x7ff0000000000000
+exp(-inf) = 0x0000000000000000
+exp(5e-324) = 0x3ff0000000000000
+exp(2.2250738585072014e-308) = 0x3ff0000000000000
+exp(1e-300) = 0x3ff0000000000000
+exp(1e-10) = 0x3ff000000006df38
+exp(0.3) = 0x3ff599058c8c1a96
+exp(0.5) = 0x3ffa61298e1e069c
+exp(0.9999999999999999) = 0x4005bf0a8b145769
+exp(1.0) = 0x4005bf0a8b14576a
+exp(1.0000000000000002) = 0x4005bf0a8b14576b
+exp(2.0) = 0x401d8e64b8d4ddae
+exp(10.0) = 0x40d5829dcf950560
+exp(709.782712893384) = 0x7fefffffffffff2a
+exp(710.0) = 0x7ff0000000000000
+exp(-745.1332191019411) = 0x0000000000000001
+exp(-746.0) = 0x0000000000000000
+exp(1e300) = 0x7ff0000000000000
+exp(1.7976931348623157e308) = 0x7ff0000000000000
+exp(-1e-10) = 0x3feffffffff24190
+exp(-0.5) = 0x3fe368b2fc6f960a
+exp(-1.0) = 0x3fd78b56362cef38
+exp(-2.0) = 0x3fc152aaa3bf81cc
+exp(-1.7976931348623157e308) = 0x0000000000000000
+log(0.0) = 0xfff0000000000000
+log(-0.0) = 0xfff0000000000000
+log(inf) = 0x7ff0000000000000
+log(-inf) = NaN
+log(5e-324) = 0xc0874385446d71c3
+log(2.2250738585072014e-308) = 0xc086232bdd7abcd2
+log(1e-300) = 0xc085963447f87fb5
+log(1e-10) = 0xc037069e2aa2aa5b
+log(0.3) = 0xbff34378fcbda721
+log(0.5) = 0xbfe62e42fefa39ef
+log(0.9999999999999999) = 0xbca0000000000000
+log(1.0) = 0x0000000000000000
+log(1.0000000000000002) = 0x3cafffffffffffff
+log(2.0) = 0x3fe62e42fefa39ef
+log(10.0) = 0x40026bb1bbb55516
+log(709.782712893384) = 0x401a428494faf1b1
+log(710.0) = 0x401a42d4d1ff8154
+log(-745.1332191019411) = NaN
+log(-746.0) = NaN
+log(1e300) = 0x4085963447f87fb5
+log(1.7976931348623157e308) = 0x40862e42fefa39ef
+log(-1e-10) = NaN
+log(-0.5) = NaN
+log(-1.0) = NaN
+log(-2.0) = NaN
+log(-1.7976931348623157e308) = NaN
+log1p(0.0) = 0x0000000000000000
+log1p(-0.0) = 0x8000000000000000
+log1p(inf) = 0x7ff0000000000000
+log1p(-inf) = NaN
+log1p(5e-324) = 0x0000000000000001
+log1p(2.2250738585072014e-308) = 0x0010000000000000
+log1p(1e-300) = 0x01a56e1fc2f8f359
+log1p(1e-10) = 0x3ddb7cdfd9d1d693
+log1p(0.3) = 0x3fd0ca937be1b9dc
+log1p(0.5) = 0x3fd9f323ecbf984c
+log1p(0.9999999999999999) = 0x3fe62e42fefa39ef
+log1p(1.0) = 0x3fe62e42fefa39ef
+log1p(1.0000000000000002) = 0x3fe62e42fefa39f0
+log1p(2.0) = 0x3ff193ea7aad030a
+log1p(10.0) = 0x40032ee3b77f374c
+log1p(709.782712893384) = 0x401a43f5a6e6b0c2
+log1p(710.0) = 0x401a4445c70632f8
+log1p(-745.1332191019411) = NaN
+log1p(-746.0) = NaN
+log1p(1e300) = 0x4085963447f87fb5
+log1p(1.7976931348623157e308) = 0x40862e42fefa39ef
+log1p(-1e-10) = 0xbddb7cdfd9dda4e3
+log1p(-0.5) = 0xbfe62e42fefa39ef
+log1p(-1.0) = 0xfff0000000000000
+log1p(-2.0) = NaN
+log1p(-1.7976931348623157e308) = NaN
+expm1(0.0) = 0x0000000000000000
+expm1(-0.0) = 0x8000000000000000
+expm1(inf) = 0x7ff0000000000000
+expm1(-inf) = 0xbff0000000000000
+expm1(5e-324) = 0x0000000000000001
+expm1(2.2250738585072014e-308) = 0x0010000000000000
+expm1(1e-300) = 0x01a56e1fc2f8f359
+expm1(1e-10) = 0x3ddb7cdfd9dda4e3
+expm1(0.3) = 0x3fd6641632306a56
+expm1(0.5) = 0x3fe4c2531c3c0d38
+expm1(0.9999999999999999) = 0x3ffb7e151628aed1
+expm1(1.0) = 0x3ffb7e151628aed2
+expm1(1.0000000000000002) = 0x3ffb7e151628aed6
+expm1(2.0) = 0x40198e64b8d4ddae
+expm1(10.0) = 0x40d5825dcf950560
+expm1(709.782712893384) = 0x7fefffffffffff2a
+expm1(710.0) = 0x7ff0000000000000
+expm1(-745.1332191019411) = 0xbff0000000000000
+expm1(-746.0) = 0xbff0000000000000
+expm1(1e300) = 0x7ff0000000000000
+expm1(1.7976931348623157e308) = 0x7ff0000000000000
+expm1(-1e-10) = 0xbddb7cdfd9d1d693
+expm1(-0.5) = 0xbfd92e9a0720d3ec
+expm1(-1.0) = 0xbfe43a54e4e98864
+expm1(-2.0) = 0xbfebab5557101f8d
+expm1(-1.7976931348623157e308) = 0xbff0000000000000
+log2(0.0) = 0xfff0000000000000
+log2(-0.0) = 0xfff0000000000000
+log2(inf) = 0x7ff0000000000000
+log2(-inf) = NaN
+log2(5e-324) = 0xc090c80000000000
+log2(2.2250738585072014e-308) = 0xc08ff00000000000
+log2(1e-300) = 0xc08f24a09f1a8b89
+log2(1e-10) = 0xc0409c1165ec0627
+log2(0.3) = 0xbffbca9c6f53897b
+log2(0.5) = 0xbff0000000000000
+log2(0.9999999999999999) = 0xbca71547652b82fe
+log2(1.0) = 0x0000000000000000
+log2(1.0000000000000002) = 0x3cb71547652b82fd
+log2(2.0) = 0x3ff0000000000000
+log2(10.0) = 0x400a934f0979a371
+log2(709.782712893384) = 0x4022f14588b1f44a
+log2(710.0) = 0x4022f17f69e84b95
+log2(-745.1332191019411) = NaN
+log2(-746.0) = NaN
+log2(1e300) = 0x408f24a09f1a8b89
+log2(1.7976931348623157e308) = 0x4090000000000000
+log2(-1e-10) = NaN
+log2(-0.5) = NaN
+log2(-1.0) = NaN
+log2(-2.0) = NaN
+log2(-1.7976931348623157e308) = NaN
+log10(0.0) = 0xfff0000000000000
+log10(-0.0) = 0xfff0000000000000
+log10(inf) = 0x7ff0000000000000
+log10(-inf) = NaN
+log10(5e-324) = 0xc07434e6420f4374
+log10(2.2250738585072014e-308) = 0xc0733a7146f72a42
+log10(1e-300) = 0xc072c00000000000
+log10(1e-10) = 0xc024000000000000
+log10(0.3) = 0xbfe0bb6c34d81502
+log10(0.5) = 0xbfd34413509f79ff
+log10(0.9999999999999999) = 0xbc8bcb7b1526e50f
+log10(1.0) = 0x0000000000000000
+log10(1.0000000000000002) = 0x3c9bcb7b1526e50d
+log10(2.0) = 0x3fd34413509f79ff
+log10(10.0) = 0x3ff0000000000000
+log10(709.782712893384) = 0x4006cf1ad7ce0276
+log10(710.0) = 0x4006cf608981902a
+log10(-745.1332191019411) = NaN
+log10(-746.0) = NaN
+log10(1e300) = 0x4072c00000000000
+log10(1.7976931348623157e308) = 0x40734413509f79ff
+log10(-1e-10) = NaN
+log10(-0.5) = NaN
+log10(-1.0) = NaN
+log10(-2.0) = NaN
+log10(-1.7976931348623157e308) = NaN
+lgamma(5e-324) = 0x7ff0000000000000
+lgamma(2.2250738585072014e-308) = 0x7ff0000000000000
+lgamma(1e-300) = 0x7ff0000000000000
+lgamma(1e-10) = 0x4037069e293f0ce5
+lgamma(0.3) = 0x3ff188637a6c4198
+lgamma(0.5) = 0x3fe250d048e7a1b8
+lgamma(0.9999999999999999) = 0x0000000000000000
+lgamma(1.0) = 0x0000000000000000
+lgamma(1.0000000000000002) = 0x0000000000000000
+lgamma(1.5) = 0xbfbeeb95b094c180
+lgamma(2.0) = 0x0000000000000000
+lgamma(2.5) = 0x3fd2383e809a6808
+lgamma(10.0) = 0x40299a8921a7f7d2
+lgamma(100.5) = 0x407696f7f9481306
+lgamma(171.6) = 0x40862d42454fa885
+lgamma(10000000.0) = 0x41a205ad2abd2baf
+lgamma(100000000.0) = 0x41d9f5765886a53a
+lgamma(150000000.0) = 0x41e3ec19e9aa1408
+lgamma(1e300) = 0x7ed017f38e7a1ab5
+lgamma(1.7976931348623157e308) = 0x7ff0000000000000
+lgamma(inf) = 0x7ff0000000000000
+pow(2.0, 0.0) = 0x3ff0000000000000
+pow(inf, -0.0) = 0x3ff0000000000000
+pow(-inf, 0.0) = 0x3ff0000000000000
+pow(1.0, inf) = 0x3ff0000000000000
+pow(1.0, -7.5) = 0x3ff0000000000000
+pow(-1.0, inf) = 0x3ff0000000000000
+pow(-1.0, -inf) = 0x3ff0000000000000
+pow(0.0, -3.0) = 0x7ff0000000000000
+pow(-0.0, -3.0) = 0xfff0000000000000
+pow(0.0, -2.0) = 0x7ff0000000000000
+pow(-0.0, -2.0) = 0x7ff0000000000000
+pow(-0.0, -0.5) = 0x7ff0000000000000
+pow(2.0, inf) = 0x7ff0000000000000
+pow(0.5, inf) = 0x0000000000000000
+pow(2.0, -inf) = 0x0000000000000000
+pow(-inf, 3.0) = 0xfff0000000000000
+pow(-inf, 2.0) = 0x7ff0000000000000
+pow(-inf, -3.0) = 0x8000000000000000
+pow(-2.0, 3.0) = 0xc020000000000000
+pow(-8.0, 0.3333333333333333) = NaN
+pow(2.0, 0.5) = 0x3ff6a09e667f3bcd
+pow(10.0, -300.0) = 0x01a56e1fc2f8f359
+pow(2.0, 1024.0) = 0x7ff0000000000000
+pow(2.0, -1075.0) = 0x0000000000000000
+pow(0.3, 2.5) = 0x3fa93d32bceafc29
+pow(1.0000000000000002, 1e16) = 0x40226c41b1a61c92
+pow(0.9, 50.0) = 0x3f751c1fff764631
+pow(0.75, 374281.0) = 0x0000000000000000
+pow(5e-324, 0.5) = 0x1e60000000000000
+pow(1.7976931348623157e308, 0.5) = 0x5fefffffffffffff
+";
+
+#[test]
+fn transcendental_bits_are_pinned() {
+    let got = corpus();
+    let want: Vec<&str> = PINNED.lines().collect();
+    let differing: Vec<String> = got
+        .iter()
+        .zip(want.iter().copied().chain(std::iter::repeat("<missing>")))
+        .filter(|(g, w)| g.as_str() != *w)
+        .map(|(g, w)| format!("  got  {g}\n  want {w}"))
+        .collect();
+    assert!(
+        differing.is_empty() && got.len() == want.len(),
+        "the libm corpus changed ({} of {} lines, {} pinned):\n{}\n\nfull table:\n{}",
+        differing.len(),
+        got.len(),
+        want.len(),
+        differing.join("\n"),
+        got.join("\n")
+    );
+}
diff --git a/crates/kestrel-machine/src/num.rs b/crates/kestrel-machine/src/num.rs
index 79f4ebe4a056cc20814654efb58eeb8cd9b3a00b..74c845115e63c4b4bb91022d01a996a5af69d75e 100644
--- a/crates/kestrel-machine/src/num.rs
+++ b/crates/kestrel-machine/src/num.rs
@@ -42,7 +42,7 @@ pub fn lgamma(x: f64) -> f64 {
     }
     let t = x + 7.5;
     // log(√(2π)) = 0.9189385332046727
-    0.9189385332046727 + (x + 0.5) * t.ln() - t + series.ln()
+    0.9189385332046727 + (x + 0.5) * libm::log(t) - t + libm::log(series)
 }
 
 /// `log(Γ(x))` for large `x`: Stirling's series, which needs only a handful of
@@ -51,8 +51,8 @@ fn stirling_lgamma(x: f64) -> f64 {
     let inv = 1.0 / x;
     let inv2 = inv * inv;
     // x·ln x − x + ½·ln(2π/x) + 1/(12x) − 1/(360x³) + 1/(1260x⁵)
-    x * x.ln() - x
-        + 0.5 * (std::f64::consts::TAU * inv).ln()
+    x * libm::log(x) - x
+        + 0.5 * libm::log(std::f64::consts::TAU * inv)
         + inv / 12.0 * (1.0 - inv2 / 30.0 + inv2 * inv2 / 105.0)
 }
 
@@ -66,8 +66,8 @@ pub fn logsumexp(xs: &[f64]) -> f64 {
     if max == f64::INFINITY {
         return f64::INFINITY;
     }
-    let sum: f64 = xs.iter().map(|x| (x - max).exp()).sum();
-    max + sum.ln()
+    let sum: f64 = xs.iter().map(|x| libm::exp(x - max)).sum();
+    max + libm::log(sum)
 }
 
 /// `log(mean(exp(xs)))` — the log evidence of importance sampling.
@@ -79,7 +79,7 @@ pub fn logmeanexp(xs: &[f64]) -> f64 {
     if xs.is_empty() {
         return f64::NAN;
     }
-    logsumexp(xs) - (xs.len() as f64).ln()
+    logsumexp(xs) - libm::log(xs.len() as f64)
 }
 
 /// The error function, accurate to a few ulp: Taylor series near zero,
@@ -155,7 +155,7 @@ fn erfc_large(x: f64) -> f64 {
             break;
         }
     }
-    x * (-x2).exp() / std::f64::consts::PI.sqrt() * f
+    x * libm::exp(-x2) / std::f64::consts::PI.sqrt() * f
 }
 
 /// The standard normal cumulative distribution function.
@@ -165,7 +165,7 @@ pub fn norm_cdf(x: f64) -> f64 {
 
 /// The standard normal density.
 pub fn norm_pdf(x: f64) -> f64 {
-    (-0.5 * x * x).exp() / std::f64::consts::TAU.sqrt()
+    libm::exp(-0.5 * x * x) / std::f64::consts::TAU.sqrt()
 }
 
 /// `Φ⁻¹(p)` — the standard normal quantile. A coarse initial guess refined by
@@ -191,8 +191,8 @@ pub fn norm_inv(p: f64) -> f64 {
     // Initial guess from the tail asymptotic: with the first correction term it
     // is already accurate to ~1e-3 even at p = 1e-300, where the plain
     // √(-2 ln p) is off by 0.12.
-    let t = (-2.0 * p.ln()).sqrt();
-    let guess = -(t - (t.ln() + 0.5 * std::f64::consts::TAU.ln()) / t);
+    let t = (-2.0 * libm::log(p)).sqrt();
+    let guess = -(t - (libm::log(t) + 0.5 * libm::log(std::f64::consts::TAU)) / t);
     // The bracket goes around the guess rather than around the whole axis. Deep
     // in the tail the density underflows and bisection is the only tool left, and
     // bisecting (-40, 0) from there would throw the guess away — at p = 1e-315
@@ -278,7 +278,9 @@ pub fn betainc(x: f64, a: f64, b: f64) -> f64 {
     }
     // The continued fraction converges quickly only on one side of the mean, so
     // the other side is reached through `I_x(a,b) = 1 − I_{1−x}(b,a)`.
-    let front = (lgamma(a + b) - lgamma(a) - lgamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
+    let front = libm::exp(
+        lgamma(a + b) - lgamma(a) - lgamma(b) + a * libm::log(x) + b * libm::log(1.0 - x),
+    );
     if x < (a + 1.0) / (a + b + 2.0) {
         front * betacf(x, a, b) / a
     } else {
@@ -349,9 +351,9 @@ pub fn kolmogorov_q(lambda: f64) -> f64 {
         let mut sum = 0.0;
         for k in 1..=100u32 {
             let odd = f64::from(2 * k - 1);
-            let term = (-odd * odd * std::f64::consts::PI * std::f64::consts::PI
-                / (8.0 * lambda * lambda))
-                .exp();
+            let term = libm::exp(
+                -odd * odd * std::f64::consts::PI * std::f64::consts::PI / (8.0 * lambda * lambda),
+            );
             sum += term;
             if term < 1e-18 {
                 break;
@@ -362,7 +364,7 @@ pub fn kolmogorov_q(lambda: f64) -> f64 {
     let mut sum = 0.0;
     for j in 1..=200u32 {
         let j = f64::from(j);
-        let term = (-2.0 * j * j * lambda * lambda).exp();
+        let term = libm::exp(-2.0 * j * j * lambda * lambda);
         sum += if j as u32 % 2 == 1 { term } else { -term };
         if term < 1e-18 {
             break;
@@ -456,6 +458,8 @@ pub fn chain_ess(xs: &[f64]) -> f64 {
 }
 
 #[cfg(test)]
+// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
+#[allow(clippy::disallowed_methods)]
 mod tests {
     use super::*;
 
diff --git a/crates/kestrel-machine/src/prim.rs b/crates/kestrel-machine/src/prim.rs
index 3285e1aed961fa73805dee9138fda3b306f4f5d7..76b0dfb293ff80fa3b97f5e14ab038aff7db0919 100644
--- a/crates/kestrel-machine/src/prim.rs
+++ b/crates/kestrel-machine/src/prim.rs
@@ -90,10 +90,10 @@ pub fn eval<'p>(
         IntMax => int(int_of(&args[0]).max(int_of(&args[1]))),
         FloatMin => float(float_of(&args[0]).min(float_of(&args[1]))),
         FloatMax => float(float_of(&args[0]).max(float_of(&args[1]))),
-        Exp => float(float_of(&args[0]).exp()),
-        Log => float(float_of(&args[0]).ln()),
+        Exp => float(libm::exp(float_of(&args[0]))),
+        Log => float(libm::log(float_of(&args[0]))),
         Sqrt => float(float_of(&args[0]).sqrt()),
-        Pow => float(float_of(&args[0]).powf(float_of(&args[1]))),
+        Pow => float(libm::pow(float_of(&args[0]), float_of(&args[1]))),
 
         // --- lists ---------------------------------------------------------
         Len => int(list_of(&args[0]).len() as i64),
@@ -264,7 +264,7 @@ pub fn eval<'p>(
         Exponential => dist(Builtin::exponential(float_of(&args[0])), span),
 
         // --- queries ---------------------------------------------------------
-        Prob => float(dist_of(&args[0]).log_prob(&args[1]).exp()),
+        Prob => float(libm::exp(dist_of(&args[0]).log_prob(&args[1]))),
         LogProb => float(dist_of(&args[0]).log_prob(&args[1])),
         Mean => float(dist_of(&args[0]).mean()),
         Variance => float(dist_of(&args[0]).variance()),
diff --git a/rust-toolchain.toml b/rust-toolchain.toml
new file mode 100644
index 0000000000000000000000000000000000000000..13c81b307dbffed245baf16ec0f75b952e9f8a20
--- /dev/null
+++ b/rust-toolchain.toml
@@ -0,0 +1,9 @@
+# Точная версия toolchain (спецификация этапа 2, § 5): побитовая одинаковость вывода
+# `infer` между macOS aarch64 и Linux x86_64 проверяется на этой версии, а не на
+# движущемся `stable`. CI берёт версию отсюда (`rustup toolchain install` без
+# аргументов). `rust-version` в `Cargo.toml` — минимальная версия для сборки, не для
+# гарантии битов.
+[toolchain]
+channel = "1.97.1"
+components = ["rustfmt", "clippy"]
+profile = "minimal"
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "build: compute transcendental functions through libm and pin the toolchain"
```

### Task 2: `Float` без `NaN` в значениях программы, код `K0514`

Спецификация § 3.1, § 3.2, § 3.4, § 3.5, § 3.6, § 4.2. `Value::Float` хранит `NotNan` — единственный конструктор отвергает `NaN`, бесконечности допустимы, `Ord` считает нули равными. Арифметика, `exp`/`log`/`sqrt`/`pow`/`abs`, `sum` дают `K0514` с именем операции; `floor`/`round` вне `[-2^63, 2^63)` и от бесконечности — `K0501`; `min`/`max` при равенстве возвращают первый аргумент; `sum` над `Float` начинается с `0.0`. Сэмплеры возвращают `Result<Value, Undefined>` (падают только непрерывные, сообщение называет распределение с параметрами); статистики становятся значениями программы через одну дверь `Dist::defined`; печать (`print_value`, `print_dist`) fallible, `print`/`to_string` превращают отказ в `K0514`. `value::canonical` сливает `-0.0` в `0.0` в таблицах. Охраны `NaN` в `observe`/`factor` удалены как недостижимые. Строки «не число» в `boundaries.rs` ждут `K0514` на делении; отказ распределений от `NaN` проверяется юнит-тестами `dist.rs`.

**Files:**
- Code: `crates/kestrel-infer/src/driver.rs`
- Code: `crates/kestrel-infer/src/mh.rs`
- Code: `crates/kestrel-machine/src/dist.rs`
- Code: `crates/kestrel-machine/src/error.rs`
- Code: `crates/kestrel-machine/src/machine.rs`
- Code: `crates/kestrel-machine/src/prim.rs`
- Code: `crates/kestrel-machine/src/value.rs`
- Test: `crates/kestrel-infer/tests/conformance/boundaries.rs`
- Test: `crates/kestrel-infer/tests/conformance/main.rs`
- Test: `crates/kestrel-infer/tests/conformance/numbers.rs`
- Test: `crates/kestrel-infer/tests/conformance/witnesses.rs`
- Test: `crates/kestrel-infer/tests/statistical.rs`
- Test: `crates/kestrel-machine/tests/errors.rs`

**Interfaces:**
- Consumes: `libm` (задача 1).
- Produces: `kestrel_machine::value::{NotNan, canonical}` — `NotNan::new(f64) -> Option<NotNan>`, `NotNan::or_undefined(f64, impl FnOnce() -> String) -> Result<NotNan, Undefined>`, `.get() -> f64`; `Value::Float(NotNan)`, `Value::float(f64, msg) -> Result<Value, Undefined>`; `kestrel_machine::error::{codes::UNDEFINED = "K0514", Undefined(pub String)}` с `.at(span) -> RuntimeError`; `Builtin::sample`/`Dist::sample -> Result<Value, Undefined>`; `Dist::defined(query, x, program) -> Result<NotNan, Undefined>`; conformance-модуль `numbers`.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-infer/tests/conformance/boundaries.rs b/crates/kestrel-infer/tests/conformance/boundaries.rs
index d96be719e6599fa5e91480cea806946c4df777f0..bbc09299dedbd6a21e201f5f6b4a9ba951d33c79 100644
--- a/crates/kestrel-infer/tests/conformance/boundaries.rs
+++ b/crates/kestrel-infer/tests/conformance/boundaries.rs
@@ -5,6 +5,13 @@
 //! is not a plan. What is enumerable is the set of classes the parameter's domain cuts
 //! the numbers into: inside, exactly on the edge, just past the edge, the degenerate
 //! value, and the three that are not numbers in the usual sense — `NaN`, `+∞`, `−∞`.
+//!
+//! **`NaN` never reaches a constructor.** Since stage 2 a program cannot hold `NaN`
+//! (stage 2 spec § 3, § 3.6): the `0.0 / 0.0` a row writes stops the program at the
+//! division with K0514, before the distribution sees it. The row stays — it is the
+//! class a model meets by accident — and expects that. The constructors still refuse
+//! `NaN` themselves (K0506), and that guard is held by Rust tests in
+//! `kestrel-machine/src/dist.rs`, which can pass `NaN` directly.
 //! § 3.2 says so out loud, because calling this an exhaustive enumeration would be a
 //! lie, and a table of classes with a named class per row is worth more than a claim.
 //!
@@ -49,6 +56,9 @@ struct Boundary {
 /// K0506: the constructor refused its parameters at run time.
 const REFUSED: &str = "K0506";
 
+/// K0514: the argument has no value — `0.0 / 0.0` fails where it is computed.
+const UNDEFINED: &str = "K0514";
+
 fn ok(class: &'static str, args: &'static str) -> Boundary {
     Boundary {
         class,
@@ -68,6 +78,19 @@ fn no(class: &'static str, args: &'static str, names: &'static [&'static str]) -
     }
 }
 
+/// The "not a number" class: the program stops at the division that would make the
+/// `NaN`, and the message quotes that division.
+fn nan(class: &'static str, args: &'static str) -> Boundary {
+    Boundary {
+        class,
+        args,
+        outcome: Outcome::Refused {
+            code: UNDEFINED,
+            names: &["`0.0 / 0.0`"],
+        },
+    }
+}
+
 /// `NaN`, `+∞` and `−∞` as a program can write them: there are no literals for them,
 /// and division is how they arise in a model by accident.
 const NAN: &str = "0.0 / 0.0";
@@ -97,7 +120,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
                 "1.0000000000000002",
                 &["Bernoulli", "`p`"],
             ),
-            no("не число", NAN, &["Bernoulli", "`p`"]),
+            nan("не число", NAN),
             no("бесконечность", INF, &["Bernoulli", "`p`"]),
         ],
         // Weights: non-negative, finite, with a positive sum. A single zero weight
@@ -111,7 +134,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
             no("пустая таблица", "[]", &["Categorical", "таблица"]),
             no("сумма весов ноль", "[(1, 0.0)]", &["Categorical", "вес"]),
             no("отрицательный вес", "[(1, -1.0)]", &["Categorical", "вес"]),
-            no("вес не число", "[(1, 0.0 / 0.0)]", &["Categorical", "вес"]),
+            nan("вес не число", "[(1, 0.0 / 0.0)]"),
             no(
                 "вес бесконечен",
                 "[(1, 1.0 / 0.0)]",
@@ -145,11 +168,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
                 "10, 1.0000000000000002",
                 &["Binomial", "`p`"],
             ),
-            no(
-                "вероятность не число",
-                "10, 0.0 / 0.0",
-                &["Binomial", "`p`"],
-            ),
+            nan("вероятность не число", "10, 0.0 / 0.0"),
         ],
         // λ > 0, open at zero, and λ ≤ 10⁸.
         Kind::Poisson => vec![
@@ -159,7 +178,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
             no("выше предела", "100000001.0", &["Poisson", "`λ`"]),
             no("ноль — граница исключена", "0.0", &["Poisson", "`λ`"]),
             no("отрицательное", "-1.0", &["Poisson", "`λ`"]),
-            no("не число", NAN, &["Poisson", "`λ`"]),
+            nan("не число", NAN),
             no("бесконечность", INF, &["Poisson", "`λ`"]),
         ],
         // σ > 0; μ any finite number, including one at the edge of f64.
@@ -169,7 +188,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
             ok("σ почти ноль", "0.0, 1.0e-300"),
             no("σ = 0 — граница исключена", "0.0, 0.0", &["Normal", "`σ`"]),
             no("σ отрицательна", "0.0, -1.0", &["Normal", "`σ`"]),
-            no("μ не число", "0.0 / 0.0, 1.0", &["Normal", "`μ`"]),
+            nan("μ не число", "0.0 / 0.0, 1.0"),
             no(
                 "μ минус бесконечность",
                 "-1.0 / 0.0, 1.0",
@@ -184,7 +203,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
             ok("шириной во весь f64", "-1.0e308, 1.0e308"),
             no("границы совпадают", "0.0, 0.0", &["Uniform", "граница"]),
             no("границы переставлены", "1.0, 0.0", &["Uniform", "граница"]),
-            no("нижняя не число", "0.0 / 0.0, 1.0", &["Uniform", "`a`"]),
+            nan("нижняя не число", "0.0 / 0.0, 1.0"),
             no("верхняя бесконечна", "0.0, 1.0 / 0.0", &["Uniform", "`b`"]),
         ],
         // α > 0 and β > 0, both open at zero.
@@ -196,7 +215,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
             no("α = 0", "0.0, 1.0", &["Beta", "`α`"]),
             no("β = 0", "1.0, 0.0", &["Beta", "`β`"]),
             no("α отрицательна", "-1.0, 1.0", &["Beta", "`α`"]),
-            no("β не число", "1.0, 0.0 / 0.0", &["Beta", "`β`"]),
+            nan("β не число", "1.0, 0.0 / 0.0"),
         ],
         // k > 0 and rate > 0.
         Kind::Gamma => vec![
@@ -220,7 +239,7 @@ fn boundaries(k: Kind) -> Vec<Boundary> {
                 &["Exponential", "`rate`"],
             ),
             no("отрицательная", "-1.0", &["Exponential", "`rate`"]),
-            no("не число", NAN, &["Exponential", "`rate`"]),
+            nan("не число", NAN),
             no("бесконечность", INF, &["Exponential", "`rate`"]),
             no("минус бесконечность", NEG_INF, &["Exponential", "`rate`"]),
         ],
diff --git a/crates/kestrel-infer/tests/conformance/main.rs b/crates/kestrel-infer/tests/conformance/main.rs
index 4b982a24c8ff0bd0d812fb2de7d7652ac0d7277f..c005c382c6744f66e795ac8156205ce5fabf6478 100644
--- a/crates/kestrel-infer/tests/conformance/main.rs
+++ b/crates/kestrel-infer/tests/conformance/main.rs
@@ -22,6 +22,7 @@
 //! - `points` — плотность и квантиль в точках, которых матрица не спрашивает;
 //! - `boundaries` — классы границ параметров десяти конструкторов;
 //! - `lists` — граничные классы списковых функций и `Option` (этап 1);
+//! - `numbers` — числа без `NaN`: арифметика, переводы в `Int`, статистики (этап 2);
 //! - `strategies` — классы поведения модели × пять стратегий;
 //! - `witnesses` — программа-свидетель на каждый код ошибки;
 //! - `codes` — что каждый код объявлен через макрос-регистр.
@@ -37,6 +38,7 @@ mod boundaries;
 mod codes;
 mod lists;
 mod matrix;
+mod numbers;
 mod points;
 mod strategies;
 mod witnesses;
diff --git a/crates/kestrel-infer/tests/conformance/numbers.rs b/crates/kestrel-infer/tests/conformance/numbers.rs
new file mode 100644
index 0000000000000000000000000000000000000000..b96d61dc9dcb19d8911572c450a5c0bb3653e494
--- /dev/null
+++ b/crates/kestrel-infer/tests/conformance/numbers.rs
@@ -0,0 +1,458 @@
+//! Числа без `NaN` (stage 2 spec § 3, § 4.2).
+//!
+//! **Ожидания — из таблиц спецификации.** Каждая ячейка — выражение, значение которого
+//! печатается, и то, что § 3.1 или § 4.2 требует от него: напечатанное число или код с
+//! подстрокой сообщения. `K0514` — вычисление без допустимого числа, и сообщение
+//! обязано назвать операцию и аргументы (§ 3.1 п. 2), поэтому подстрока — сама
+//! операция в том виде, в каком её написала программа.
+//!
+//! **Знак нуля значим.** Ячейки сравнивают напечатанный текст, а печать сохраняет
+//! `-0.0`, так что `min(-0.0, 0.0) = -0.0` и `min(0.0, -0.0) = 0.0` — разные ячейки.
+//!
+//! **Свойство § 6:** ни одна ячейка с успешным результатом не печатает `NaN`.
+
+enum Expect {
+    /// Программа печатает ровно это (без перевода строки).
+    Prints(&'static str),
+    /// Программа остановлена с этим кодом, сообщение содержит подстроку.
+    Fails(&'static str, &'static str),
+}
+
+use Expect::{Fails, Prints};
+
+/// Вычисление не дало допустимого числа (§ 3.5).
+const UNDEFINED: &str = "K0514";
+/// Переполнение `Int`, в том числе при переводе `Float` → `Int` (§ 3.1 п. 4).
+const ARITHMETIC: &str = "K0501";
+
+struct Cell {
+    /// Операция или встроенная функция, которой принадлежит ячейка.
+    op: &'static str,
+    class: &'static str,
+    /// Выражение, значение которого печатается.
+    expr: &'static str,
+    expect: Expect,
+}
+
+const fn c(op: &'static str, class: &'static str, expr: &'static str, expect: Expect) -> Cell {
+    Cell {
+        op,
+        class,
+        expr,
+        expect,
+    }
+}
+
+/// Бесконечности программа получает делением: литералов для них нет (§ 2).
+const PRELUDE: &str = "let inf = 1.0 / 0.0\nlet empty: List<Float> = []\n";
+
+const CELLS: &[Cell] = &[
+    // --- арифметика: § 3.1 п. 1, § 4.2, § 6 ------------------------------------------
+    c("/", "0 / 0", "0.0 / 0.0", Fails(UNDEFINED, "`0.0 / 0.0`")),
+    c("/", "x / 0 — не ошибка", "1.0 / 0.0", Prints("inf")),
+    c(
+        "/",
+        "x / -0 — знак по правилам",
+        "1.0 / -0.0",
+        Prints("-inf"),
+    ),
+    c("/", "-x / 0", "-1.0 / 0.0", Prints("-inf")),
+    c(
+        "-",
+        "inf - inf",
+        "inf - inf",
+        Fails(UNDEFINED, "`inf - inf`"),
+    ),
+    c("-", "inf - конечное", "inf - 1.0e308", Prints("inf")),
+    c(
+        "+",
+        "inf + -inf",
+        "inf + -inf",
+        Fails(UNDEFINED, "`inf + -inf`"),
+    ),
+    c("+", "inf + inf", "inf + inf", Prints("inf")),
+    c("*", "0 * inf", "0.0 * inf", Fails(UNDEFINED, "`0.0 * inf`")),
+    c("*", "-1 * inf", "-1.0 * inf", Prints("-inf")),
+    c("%", "inf % 2", "inf % 2.0", Fails(UNDEFINED, "`inf % 2.0`")),
+    c("%", "x % 0", "1.0 % 0.0", Fails(UNDEFINED, "`1.0 % 0.0`")),
+    c("%", "обычный", "5.5 % 2.0", Prints("1.5")),
+    c("%", "x % inf", "5.5 % inf", Prints("5.5")),
+    // --- равенство: § 3.1 п. 5 -------------------------------------------------------
+    c("==", "нули равны", "-0.0 == 0.0", Prints("true")),
+    c("==", "inf рефлексивна", "inf == inf", Prints("true")),
+    c("==", "-inf рефлексивна", "-inf == -inf", Prints("true")),
+    c("==", "-0.0 печатается со знаком", "-0.0", Prints("-0.0")),
+    // --- floor/round: § 3.1 п. 4 -----------------------------------------------------
+    c("floor", "обычный", "floor(2.7)", Prints("2")),
+    c(
+        "floor",
+        "отрицательная половина",
+        "floor(-2.5)",
+        Prints("-3"),
+    ),
+    c(
+        "floor",
+        "ровно -2^63",
+        "floor(-9223372036854775808.0)",
+        Prints("-9223372036854775808"),
+    ),
+    c(
+        "floor",
+        "9223372036854775807.0 — это 2^63",
+        "floor(9223372036854775807.0)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "floor",
+        "inf",
+        "floor(inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "floor",
+        "-inf",
+        "floor(-inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "floor",
+        "NaN не доходит до floor",
+        "floor(0.0 / 0.0)",
+        Fails(UNDEFINED, "`0.0 / 0.0`"),
+    ),
+    c("round", "половина вверх от нуля", "round(2.5)", Prints("3")),
+    c(
+        "round",
+        "половина вниз от нуля",
+        "round(-2.5)",
+        Prints("-3"),
+    ),
+    c(
+        "round",
+        "чуть меньше половины",
+        "round(0.49999999999999994)",
+        Prints("0"),
+    ),
+    c("round", "-0.4 — к нулю", "round(-0.4)", Prints("0")),
+    c(
+        "round",
+        "наибольшее f64 ниже 2^63",
+        "round(9223372036854774784.0)",
+        Prints("9223372036854774784"),
+    ),
+    c(
+        "round",
+        "2^63",
+        "round(9223372036854775808.0)",
+        Fails(ARITHMETIC, "`round"),
+    ),
+    c(
+        "round",
+        "ровно -2^63",
+        "round(-9223372036854775808.0)",
+        Prints("-9223372036854775808"),
+    ),
+    c(
+        "round",
+        "ближайшее f64 ниже -2^63",
+        "round(-9223372036854777856.0)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "round",
+        "inf",
+        "round(inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    // --- min/max: при равенстве первый аргумент, § 4.2 -------------------------------
+    c("min", "-0.0 первым", "min(-0.0, 0.0)", Prints("-0.0")),
+    c("min", "0.0 первым", "min(0.0, -0.0)", Prints("0.0")),
+    c("max", "-0.0 первым", "max(-0.0, 0.0)", Prints("-0.0")),
+    c("max", "0.0 первым", "max(0.0, -0.0)", Prints("0.0")),
+    c("min", "с -inf", "min(1.0, -inf)", Prints("-inf")),
+    c("min", "с inf", "min(inf, 1.0)", Prints("1.0")),
+    c("max", "с inf", "max(1.0, inf)", Prints("inf")),
+    c("max", "с -inf", "max(-inf, 1.0)", Prints("1.0")),
+    // --- abs, exp, log, sqrt: § 4.2 --------------------------------------------------
+    c("abs", "-0.0", "abs(-0.0)", Prints("0.0")),
+    c("abs", "-inf", "abs(-inf)", Prints("inf")),
+    c("exp", "-inf", "exp(-inf)", Prints("0.0")),
+    c("exp", "inf", "exp(inf)", Prints("inf")),
+    c("exp", "переполнение", "exp(1000.0)", Prints("inf")),
+    c("log", "0", "log(0.0)", Prints("-inf")),
+    c("log", "-0.0", "log(-0.0)", Prints("-inf")),
+    c("log", "inf", "log(inf)", Prints("inf")),
+    c(
+        "log",
+        "отрицательное",
+        "log(-1.0)",
+        Fails(UNDEFINED, "`log` от отрицательного числа: -1.0"),
+    ),
+    c(
+        "log",
+        "-inf",
+        "log(-inf)",
+        Fails(UNDEFINED, "`log` от отрицательного числа: -inf"),
+    ),
+    c("sqrt", "-0.0", "sqrt(-0.0)", Prints("-0.0")),
+    c("sqrt", "inf", "sqrt(inf)", Prints("inf")),
+    c(
+        "sqrt",
+        "отрицательное",
+        "sqrt(-1.0)",
+        Fails(UNDEFINED, "`sqrt` от отрицательного числа: -1.0"),
+    ),
+    // --- pow: особые случаи libm::pow, кроме единственного NaN, § 4.2 ----------------
+    c("pow", "x^0", "pow(5.0, 0.0)", Prints("1.0")),
+    c("pow", "x^-0", "pow(5.0, -0.0)", Prints("1.0")),
+    c("pow", "inf^0", "pow(inf, 0.0)", Prints("1.0")),
+    c("pow", "-inf^-0", "pow(-inf, -0.0)", Prints("1.0")),
+    c("pow", "1^inf", "pow(1.0, inf)", Prints("1.0")),
+    c("pow", "1^-inf", "pow(1.0, -inf)", Prints("1.0")),
+    c("pow", "1^y", "pow(1.0, 0.5)", Prints("1.0")),
+    c("pow", "-1^inf", "pow(-1.0, inf)", Prints("1.0")),
+    c("pow", "-1^-inf", "pow(-1.0, -inf)", Prints("1.0")),
+    c(
+        "pow",
+        "0^нечётное отрицательное",
+        "pow(0.0, -3.0)",
+        Prints("inf"),
+    ),
+    c(
+        "pow",
+        "-0^нечётное отрицательное",
+        "pow(-0.0, -3.0)",
+        Prints("-inf"),
+    ),
+    c(
+        "pow",
+        "-0^чётное отрицательное",
+        "pow(-0.0, -2.0)",
+        Prints("inf"),
+    ),
+    c(
+        "pow",
+        "-0^нецелое отрицательное",
+        "pow(-0.0, -0.5)",
+        Prints("inf"),
+    ),
+    c("pow", "|x| > 1, ^inf", "pow(2.0, inf)", Prints("inf")),
+    c("pow", "x < -1, ^inf", "pow(-2.0, inf)", Prints("inf")),
+    c("pow", "|x| < 1, ^inf", "pow(0.5, inf)", Prints("0.0")),
+    c("pow", "-1 < x < 0, ^inf", "pow(-0.5, inf)", Prints("0.0")),
+    c("pow", "-inf^3", "pow(-inf, 3.0)", Prints("-inf")),
+    c("pow", "-inf^2", "pow(-inf, 2.0)", Prints("inf")),
+    c("pow", "-inf^-3", "pow(-inf, -3.0)", Prints("-0.0")),
+    c("pow", "-2^3", "pow(-2.0, 3.0)", Prints("-8.0")),
+    c(
+        "pow",
+        "отрицательное в нецелой степени",
+        "pow(-8.0, 1.0 / 3.0)",
+        Fails(UNDEFINED, "`pow(-8.0, 0.3333333333333333)`"),
+    ),
+    c(
+        "pow",
+        "отрицательное в степени ½",
+        "pow(-8.0, 0.5)",
+        Fails(UNDEFINED, "`pow(-8.0, 0.5)`"),
+    ),
+    // --- sum: слева направо, § 4.2 ---------------------------------------------------
+    c(
+        "sum",
+        "inf и -inf",
+        "sum([inf, -inf])",
+        Fails(UNDEFINED, "`sum`"),
+    ),
+    c("sum", "inf и конечное", "sum([inf, 1.0])", Prints("inf")),
+    c("sum", "обычный", "sum([1.0, 2.5])", Prints("3.5")),
+    c("sum", "пустой — 0.0, не -0.0", "sum(empty)", Prints("0.0")),
+    // --- статистики и таблицы: § 3.2, § 3.4 ------------------------------------------
+    c(
+        "mean",
+        "Categorical с inf и -inf",
+        "Categorical([(inf, 0.5), (-inf, 0.5)]).mean",
+        Fails(
+            UNDEFINED,
+            "`mean` от `Categorical([(-inf, 0.5), (inf, 0.5)])`",
+        ),
+    ),
+    c(
+        "variance",
+        "Categorical с inf и -inf",
+        "Categorical([(inf, 0.5), (-inf, 0.5)]).variance",
+        Fails(UNDEFINED, "`variance`"),
+    ),
+    c(
+        "quantile",
+        "Categorical с inf и -inf — квантиль есть",
+        "Categorical([(inf, 0.5), (-inf, 0.5)]).quantile(0.5)",
+        Prints("-inf"),
+    ),
+    c(
+        "print",
+        "Categorical с inf и -inf печатается — статистик в нём нет",
+        "Categorical([(inf, 0.5), (-inf, 0.5)])",
+        Prints("Categorical([(-inf, 0.5), (inf, 0.5)])"),
+    ),
+    c(
+        "table",
+        "-0.0 и 0.0 — одна строка 0.0",
+        "Categorical([(-0.0, 0.5), (0.0, 0.5)]).table",
+        Prints("[(0.0, 1.0)]"),
+    ),
+    c(
+        "print",
+        "-0.0 и 0.0 в обратном порядке",
+        "Categorical([(0.0, 0.5), (-0.0, 0.5)])",
+        Prints("Categorical([(0.0, 1.0)])"),
+    ),
+    c(
+        "prob",
+        "по -0.0",
+        "Categorical([(-0.0, 0.5), (0.0, 0.5)]).prob(-0.0)",
+        Prints("1.0"),
+    ),
+    c(
+        "log_prob",
+        "по 0.0",
+        "Categorical([(-0.0, 0.5), (0.0, 0.5)]).log_prob(0.0)",
+        Prints("0.0"),
+    ),
+    c(
+        "table",
+        "-0.0 в кортеже",
+        "Categorical([((-0.0, 1), 0.5), ((0.0, 1), 0.5)]).table",
+        Prints("[((0.0, 1), 1.0)]"),
+    ),
+];
+
+fn program(cell: &Cell) -> String {
+    format!("{PRELUDE}print({})\n", cell.expr)
+}
+
+fn judge(expect: &Expect, got: &Result<String, (&'static str, String)>) -> Option<String> {
+    match (expect, got) {
+        (Prints(want), Ok(text)) if text == &format!("{want}\n") => None,
+        (Prints(_), Ok(text)) => Some(format!("напечатано {text:?}")),
+        (Prints(_), Err((code, message))) => Some(format!("отвергнуто: [{code}] {message}")),
+        (Fails(code, _), Ok(text)) => Some(format!("напечатано {text:?}, ожидался {code}")),
+        (Fails(code, needle), Err((got_code, message))) => {
+            if got_code != code {
+                Some(format!("код {got_code}, ожидался {code}: {message}"))
+            } else if !message.contains(needle) {
+                Some(format!("сообщение не называет {needle:?}: {message}"))
+            } else {
+                None
+            }
+        }
+    }
+}
+
+#[test]
+fn every_number_cell() {
+    let mut wrong = Vec::new();
+    for cell in CELLS {
+        let got = crate::support::run(&program(cell));
+        if let Some(what) = judge(&cell.expect, &got) {
+            wrong.push(format!(
+                "{} — {} — `{}`: {what}",
+                cell.op, cell.class, cell.expr
+            ));
+        }
+    }
+    assert!(
+        wrong.is_empty(),
+        "{} из {} ячеек расходятся со спецификацией этапа 2:\n{}",
+        wrong.len(),
+        CELLS.len(),
+        wrong.join("\n")
+    );
+}
+
+/// § 6: ни одна ячейка с успешным результатом не печатает `NaN` — в том числе та, чьё
+/// ожидание по ошибке записали бы как `NaN`.
+#[test]
+fn no_successful_cell_prints_nan() {
+    for cell in CELLS {
+        if let Prints(want) = cell.expect {
+            assert!(!want.contains("NaN"), "{}: ожидание с NaN", cell.expr);
+        }
+        if let Ok(text) = crate::support::run(&program(cell)) {
+            assert!(!text.contains("NaN"), "{}: напечатано {text:?}", cell.expr);
+        }
+    }
+}
+
+/// Пути § 3.2, где `NaN` рождался не в арифметике программы: в сэмплере, в сводке
+/// результата `infer` при печати, и нули в таблице результата.
+#[test]
+fn samplers_summaries_and_inference_tables_have_no_nan() {
+    // Модель, чьё выборочное распределение содержит и `inf`, и `-inf` среди больше чем
+    // двадцати значений, — печать идёт сводкой, а сводка считает среднее.
+    let wide = "model m() -> Float {\n    let x = sample(Normal(0.0, 1.0))\n    \
+                if x > 1.5 { 1.0 / 0.0 } else { if x < -1.5 { -1.0 / 0.0 } else { x } }\n}\n\
+                let d = infer(Importance(200), m())\n";
+    let zeros = "model z() -> Float {\n    if sample(Bernoulli(0.5)) { -0.0 } else { 0.0 }\n}\n";
+    let cases: Vec<(&str, String, Expect)> = vec![
+        (
+            "сэмплер Beta(5e-324, 5e-324)",
+            "model m() -> Float {\n    sample(Beta(5e-324, 5e-324))\n}\n\
+             print(infer(Forward(1), m()).samples)\n"
+                .to_string(),
+            Fails(
+                UNDEFINED,
+                "`Beta(5e-324, 5e-324)`: сэмплирование дало неопределённое значение",
+            ),
+        ),
+        (
+            "сэмплер Beta под Importance",
+            "model m() -> Float {\n    sample(Beta(5e-324, 5e-324))\n}\n\
+             print(infer(Importance(3), m()).mean)\n"
+                .to_string(),
+            Fails(UNDEFINED, "`Beta(5e-324, 5e-324)`"),
+        ),
+        (
+            "печать сводки с inf и -inf",
+            format!("{wide}print(d)\n"),
+            Fails(UNDEFINED, "`mean` от выборочного распределения"),
+        ),
+        (
+            "to_string сводки с inf и -inf",
+            format!("{wide}let s = to_string(d)\nprint(1)\n"),
+            Fails(UNDEFINED, "`mean`"),
+        ),
+        (
+            "mean выборочного с inf и -inf",
+            format!("{wide}print(d.mean)\n"),
+            Fails(UNDEFINED, "`mean` от выборочного распределения"),
+        ),
+        (
+            "Enumerate сливает нули в строку 0.0",
+            format!("{zeros}print(infer(Enumerate, z()))\n"),
+            Prints(
+                "точное распределение: 1 значений, log Z = 0.0000\n  0.0  1.0000  ████████████████████",
+            ),
+        ),
+        (
+            "table результата Importance сливает нули",
+            format!("{zeros}print(len(infer(Importance(50), z()).table))\n"),
+            Prints("1"),
+        ),
+        (
+            "prob результата Enumerate по -0.0",
+            format!("{zeros}print(infer(Enumerate, z()).prob(-0.0))\n"),
+            Prints("1.0"),
+        ),
+    ];
+    let mut wrong = Vec::new();
+    for (class, src, expect) in &cases {
+        let got = crate::support::run(src);
+        if let Some(what) = judge(expect, &got) {
+            wrong.push(format!("{class}: {what}"));
+        }
+        if let Ok(text) = &got {
+            assert!(!text.contains("NaN"), "{class}: напечатано {text:?}");
+        }
+    }
+    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
+}
diff --git a/crates/kestrel-infer/tests/conformance/witnesses.rs b/crates/kestrel-infer/tests/conformance/witnesses.rs
index 86936e7f6bd0ec69a909671b00804dc62c3591e3..5f9b5d88f0eb45ea7d494749cd3816b1b23a0c10 100644
--- a/crates/kestrel-infer/tests/conformance/witnesses.rs
+++ b/crates/kestrel-infer/tests/conformance/witnesses.rs
@@ -18,7 +18,7 @@
 //!   ahead of it is not a witness for the right code — it is a witness for whichever
 //!   diagnostic the pipeline reports first. So the check is `codes.first()`, not
 //!   `codes.contains`; a witness whose diagnostics legitimately cascade would need a
-//!   declared list compared whole, not a relaxed `contains` — none of the 33 below
+//!   declared list compared whole, not a relaxed `contains` — none of the 34 below
 //!   needed that, checked by dumping every diagnostic of every witness once while
 //!   writing this file;
 //! - **the message names something.** Where the message quotes a culprit — a name, a
@@ -336,6 +336,9 @@ fn witnesses() -> Vec<Witness> {
             // `Importance(10)` is 10 executions, named in the message.
             &["`Importance`", "10 выполнениях"],
         ),
+        // A computation with no admissible number (stage 2 spec § 3.5): the message
+        // names the operation and the argument the program gave it.
+        w("K0514", "print(log(-1.0))\n", &["`log`", "-1.0"]),
     ]
 }
 
diff --git a/crates/kestrel-infer/tests/statistical.rs b/crates/kestrel-infer/tests/statistical.rs
index 5b291d277535fc9f6e6827ba696f732273d0421b..b9736d86358c682d607665cd0a612cd6358a7048 100644
--- a/crates/kestrel-infer/tests/statistical.rs
+++ b/crates/kestrel-infer/tests/statistical.rs
@@ -70,7 +70,7 @@ fn mh_matches_the_beta_posterior_by_kolmogorov_smirnov() {
                 let points = dist.samples().expect("a chain has its points");
                 assert_eq!(points.len(), 1, "one state per chain");
                 match points[0].0 {
-                    Value::Float(x) => x,
+                    Value::Float(x) => x.get(),
                     ref other => panic!("the coin model returns a Float, got {other:?}"),
                 }
             })
diff --git a/crates/kestrel-machine/tests/errors.rs b/crates/kestrel-machine/tests/errors.rs
index afb75f0cdf6b1539caf57bdef37e729d6c9c3538..f80e22fb004d2e3c267221b7e528d037da78cfd6 100644
--- a/crates/kestrel-machine/tests/errors.rs
+++ b/crates/kestrel-machine/tests/errors.rs
@@ -120,6 +120,9 @@ fn distributions_are_values_and_the_machine_alone_does_not_infer() {
 /// `observe` and `factor` validate their arguments in the machine, before any
 /// driver sees them (§ 4.9). The model has to be started directly: until the
 /// inference driver exists, `infer` stops the program before its model runs.
+///
+/// A `NaN` observation no longer reaches `observe`: the `0.0 / 0.0` that would make
+/// it stops the model at the division with K0514 (stage 2 spec § 3.6).
 #[test]
 fn observe_and_factor_reject_nan_and_positive_infinity() {
     fn error_inside_model(src: &str) -> kestrel_machine::RuntimeError {
@@ -143,8 +146,12 @@ fn observe_and_factor_reject_nan_and_positive_infinity() {
     let observe = error_inside_model(
         "model m() -> Int {\n    observe(Normal(0.0, 1.0), 0.0 / 0.0)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
     );
-    assert_eq!(observe.code, codes::BAD_PARAMETER);
-    assert!(observe.message.contains("NaN"), "{}", observe.message);
+    assert_eq!(observe.code, codes::UNDEFINED);
+    assert!(
+        observe.message.contains("`0.0 / 0.0`"),
+        "{}",
+        observe.message
+    );
 
     let factor = error_inside_model(
         "model m() -> Int {\n    factor(1.0 / 0.0)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-infer --test conformance`
Expected: FAIL — ячейки `numbers` печатают `NaN` вместо `K0514`, у `K0514` нет свидетеля, строки «не число» в `boundaries` получают `K0506` вместо `K0514`.

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-infer/src/driver.rs b/crates/kestrel-infer/src/driver.rs
index d0a150f7413f6ef7e7100131601a359eeeb80243..b4fb4363300b9cf4798f8a8b2bb3e946bd677172 100644
--- a/crates/kestrel-infer/src/driver.rs
+++ b/crates/kestrel-infer/src/driver.rs
@@ -185,10 +185,14 @@ impl<'p> Driver<'p, '_, '_> {
                 Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                 Step::Sample { dist, addr, k } => {
                     let d = dist_of(&dist);
+                    // A sampler at extreme parameters may give no number: K0514 at
+                    // the `sample`, stopping the whole `infer` (stage 2 spec § 3.1 p. 6).
+                    let span = k.span();
+                    let fresh = |rng: &mut ChaCha20Rng| d.sample(rng).map_err(|e| e.at(span));
                     // `drawn` is what tells the proposal density of `MH` apart from
                     // the values it merely carried over.
                     let (value, drawn) = match &run_as.source {
-                        Source::Fresh => (d.sample(ctx.rng), true),
+                        Source::Fresh => (fresh(ctx.rng)?, true),
                         Source::Reuse {
                             trace: old,
                             resample,
@@ -198,7 +202,7 @@ impl<'p> Driver<'p, '_, '_> {
                             // what makes the reverse proposal exactly computable
                             // (§ 7.1, step 5).
                             Some(choice) if &addr != *resample => (choice.value.clone(), false),
-                            _ => (d.sample(ctx.rng), true),
+                            _ => (fresh(ctx.rng)?, true),
                         },
                     };
                     if let Some(t) = trace.as_deref_mut() {
diff --git a/crates/kestrel-infer/src/mh.rs b/crates/kestrel-infer/src/mh.rs
index ac70e854f170bf3da0f6dbc03427da3d69bf162b..6aa803c0189a988479ce265e700a4b97c4dda74b 100644
--- a/crates/kestrel-infer/src/mh.rs
+++ b/crates/kestrel-infer/src/mh.rs
@@ -187,7 +187,7 @@ fn chain_ess_of(points: &[(Value<'_>, f64)]) -> f64 {
         .iter()
         .map(|(v, _)| match v {
             Value::Int(k) => Some(*k as f64),
-            Value::Float(x) => Some(*x),
+            Value::Float(x) => Some(x.get()),
             Value::Bool(b) => Some(f64::from(*b)),
             _ => None,
         })
@@ -291,7 +291,12 @@ mod tests {
         assert_eq!(chain_ess_of(&as_values), numeric, "цепочка `Int`");
 
         let floats: Vec<f64> = (0..64).map(|i| i as f64 * 0.25).collect();
-        let as_values = points(floats.iter().map(|x| Value::Float(*x)).collect());
+        let as_values = points(
+            floats
+                .iter()
+                .map(|x| Value::Float(kestrel_machine::value::NotNan::new(*x).unwrap()))
+                .collect(),
+        );
         assert_eq!(
             chain_ess_of(&as_values),
             chain_ess(&floats),
diff --git a/crates/kestrel-machine/src/dist.rs b/crates/kestrel-machine/src/dist.rs
index 31c88a0c60eae5188d6e5a2287b092169754fe3c..5321d6715d578331034a981d3929723daa7ff5e5 100644
--- a/crates/kestrel-machine/src/dist.rs
+++ b/crates/kestrel-machine/src/dist.rs
@@ -3,8 +3,12 @@
 //!
 //! Two invariants hold for every `Dist` that exists:
 //!
-//! - **parameters are valid** — they are checked once, when the constructor runs,
-//!   so `sample`, `log_prob`, `mean` and `variance` cannot fail;
+//! - **parameters are valid** — they are checked once, when the constructor runs.
+//!   Valid parameters do not make every computation defined, though: at extreme
+//!   ones a sampler or a statistic may have no admissible answer, and then it is
+//!   K0514 rather than a `NaN` (stage 2 spec § 3.3). So `sample` either gives a
+//!   value or [`Undefined`], and a statistic that becomes a program value passes
+//!   through [`Dist::defined`];
 //! - **weights are normalized** — `Exact` holds `log p` summing to one and
 //!   `Empirical` holds `log w` summing to one, with the evidence kept apart in
 //!   `log_z`, so every query reads the same numbers.
@@ -20,8 +24,9 @@ use rand_core::Rng;
 
 use kestrel_core::ir::Program;
 
+use crate::error::Undefined;
 use crate::num::{lgamma, logsumexp, norm_inv};
-use crate::value::{Value, compare_values, print_value};
+use crate::value::{NotNan, Value, canonical, compare_values, print_value};
 
 /// The ten built-in distributions of § 4.9. Parameters are validated by the
 /// constructors below.
@@ -164,7 +169,9 @@ impl<'p> Builtin<'p> {
                 }
             }
             if !merged {
-                aggregated.push((v.clone(), scaled));
+                // `-0.0` and `0.0` merged above, as one value; the row keeps `0.0`
+                // whichever came first (stage 2 spec § 3.4).
+                aggregated.push((canonical(v), scaled));
             }
         }
         sort_table(&mut aggregated)?;
@@ -840,7 +847,7 @@ fn std_gamma(rng: &mut dyn Rng, shape: f64) -> f64 {
 fn numeric(v: &Value<'_>) -> f64 {
     match v {
         Value::Int(n) => *n as f64,
-        Value::Float(x) => *x,
+        Value::Float(x) => x.get(),
         _ => unreachable!("`Num` guarantees a numeric value"),
     }
 }
@@ -859,7 +866,7 @@ impl<'p> Builtin<'p> {
     /// A value outside the support — including `±∞` — gives `-inf` (§ 4.9).
     pub fn log_prob(&self, v: &Value<'p>) -> f64 {
         if let Value::Float(x) = v {
-            if !x.is_finite() {
+            if !x.get().is_finite() {
                 return f64::NEG_INFINITY;
             }
         }
@@ -947,8 +954,12 @@ impl<'p> Builtin<'p> {
         }
     }
 
-    pub fn sample(&self, rng: &mut dyn Rng) -> Value<'p> {
-        match self {
+    /// A draw, or K0514 when the algorithm gives no number at these parameters:
+    /// `Beta(5e-324, 5e-324)` draws two gammas that both underflow to zero, and
+    /// `0 / 0` is not a value (stage 2 spec § 3.3). Only the continuous samplers
+    /// compute a `Float`; the others pick an `Int`, a `Bool` or a table entry.
+    pub fn sample(&self, rng: &mut dyn Rng) -> Result<Value<'p>, Undefined> {
+        Ok(match self {
             Builtin::Bernoulli(p) => Value::Bool(unit(rng) < *p),
             Builtin::Categorical(table) => {
                 let u = unit(rng);
@@ -961,7 +972,7 @@ impl<'p> Builtin<'p> {
                     acc += w;
                     last = Some(v);
                     if u < acc {
-                        return v.clone();
+                        return Ok(v.clone());
                     }
                 }
                 // Rounding can leave `u` just above the last boundary; the answer
@@ -1027,18 +1038,38 @@ impl<'p> Builtin<'p> {
                     Value::Int(envelope.sample(rng, pmf))
                 }
             }
-            Builtin::Normal(mu, sigma) => Value::Float(mu + sigma * std_normal(rng)),
+            Builtin::Normal(mu, sigma) => self.drawn(mu + sigma * std_normal(rng))?,
             // Interpolated rather than `a + (b - a) * u`: the width of a valid
             // range such as (-1.7e308, 1.7e308) overflows, while this form does
             // not.
-            Builtin::Uniform(a, b) => Value::Float(lerp(*a, *b, unit(rng))),
+            Builtin::Uniform(a, b) => self.drawn(lerp(*a, *b, unit(rng)))?,
             Builtin::Beta(alpha, beta) => {
                 let x = std_gamma(rng, *alpha);
                 let y = std_gamma(rng, *beta);
-                Value::Float(x / (x + y))
+                self.drawn(x / (x + y))?
             }
-            Builtin::Gamma(shape, rate) => Value::Float(std_gamma(rng, *shape) / rate),
-            Builtin::Exponential(rate) => Value::Float(-libm::log(unit_open(rng)) / rate),
+            Builtin::Gamma(shape, rate) => self.drawn(std_gamma(rng, *shape) / rate)?,
+            Builtin::Exponential(rate) => self.drawn(-libm::log(unit_open(rng)) / rate)?,
+        })
+    }
+
+    /// A drawn number as a value, or K0514 naming the distribution and its parameters.
+    fn drawn(&self, x: f64) -> Result<Value<'p>, Undefined> {
+        Value::float(x, || {
+            format!(
+                "`{}`: сэмплирование дало неопределённое значение",
+                self.signature()
+            )
+        })
+    }
+
+    /// The distribution as a program writes it, for a message. A `Categorical` needs
+    /// the program to print its values, so it is named without them; no message that
+    /// uses this one is about a `Categorical`.
+    fn signature(&self) -> String {
+        match numeric_args(self) {
+            Some(args) => format!("{}({args})", self.name()),
+            None => format!("{}(…)", self.name()),
         }
     }
 
@@ -1363,12 +1394,32 @@ impl<'p> Dist<'p> {
         }
     }
 
-    pub fn sample(&self, rng: &mut dyn Rng) -> Value<'p> {
+    /// A draw; only a built-in sampler computes a number, so only it can fail.
+    pub fn sample(&self, rng: &mut dyn Rng) -> Result<Value<'p>, Undefined> {
         match self {
             Dist::Builtin(b) => b.sample(rng),
-            Dist::Exact { table, .. } => pick(table, rng),
-            Dist::Empirical { points, .. } => pick(points, rng),
-        }
+            Dist::Exact { table, .. } => Ok(pick(table, rng)),
+            Dist::Empirical { points, .. } => Ok(pick(points, rng)),
+        }
+    }
+
+    /// `x`, the answer of the query `query` about this distribution, as a program
+    /// value — or K0514 naming the query and the distribution (stage 2 spec § 3.2).
+    /// `Categorical([(inf, 0.5), (-inf, 0.5)]).mean` is `inf - inf`, and it is here,
+    /// not in each statistic, that such an answer is refused: everything that hands a
+    /// statistic to the program — the query itself and the printing of a
+    /// distribution — passes through this one door.
+    pub fn defined(&self, query: &str, x: f64, program: &Program) -> Result<NotNan, Undefined> {
+        NotNan::or_undefined(x, || {
+            let of = match self {
+                Dist::Builtin(b) => match print_builtin(b, program) {
+                    Ok(text) => format!("`{text}`"),
+                    Err(_) => format!("`{}`", b.name()),
+                },
+                _ => format!("{} распределения", self.kind()),
+            };
+            format!("`{query}` от {of} не определено")
+        })
     }
 
     pub fn support_len(&self) -> Option<u128> {
@@ -1569,7 +1620,8 @@ fn aggregate<'p>(points: Vec<(Value<'p>, f64)>) -> Result<Vec<(Value<'p>, f64)>,
             Some((u, acc)) if compare_values(u, &v) == Some(Ordering::Equal) => {
                 *acc = logsumexp(&[*acc, w]);
             }
-            _ => merged.push((v, w)),
+            // The representative of the zeros is `0.0` (stage 2 spec § 3.4).
+            _ => merged.push((canonical(&v), w)),
         }
     }
     Ok(merged)
@@ -1734,10 +1786,13 @@ fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
 /// the most probable values otherwise.
 ///
 /// Every branch is deterministic, so golden tests are stable.
-pub fn print_dist(d: &Dist<'_>, program: &Program) -> String {
+///
+/// A summary computes statistics, and printing one with no answer is K0514, as asking
+/// for it would be (stage 2 spec § 3.2) — never a `NaN` on the screen.
+pub fn print_dist(d: &Dist<'_>, program: &Program) -> Result<String, Undefined> {
     const MAX_ROWS: usize = 20;
-    match d {
-        Dist::Builtin(b) => print_builtin(b, program),
+    Ok(match d {
+        Dist::Builtin(b) => print_builtin(b, program)?,
         _ => {
             let table = match d.table() {
                 Some(Ok(table)) => Some(table),
@@ -1745,33 +1800,31 @@ pub fn print_dist(d: &Dist<'_>, program: &Program) -> String {
                 // summary, which does not aggregate.
                 _ => None,
             };
-            let header = header_line(d);
+            let header = header_line(d, program)?;
             match table {
                 Some(table) if table.len() <= MAX_ROWS => {
                     let mut out = header;
                     out.push('\n');
-                    out.push_str(&print_table(&table, program));
+                    out.push_str(&print_table(&table, program)?);
                     out
                 }
                 _ => {
                     let mut out = header;
                     out.push('\n');
-                    out.push_str(&print_summary(d, program, MAX_ROWS));
+                    out.push_str(&print_summary(d, program, MAX_ROWS)?);
                     out
                 }
             }
         }
-    }
+    })
 }
 
-fn print_builtin(b: &Builtin<'_>, program: &Program) -> String {
-    let args = match b {
+/// The parameters of a built-in as a program writes them; `None` for `Categorical`,
+/// whose values need the program to be printed.
+fn numeric_args(b: &Builtin<'_>) -> Option<String> {
+    Some(match b {
         Builtin::Bernoulli(p) => format!("{p:?}"),
-        Builtin::Categorical(table) => table
-            .iter()
-            .map(|(v, w)| format!("({}, {w:?})", print_value(v, program)))
-            .collect::<Vec<_>>()
-            .join(", "),
+        Builtin::Categorical(_) => return None,
         Builtin::UniformInt(lo, hi) => format!("{lo}, {hi}"),
         Builtin::Binomial(n, p) => format!("{n}, {p:?}"),
         Builtin::Poisson(lambda) => format!("{lambda:?}"),
@@ -1780,20 +1833,34 @@ fn print_builtin(b: &Builtin<'_>, program: &Program) -> String {
         Builtin::Beta(alpha, beta) => format!("{alpha:?}, {beta:?}"),
         Builtin::Gamma(shape, rate) => format!("{shape:?}, {rate:?}"),
         Builtin::Exponential(rate) => format!("{rate:?}"),
-    };
-    match b {
+    })
+}
+
+/// A built-in prints as its constructor call. The values of a `Categorical` are
+/// comparable, so no distribution hides among them and this never fails in
+/// practice; the `Result` is what `print_value` returns.
+fn print_builtin(b: &Builtin<'_>, program: &Program) -> Result<String, Undefined> {
+    Ok(match (b, numeric_args(b)) {
+        (_, Some(args)) => format!("{}({args})", b.name()),
         // A categorical prints as the list it was built from.
-        Builtin::Categorical(_) => format!("Categorical([{args}])"),
-        _ => format!("{}({args})", b.name()),
-    }
+        (Builtin::Categorical(table), None) => {
+            let rows = table
+                .iter()
+                .map(|(v, w)| Ok(format!("({}, {w:?})", print_value(v, program)?)))
+                .collect::<Result<Vec<_>, Undefined>>()?;
+            format!("Categorical([{}])", rows.join(", "))
+        }
+        (_, None) => unreachable!("only `Categorical` has no numeric arguments"),
+    })
 }
 
-fn header_line(d: &Dist<'_>) -> String {
+fn header_line(d: &Dist<'_>, program: &Program) -> Result<String, Undefined> {
     let mut header = match d {
         Dist::Exact { table, .. } => format!("точное распределение: {} значений", table.len()),
         Dist::Empirical { points, .. } => {
             let mut text = format!("выборочное распределение: n = {}", points.len());
             if let Some(ess) = d.ess() {
+                let ess = d.defined("ess", ess, program)?.get();
                 text.push_str(&format!(", ESS = {:.1}", ess));
             }
             text
@@ -1801,14 +1868,18 @@ fn header_line(d: &Dist<'_>) -> String {
         Dist::Builtin(_) => unreachable!("handled by `print_dist`"),
     };
     if let Some(log_z) = d.log_evidence() {
+        let log_z = d.defined("log_evidence", log_z, program)?.get();
         header.push_str(&format!(", log Z = {log_z:.4}"));
     }
-    header
+    Ok(header)
 }
 
 /// `значение | вероятность | полоса`, twenty blocks wide at probability one.
-fn print_table(table: &[(Value<'_>, f64)], program: &Program) -> String {
-    let labels: Vec<String> = table.iter().map(|(v, _)| print_value(v, program)).collect();
+fn print_table(table: &[(Value<'_>, f64)], program: &Program) -> Result<String, Undefined> {
+    let labels = table
+        .iter()
+        .map(|(v, _)| print_value(v, program))
+        .collect::<Result<Vec<String>, Undefined>>()?;
     let width = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
     let mut out = String::new();
     for (label, (_, p)) in labels.iter().zip(table) {
@@ -1820,10 +1891,10 @@ fn print_table(table: &[(Value<'_>, f64)], program: &Program) -> String {
         out.push_str(row.trim_end());
         out.push('\n');
     }
-    out
+    Ok(out)
 }
 
-fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> String {
+fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> Result<String, Undefined> {
     let points = match d {
         Dist::Exact { table, .. } => table.clone(),
         Dist::Empirical { points, .. } => points.clone(),
@@ -1849,28 +1920,29 @@ fn print_summary(d: &Dist<'_>, program: &Program, max_rows: usize) -> String {
                 .collect(),
         };
         let shown = table.len().min(max_rows);
-        out.push_str(&print_table(&table[..shown], program));
+        out.push_str(&print_table(&table[..shown], program)?);
         if table.len() > shown {
             out.push_str(&format!("  … и ещё {} значений\n", table.len() - shown));
         }
-        return out;
+        return Ok(out);
     }
-    let sd = d.variance().max(0.0).sqrt();
-    out.push_str(&format!(
-        "  среднее {:.4}, ст. отклонение {sd:.4}\n",
-        d.mean()
-    ));
+    let mean = d.defined("mean", d.mean(), program)?.get();
+    // Checked before `max`: `f64::max` would quietly turn a `NaN` variance into 0.
+    let variance = d.defined("variance", d.variance(), program)?.get();
+    let sd = variance.max(0.0).sqrt();
+    out.push_str(&format!("  среднее {mean:.4}, ст. отклонение {sd:.4}\n"));
     let quantiles = [0.05, 0.25, 0.5, 0.75, 0.95];
-    let text: Vec<String> = quantiles
+    let text = quantiles
         .iter()
         .map(|q| {
             let value = d.quantile(*q).expect("a numeric table has quantiles");
-            format!("{:.0}% {value:.4}", q * 100.0)
+            let value = d.defined("quantile", value, program)?.get();
+            Ok(format!("{:.0}% {value:.4}", q * 100.0))
         })
-        .collect();
+        .collect::<Result<Vec<String>, Undefined>>()?;
     out.push_str(&format!("  квантили {}\n", text.join(", ")));
     out.push_str(&histogram(&points, 20));
-    out
+    Ok(out)
 }
 
 /// Twenty equal bins between the smallest and the largest value, with the
@@ -1941,7 +2013,7 @@ mod tests {
     }
 
     fn float(x: f64) -> Value<'static> {
-        Value::Float(x)
+        Value::Float(NotNan::new(x).expect("not NaN"))
     }
 
     fn close(got: f64, want: f64, tol: f64, what: &str) {
@@ -2222,7 +2294,7 @@ mod tests {
             let mut rng = rng();
             let mut sum = 0.0;
             for _ in 0..n {
-                let v = d.sample(&mut rng);
+                let v = d.sample(&mut rng).expect("drawn");
                 assert!(
                     d.log_prob(&v) > f64::NEG_INFINITY,
                     "{} produced {v:?} outside its own support",
@@ -2231,7 +2303,7 @@ mod tests {
                 sum += match v {
                     Value::Bool(b) => b as i64 as f64,
                     Value::Int(k) => k as f64,
-                    Value::Float(x) => x,
+                    Value::Float(x) => x.get(),
                     other => panic!("unexpected {other:?}"),
                 };
             }
@@ -2385,7 +2457,7 @@ mod tests {
             let mut rng = rng();
             let mut ones = 0;
             for _ in 0..n {
-                if matches!(d.sample(&mut rng), Value::Int(1)) {
+                if matches!(d.sample(&mut rng).expect("drawn"), Value::Int(1)) {
                     ones += 1;
                 }
             }
@@ -2462,7 +2534,7 @@ mod tests {
         let mut rng = rng();
         let (mut negative, mut positive) = (0, 0);
         for _ in 0..1000 {
-            match d.sample(&mut rng) {
+            match d.sample(&mut rng).expect("drawn") {
                 Value::Int(k) if k < 0 => negative += 1,
                 Value::Int(_) => positive += 1,
                 other => panic!("expected an Int, got {other:?}"),
@@ -2476,7 +2548,7 @@ mod tests {
         let almost = Builtin::uniform_int(i64::MIN + 1, i64::MAX).unwrap();
         assert_eq!(almost.support_len(), Some((1u128 << 64) - 1));
         for _ in 0..1000 {
-            match almost.sample(&mut rng) {
+            match almost.sample(&mut rng).expect("drawn") {
                 Value::Int(k) => assert!(k > i64::MIN),
                 other => panic!("expected an Int, got {other:?}"),
             }
@@ -2495,7 +2567,7 @@ mod tests {
             let mut rng = rng();
             let mut counts = std::collections::BTreeMap::new();
             for _ in 0..n {
-                match d.sample(&mut rng) {
+                match d.sample(&mut rng).expect("drawn") {
                     Value::Int(k) => *counts.entry(k).or_insert(0u32) += 1,
                     other => panic!("expected an Int, got {other:?}"),
                 }
@@ -2649,8 +2721,9 @@ mod tests {
         );
         let mut rng = rng();
         for _ in 0..1000 {
-            match wide.sample(&mut rng) {
+            match wide.sample(&mut rng).expect("drawn") {
                 Value::Float(x) => {
+                    let x = x.get();
                     assert!(x.is_finite(), "sampled {x}");
                     assert!((-1.7e308..=1.7e308).contains(&x), "sampled {x}");
                 }
@@ -2662,8 +2735,9 @@ mod tests {
         // which is what a finite log density says.
         let same_sign = Builtin::uniform(1.0e307, 1.7e308).unwrap();
         for _ in 0..1000 {
-            match same_sign.sample(&mut rng) {
+            match same_sign.sample(&mut rng).expect("drawn") {
                 Value::Float(x) => {
+                    let x = x.get();
                     assert!((1.0e307..=1.7e308).contains(&x), "sampled {x}");
                     assert!(
                         same_sign.log_prob(&float(x)).is_finite(),
@@ -2691,7 +2765,7 @@ mod tests {
         let d = Builtin::categorical(&[(int(1), 0.0), (int(2), 1.0), (int(3), 0.0)]).unwrap();
         let mut rng = rng();
         for _ in 0..2000 {
-            match d.sample(&mut rng) {
+            match d.sample(&mut rng).expect("drawn") {
                 Value::Int(2) => {}
                 other => panic!("drew {other:?}, which has no mass"),
             }
@@ -2700,7 +2774,7 @@ mod tests {
         let table =
             Dist::empirical(vec![(int(7), 0.0), (int(9), f64::NEG_INFINITY)], None).unwrap();
         for _ in 0..500 {
-            match table.sample(&mut rng) {
+            match table.sample(&mut rng).expect("drawn") {
                 Value::Int(7) => {}
                 other => panic!("drew {other:?}, which has no mass"),
             }
@@ -3417,4 +3491,161 @@ mod tests {
             }
         }
     }
+
+    /// Every constructor refuses a `NaN` parameter itself and names it (K0506 at the
+    /// call). No program can reach this any more — `0.0 / 0.0` stops at the division
+    /// (stage 2 spec § 3.6) — so the guard is held here, where `NaN` can be passed in.
+    #[test]
+    fn every_constructor_refuses_a_nan_parameter_by_name() {
+        let nan = f64::NAN;
+        let cases: Vec<(&str, Result<Builtin<'static>, BuildError>, &[&str])> = vec![
+            (
+                "Bernoulli",
+                Builtin::bernoulli(nan),
+                &["`Bernoulli`", "`p`"],
+            ),
+            (
+                "Categorical",
+                Builtin::categorical(&[(int(1), nan)]),
+                &["`Categorical`", "вес"],
+            ),
+            (
+                "Binomial",
+                Builtin::binomial(10, nan),
+                &["`Binomial`", "`p`"],
+            ),
+            ("Poisson", Builtin::poisson(nan), &["`Poisson`", "`λ`"]),
+            ("Normal μ", Builtin::normal(nan, 1.0), &["`Normal`", "`μ`"]),
+            ("Normal σ", Builtin::normal(0.0, nan), &["`Normal`", "`σ`"]),
+            (
+                "Uniform a",
+                Builtin::uniform(nan, 1.0),
+                &["`Uniform`", "`a`"],
+            ),
+            (
+                "Uniform b",
+                Builtin::uniform(0.0, nan),
+                &["`Uniform`", "`b`"],
+            ),
+            ("Beta α", Builtin::beta(nan, 1.0), &["`Beta`", "`α`"]),
+            ("Beta β", Builtin::beta(1.0, nan), &["`Beta`", "`β`"]),
+            ("Gamma k", Builtin::gamma(nan, 1.0), &["`Gamma`", "`k`"]),
+            (
+                "Gamma rate",
+                Builtin::gamma(1.0, nan),
+                &["`Gamma`", "`rate`"],
+            ),
+            (
+                "Exponential",
+                Builtin::exponential(nan),
+                &["`Exponential`", "`rate`"],
+            ),
+        ];
+        for (what, built, names) in cases {
+            let message = built.expect_err(what);
+            for name in names {
+                assert!(message.contains(name), "{what}: {message}");
+            }
+        }
+        // The tabular results refuse a `NaN` weight the same way.
+        assert!(Dist::exact(vec![(int(1), nan)]).is_err());
+        assert!(Dist::empirical(vec![(int(1), nan)], None).is_err());
+        assert!(Dist::chain(vec![(int(1), nan)], 1.0).is_err());
+    }
+
+    /// `Beta(5e-324, 5e-324)` draws two gammas that underflow to zero, and `0 / 0` is
+    /// not a value: the sampler answers K0514 naming the distribution, where it used
+    /// to hand the program a `NaN` (stage 2 spec § 3.2).
+    #[test]
+    fn a_sampler_with_no_number_refuses_by_name() {
+        let d = Builtin::beta(5e-324, 5e-324).unwrap();
+        let mut rng = rng();
+        let refused = d.sample(&mut rng).expect_err("0 / 0");
+        assert_eq!(
+            refused.0,
+            "`Beta(5e-324, 5e-324)`: сэмплирование дало неопределённое значение"
+        );
+        // Every draw of an ordinary distribution is still a value.
+        let ordinary = Builtin::beta(2.0, 3.0).unwrap();
+        for _ in 0..100 {
+            assert!(ordinary.sample(&mut rng).is_ok());
+        }
+    }
+
+    fn program() -> Program {
+        Program {
+            enums: vec![],
+            globals: vec![],
+            main: kestrel_core::ir::Expr::Ret(kestrel_core::ir::Atom::Lit(
+                kestrel_syntax::ast::Lit::Unit,
+            )),
+        }
+    }
+
+    /// A statistic with no answer is refused at the one door it passes to become a
+    /// value, and the message names the query and the distribution.
+    #[test]
+    fn a_statistic_with_no_answer_is_refused_by_name() {
+        let p = program();
+        let d = Dist::Builtin(
+            Builtin::categorical(&[(float(f64::INFINITY), 0.5), (float(f64::NEG_INFINITY), 0.5)])
+                .unwrap(),
+        );
+        assert!(d.mean().is_nan(), "the statistic itself stays a plain f64");
+        let refused = d.defined("mean", d.mean(), &p).expect_err("inf - inf");
+        assert_eq!(
+            refused.0,
+            "`mean` от `Categorical([(-inf, 0.5), (inf, 0.5)])` не определено"
+        );
+        let sampled = Dist::empirical(vec![(int(1), 0.0)], None).unwrap();
+        let refused = sampled.defined("ess", f64::NAN, &p).expect_err("NaN");
+        assert_eq!(
+            refused.0,
+            "`ess` от выборочного распределения не определено"
+        );
+        assert_eq!(sampled.defined("ess", 1.0, &p).map(NotNan::get), Ok(1.0));
+    }
+
+    /// Printing a summary computes the mean, and a mean of `inf` and `-inf` stops the
+    /// printing with K0514 instead of showing `NaN` (stage 2 spec § 3.2). The same
+    /// values in a small table print, because a table computes no statistic.
+    #[test]
+    fn printing_a_summary_with_no_mean_is_refused() {
+        let p = program();
+        let mut points: Vec<(Value<'static>, f64)> =
+            (0..30).map(|i| (float(f64::from(i)), 0.0)).collect();
+        points.push((float(f64::INFINITY), 0.0));
+        points.push((float(f64::NEG_INFINITY), 0.0));
+        let wide = Dist::empirical(points, None).unwrap();
+        let refused = print_dist(&wide, &p).expect_err("no mean");
+        assert!(refused.0.contains("`mean`"), "{}", refused.0);
+        let small = Dist::empirical(
+            vec![(float(f64::INFINITY), 0.0), (float(f64::NEG_INFINITY), 0.0)],
+            None,
+        )
+        .unwrap();
+        let text = print_dist(&small, &p).expect("a table needs no statistic");
+        assert!(text.contains("-inf") && !text.contains("NaN"), "{text}");
+    }
+
+    /// The zeros are one value in every canonical table, kept as `0.0` whichever came
+    /// first (stage 2 spec § 3.4), and `log_prob` finds that row from either zero.
+    #[test]
+    fn the_zeros_merge_into_one_row_of_zero() {
+        let p = program();
+        for items in [
+            vec![(float(-0.0), 0.5), (float(0.0), 0.5)],
+            vec![(float(0.0), 0.5), (float(-0.0), 0.5)],
+            vec![(float(-0.0), 1.0)],
+        ] {
+            let d = Dist::Builtin(Builtin::categorical(&items).unwrap());
+            assert_eq!(print_dist(&d, &p).unwrap(), "Categorical([(0.0, 1.0)])");
+            assert_eq!(d.log_prob(&float(-0.0)), 0.0);
+            let exact = Dist::exact(items.iter().map(|(v, _)| (v.clone(), 0.0)).collect()).unwrap();
+            let table = exact.table().unwrap().unwrap();
+            assert_eq!(table.len(), 1);
+            assert_eq!(print_value(&table[0].0, &p).unwrap(), "0.0");
+            assert_eq!(exact.log_prob(&float(-0.0)), 0.0);
+        }
+    }
 }
diff --git a/crates/kestrel-machine/src/error.rs b/crates/kestrel-machine/src/error.rs
index ad854997ffb128d713ccc206176fd35c80f428e8..f17d648b29112ee8eda899890f5c8276d71ccc55 100644
--- a/crates/kestrel-machine/src/error.rs
+++ b/crates/kestrel-machine/src/error.rs
@@ -15,8 +15,9 @@ pub mod codes {
         OUT_OF_FUEL = "K0504";
         /// A probabilistic construct that is still missing.
         PROBABILISTIC = "K0505";
-        /// An invalid parameter of a distribution or of a strategy, `NaN` in an
-        /// observation, `NaN`/`+∞` in a weight, a quantile outside `[0, 1]`.
+        /// An invalid parameter of a distribution or of a strategy, `+∞` in a
+        /// weight, a quantile outside `[0, 1]`. (`NaN` cannot reach these checks from
+        /// a program any more: it is K0514 where it would arise.)
         BAD_PARAMETER = "K0506";
         /// `Enumerate` met a `sample` of a distribution without a finite support.
         NO_SUPPORT = "K0507";
@@ -39,6 +40,10 @@ pub mod codes {
         ZERO_LIKELIHOOD = "K0512";
         /// `observe` against a distribution of samples, at a continuous value.
         OBSERVE_EMPIRICAL_CONTINUOUS = "K0513";
+        /// A computation did not produce an admissible number: the IEEE 754 result
+        /// would be `NaN` — `0.0 / 0.0`, `log(-1.0)`, `inf - inf`, a sampler or a
+        /// statistic at extreme parameters (stage 2 spec § 3.5).
+        UNDEFINED = "K0514";
     }
 }
 
@@ -63,3 +68,16 @@ impl RuntimeError {
         Diagnostic::new(self.code, self.message.clone(), self.span)
     }
 }
+
+/// A computation whose result would be `NaN` (K0514), before it has a place in the
+/// program: the machine's numerics do not know spans, so the caller that does adds
+/// one with [`Undefined::at`]. The message names the operation and its arguments
+/// (stage 2 spec § 3.1 p. 2).
+#[derive(Clone, Debug, PartialEq, Eq)]
+pub struct Undefined(pub String);
+
+impl Undefined {
+    pub fn at(self, span: Span) -> RuntimeError {
+        RuntimeError::new(codes::UNDEFINED, self.0, span)
+    }
+}
diff --git a/crates/kestrel-machine/src/machine.rs b/crates/kestrel-machine/src/machine.rs
index c19b09d18ef6ff11e3d6de742d53c3afeae70148..321c554c5fd8e4d8ee1134abec9d7e4a6560ef74 100644
--- a/crates/kestrel-machine/src/machine.rs
+++ b/crates/kestrel-machine/src/machine.rs
@@ -18,7 +18,7 @@ use crate::addr::Addr;
 use crate::error::{RuntimeError, codes};
 use crate::list::List;
 use crate::prim;
-use crate::value::{Closure, Env, ModelValue, Value, ValueList, values_equal};
+use crate::value::{Closure, Env, ModelValue, NotNan, Value, ValueList, values_equal};
 
 /// What the machine is doing: evaluating an expression, or returning a value.
 #[derive(Clone)]
@@ -289,18 +289,11 @@ impl<'p> Machine<'p> {
             }
             CompKind::Observe(d, v, site) => {
                 let dist = self.atom(d);
+                // `±∞` is just a value outside the support and is left to
+                // `log_prob`. `NaN` needs no check here, nor anywhere inside a
+                // tuple or an `Option`: a `Float` value cannot be `NaN` (stage 2
+                // spec § 3.2).
                 let value = self.atom(v);
-                // § 4.9: `NaN` in an observation is an error, while `±∞` is just
-                // a value outside the support and leaves that to `log_prob`.
-                if let Value::Float(x) = &value {
-                    if x.is_nan() {
-                        return Some(Step::Error(RuntimeError::new(
-                            codes::BAD_PARAMETER,
-                            "`observe` получил `NaN` вместо наблюдения",
-                            c.span,
-                        )));
-                    }
-                }
                 let (addr, next) = self.addr.choice(*site);
                 self.addr = next;
                 Some(Step::Observe {
@@ -312,12 +305,13 @@ impl<'p> Machine<'p> {
             }
             CompKind::Factor(w) => {
                 let log_w = match self.atom(w) {
-                    Value::Float(x) => x,
+                    Value::Float(x) => x.get(),
                     _ => unreachable!("`factor` takes a Float"),
                 };
-                // § 4.9: `NaN` and `+∞` are errors; `-∞` is how a program rejects
-                // a trace, and `condition(false)` relies on it.
-                if log_w.is_nan() || log_w == f64::INFINITY {
+                // § 4.9: `+∞` is an error; `-∞` is how a program rejects a trace,
+                // and `condition(false)` relies on it. `NaN` cannot reach here: a
+                // `Float` value is never `NaN` (stage 2 spec § 3.2).
+                if log_w == f64::INFINITY {
                     return Some(Step::Error(RuntimeError::new(
                         codes::BAD_PARAMETER,
                         format!("`factor` получил недопустимый вес {log_w}"),
@@ -450,7 +444,9 @@ impl<'p> Machine<'p> {
 fn literal<'p>(l: &Lit) -> Value<'p> {
     match l {
         Lit::Int(n) => Value::Int(*n),
-        Lit::Float(x) => Value::Float(*x),
+        // A literal is a decimal the lexer read (`1e999` is `inf`) or a constant
+        // lowering put in (`pi`, the `-inf` of `condition`): never `NaN`.
+        Lit::Float(x) => Value::Float(NotNan::new(*x).expect("a literal is never NaN")),
         Lit::Bool(b) => Value::Bool(*b),
         Lit::Str(s) => Value::str(s),
         Lit::Unit => Value::Unit,
diff --git a/crates/kestrel-machine/src/prim.rs b/crates/kestrel-machine/src/prim.rs
index 76b0dfb293ff80fa3b97f5e14ab038aff7db0919..3063f1dde0a93e7a79d19a9952ea371db5edc31d 100644
--- a/crates/kestrel-machine/src/prim.rs
+++ b/crates/kestrel-machine/src/prim.rs
@@ -9,8 +9,8 @@ use kestrel_core::ir::{OPTION_NONE, OPTION_SOME, PrimOp, Program};
 use kestrel_syntax::Span;
 
 use crate::dist::{BuildError, Builtin, Dist};
-use crate::error::{RuntimeError, codes};
-use crate::value::{Value, ValueList, print_value, values_equal};
+use crate::error::{RuntimeError, Undefined, codes};
+use crate::value::{NotNan, Value, ValueList, print_value, values_equal};
 
 type Res<'p> = Result<Value<'p>, RuntimeError>;
 
@@ -25,6 +25,32 @@ pub fn eval<'p>(
     use PrimOp::*;
     let err = |message: &str, code: &'static str| RuntimeError::new(code, message, span);
     let overflow = || err("переполнение Int", codes::ARITHMETIC);
+    // A `Float` result, or K0514 with the message `what` builds (stage 2 spec § 3.1).
+    let defined = |x: f64, what: &dyn Fn() -> String| -> Res<'p> {
+        Value::float(x, what).map_err(|e| e.at(span))
+    };
+    // `a op b` with no IEEE answer: `0.0 / 0.0`, `inf - inf`, `0.0 * inf`, `inf % 2.0`.
+    let arithmetic = |sign: &str, apply: fn(f64, f64) -> f64| {
+        let (a, b) = (float_of(&args[0]), float_of(&args[1]));
+        defined(apply(a, b), &|| {
+            format!("`{a:?} {sign} {b:?}` не определено")
+        })
+    };
+    // `floor`/`round` into `Int`: anything outside `[-2^63, 2^63)`, infinities
+    // included, is an `Int` overflow, never a silently different number (§ 3.1 p. 4).
+    let to_int = |name: &str, x: f64, r: f64| -> Res<'p> {
+        // `2^63` is exact in `f64`, so both bounds are; `i64::MAX as f64` rounds up to
+        // `2^63` itself, which is why the upper bound is strict.
+        const BOUND: f64 = 9_223_372_036_854_775_808.0;
+        if (-BOUND..BOUND).contains(&r) {
+            int(r as i64)
+        } else {
+            Err(err(
+                &format!("переполнение Int: `{name}({x:?})` не помещается в Int"),
+                codes::ARITHMETIC,
+            ))
+        }
+    };
     match op {
         // --- Int arithmetic -------------------------------------------------
         IntAdd => int(int_of(&args[0])
@@ -57,12 +83,13 @@ pub fn eval<'p>(
         IntGe => bool_(int_of(&args[0]) >= int_of(&args[1])),
 
         // --- Float arithmetic ----------------------------------------------
-        FloatAdd => float(float_of(&args[0]) + float_of(&args[1])),
-        FloatSub => float(float_of(&args[0]) - float_of(&args[1])),
-        FloatMul => float(float_of(&args[0]) * float_of(&args[1])),
-        FloatDiv => float(float_of(&args[0]) / float_of(&args[1])),
-        FloatRem => float(float_of(&args[0]) % float_of(&args[1])),
-        FloatNeg => float(-float_of(&args[0])),
+        FloatAdd => arithmetic("+", |a, b| a + b),
+        FloatSub => arithmetic("-", |a, b| a - b),
+        FloatMul => arithmetic("*", |a, b| a * b),
+        // `x / 0.0` is `±inf` for `x ≠ 0`, not an error; only `0.0 / 0.0` is.
+        FloatDiv => arithmetic("/", |a, b| a / b),
+        FloatRem => arithmetic("%", |a, b| a % b),
+        FloatNeg => Ok(Value::Float(negate(&args[0]))),
         FloatLt => bool_(float_of(&args[0]) < float_of(&args[1])),
         FloatLe => bool_(float_of(&args[0]) <= float_of(&args[1])),
         FloatGt => bool_(float_of(&args[0]) > float_of(&args[1])),
@@ -81,19 +108,66 @@ pub fn eval<'p>(
         Not => bool_(!bool_of(&args[0])),
 
         // --- numbers -------------------------------------------------------
-        ToFloat => float(int_of(&args[0]) as f64),
-        Floor => int(float_of(&args[0]).floor() as i64),
-        Round => int(float_of(&args[0]).round() as i64),
+        ToFloat => Ok(Value::Float(
+            NotNan::new(int_of(&args[0]) as f64).expect("an Int converts to a number"),
+        )),
+        Floor => {
+            let x = float_of(&args[0]);
+            to_int("floor", x, x.floor())
+        }
+        // Half away from zero: `round(-2.5) = -3`.
+        Round => {
+            let x = float_of(&args[0]);
+            to_int("round", x, x.round())
+        }
         IntAbs => int(int_of(&args[0]).checked_abs().ok_or_else(overflow)?),
-        FloatAbs => float(float_of(&args[0]).abs()),
+        // `abs(-0.0) = 0.0`, `abs(-inf) = inf`.
+        FloatAbs => Ok(Value::Float(
+            NotNan::new(float_of(&args[0]).abs())
+                .expect("the absolute value of a number is a number"),
+        )),
         IntMin => int(int_of(&args[0]).min(int_of(&args[1]))),
         IntMax => int(int_of(&args[0]).max(int_of(&args[1]))),
-        FloatMin => float(float_of(&args[0]).min(float_of(&args[1]))),
-        FloatMax => float(float_of(&args[0]).max(float_of(&args[1]))),
-        Exp => float(libm::exp(float_of(&args[0]))),
-        Log => float(libm::log(float_of(&args[0]))),
-        Sqrt => float(float_of(&args[0]).sqrt()),
-        Pow => float(libm::pow(float_of(&args[0]), float_of(&args[1]))),
+        // On a tie the first argument, so `min(-0.0, 0.0) = -0.0` and
+        // `min(0.0, -0.0) = 0.0` (§ 4.2) — `f64::min` leaves the zero unspecified.
+        FloatMin => Ok(if float_of(&args[1]) < float_of(&args[0]) {
+            args[1].clone()
+        } else {
+            args[0].clone()
+        }),
+        FloatMax => Ok(if float_of(&args[1]) > float_of(&args[0]) {
+            args[1].clone()
+        } else {
+            args[0].clone()
+        }),
+        Exp => {
+            let x = float_of(&args[0]);
+            defined(libm::exp(x), &|| format!("`exp({x:?})` не определено"))
+        }
+        Log => {
+            let x = float_of(&args[0]);
+            defined(libm::log(x), &|| {
+                format!("`log` от отрицательного числа: {x:?}")
+            })
+        }
+        Sqrt => {
+            let x = float_of(&args[0]);
+            defined(x.sqrt(), &|| {
+                format!("`sqrt` от отрицательного числа: {x:?}")
+            })
+        }
+        // Every special case is `libm::pow`'s (C99 Annex F); the one where it gives
+        // `NaN` — a finite negative base with a finite non-integer exponent — is the
+        // error (§ 4.2).
+        Pow => {
+            let (x, y) = (float_of(&args[0]), float_of(&args[1]));
+            defined(libm::pow(x, y), &|| {
+                format!(
+                    "`pow({x:?}, {y:?})` не определено: отрицательное основание \
+                     в нецелой степени"
+                )
+            })
+        }
 
         // --- lists ---------------------------------------------------------
         Len => int(list_of(&args[0]).len() as i64),
@@ -108,7 +182,16 @@ pub fn eval<'p>(
             }
             int(sum)
         }
-        FloatSum => float(list_of(&args[0]).iter().map(float_of).sum()),
+        // Left to right from `0.0`; `inf + -inf` on the way has no answer (§ 4.2).
+        // An explicit fold, not `Iterator::sum`: that one starts from `-0.0`, so the
+        // sum of an empty list printed as `-0.0`.
+        FloatSum => defined(
+            list_of(&args[0])
+                .iter()
+                .map(float_of)
+                .fold(0.0, |acc, x| acc + x),
+            &|| "`sum` не определена: в списке есть и `inf`, и `-inf`".to_string(),
+        ),
         Zip => {
             let items: Vec<Value> = list_of(&args[0])
                 .iter()
@@ -229,10 +312,15 @@ pub fn eval<'p>(
             let joined = format!("{}{}", str_of(&args[0]), str_of(&args[1]));
             Ok(Value::str(joined))
         }
-        ToString => Ok(Value::str(print_value(&args[0], program))),
+        // Printing a distribution computes its statistics, which may have no
+        // answer (§ 3.2): then nothing is printed and the program stops with K0514.
+        ToString => Ok(Value::str(
+            print_value(&args[0], program).map_err(|e| e.at(span))?,
+        )),
         Print => {
+            let text = print_value(&args[0], program).map_err(|e| e.at(span))?;
             // A closed pipe is not a program error: `kestrel run … | head`.
-            let _ = writeln!(out, "{}", print_value(&args[0], program));
+            let _ = writeln!(out, "{text}");
             Ok(Value::Unit)
         }
 
@@ -264,14 +352,27 @@ pub fn eval<'p>(
         Exponential => dist(Builtin::exponential(float_of(&args[0])), span),
 
         // --- queries ---------------------------------------------------------
-        Prob => float(libm::exp(dist_of(&args[0]).log_prob(&args[1]))),
-        LogProb => float(dist_of(&args[0]).log_prob(&args[1])),
-        Mean => float(dist_of(&args[0]).mean()),
-        Variance => float(dist_of(&args[0]).variance()),
+        Prob => {
+            let d = dist_of(&args[0]);
+            statistic(d, "prob", libm::exp(d.log_prob(&args[1])), program, span)
+        }
+        LogProb => {
+            let d = dist_of(&args[0]);
+            statistic(d, "log_prob", d.log_prob(&args[1]), program, span)
+        }
+        Mean => {
+            let d = dist_of(&args[0]);
+            statistic(d, "mean", d.mean(), program, span)
+        }
+        Variance => {
+            let d = dist_of(&args[0]);
+            statistic(d, "variance", d.variance(), program, span)
+        }
         Quantile => {
             let d = dist_of(&args[0]);
             let q = float_of(&args[1]);
-            if q.is_nan() || !(0.0..=1.0).contains(&q) {
+            // `q` is a `Float` value, so never `NaN` (stage 2 spec § 3.2).
+            if !(0.0..=1.0).contains(&q) {
                 return Err(RuntimeError::new(
                     codes::BAD_PARAMETER,
                     format!("`quantile` ожидает вероятность в [0, 1], а не {q}"),
@@ -279,7 +380,7 @@ pub fn eval<'p>(
                 ));
             }
             match d.quantile(q) {
-                Some(x) => float(x),
+                Some(x) => statistic(d, "quantile", x, program, span),
                 None => Err(not_applicable("quantile", d, span)),
             }
         }
@@ -287,7 +388,7 @@ pub fn eval<'p>(
             let d = dist_of(&args[0]);
             too_big_to_build("table", d, span)?;
             match d.table() {
-                Some(Ok(table)) => Ok(pairs(table)),
+                Some(Ok(table)) => pairs(table, d, "table", program, span),
                 // A table has to compare its values in order to aggregate them.
                 Some(Err(message)) => Err(RuntimeError::new(codes::NOT_COMPARABLE, message, span)),
                 None => Err(not_applicable("table", d, span)),
@@ -304,21 +405,21 @@ pub fn eval<'p>(
             }
             too_big_to_build("samples", d, span)?;
             match d.samples() {
-                Some(points) => Ok(pairs(points)),
+                Some(points) => pairs(points, d, "samples", program, span),
                 None => Err(not_applicable("samples", d, span)),
             }
         }
         LogEvidence => {
             let d = dist_of(&args[0]);
             match d.log_evidence() {
-                Some(z) => float(z),
+                Some(z) => statistic(d, "log_evidence", z, program, span),
                 None => Err(not_applicable("log_evidence", d, span)),
             }
         }
         Ess => {
             let d = dist_of(&args[0]);
             match d.ess() {
-                Some(n) => float(n),
+                Some(n) => statistic(d, "ess", n, program, span),
                 None => Err(not_applicable("ess", d, span)),
             }
         }
@@ -399,14 +500,36 @@ fn categorical_items<'p>(v: &Value<'p>) -> Vec<(Value<'p>, f64)> {
         .collect()
 }
 
-/// Value–number pairs as the `List<(T, Float)>` the language sees.
-fn pairs<'p>(points: Vec<(Value<'p>, f64)>) -> Value<'p> {
-    Value::List(
-        points
-            .into_iter()
-            .map(|(v, p)| Value::Tuple(Rc::from([v, Value::Float(p)])))
-            .collect(),
-    )
+/// Value–number pairs as the `List<(T, Float)>` the language sees; a weight with no
+/// answer is K0514 naming the query.
+fn pairs<'p>(
+    points: Vec<(Value<'p>, f64)>,
+    d: &Dist<'p>,
+    query: &str,
+    program: &Program,
+    span: Span,
+) -> Res<'p> {
+    let items = points
+        .into_iter()
+        .map(|(v, p)| {
+            let p = d.defined(query, p, program).map_err(|e| e.at(span))?;
+            Ok(Value::Tuple(Rc::from([v, Value::Float(p)])))
+        })
+        .collect::<Result<Vec<_>, RuntimeError>>()?;
+    Ok(Value::List(items.into_iter().collect()))
+}
+
+/// The answer of a query as a `Float` value, or K0514 naming the query and the
+/// distribution.
+fn statistic<'p>(d: &Dist<'p>, query: &str, x: f64, program: &Program, span: Span) -> Res<'p> {
+    d.defined(query, x, program)
+        .map(Value::Float)
+        .map_err(|e: Undefined| e.at(span))
+}
+
+/// `-x`: negation never makes a `NaN` out of a number.
+fn negate<'p>(v: &Value<'p>) -> NotNan {
+    NotNan::new(-float_of(v)).expect("the negation of a number is a number")
 }
 
 fn dist_of<'a, 'p>(v: &'a Value<'p>) -> &'a Dist<'p> {
@@ -420,10 +543,6 @@ fn int<'p>(n: i64) -> Res<'p> {
     Ok(Value::Int(n))
 }
 
-fn float<'p>(x: f64) -> Res<'p> {
-    Ok(Value::Float(x))
-}
-
 fn some(v: Value<'_>) -> Value<'_> {
     Value::Ctor(OPTION_SOME, Rc::from([v]))
 }
@@ -460,7 +579,7 @@ fn int_of(v: &Value<'_>) -> i64 {
 
 fn float_of(v: &Value<'_>) -> f64 {
     match v {
-        Value::Float(x) => *x,
+        Value::Float(x) => x.get(),
         _ => unreachable!("the type checker guarantees a Float"),
     }
 }
@@ -518,6 +637,10 @@ mod tests {
         }
     }
 
+    fn fl(x: f64) -> Value<'static> {
+        Value::Float(NotNan::new(x).expect("not NaN"))
+    }
+
     fn call<'p>(op: PrimOp, args: &[Value<'p>]) -> Result<Value<'p>, RuntimeError> {
         let mut sink = Vec::new();
         eval(op, args, Span::default(), &program(), &mut sink)
@@ -586,7 +709,7 @@ mod tests {
     fn cons_puts_a_value_in_front() {
         let xs = list([Value::Int(2)]);
         let consed = call(PrimOp::Cons, &[Value::Int(1), xs]).expect("cons succeeds");
-        assert_eq!(print_value(&consed, &program()), "[1, 2]");
+        assert_eq!(print_value(&consed, &program()).unwrap(), "[1, 2]");
     }
 
     #[test]
@@ -633,37 +756,39 @@ mod tests {
         // σ = 0.1 puts the density at the mean above one, which is exactly the
         // case that proves `log_prob` may be positive: it is a log density, not a
         // log probability.
-        let d = call(PrimOp::Normal, &[Value::Float(0.0), Value::Float(0.1)]).expect("valid");
+        let d = call(PrimOp::Normal, &[fl(0.0), fl(0.1)]).expect("valid");
         match &d {
             Value::Dist(_) => {}
             other => panic!("expected a distribution, got {}", other.kind_name()),
         }
-        let at_mean = call(PrimOp::LogProb, &[d.clone(), Value::Float(0.0)]).expect("log_prob");
+        let at_mean = call(PrimOp::LogProb, &[d.clone(), fl(0.0)]).expect("log_prob");
         match at_mean {
-            Value::Float(x) => assert!(x > 0.0, "log density at the mean is positive: {x}"),
+            Value::Float(x) => {
+                let x = x.get();
+                assert!(x > 0.0, "log density at the mean is positive: {x}")
+            }
             other => panic!("expected a Float, got {}", other.kind_name()),
         }
         assert_eq!(
-            code(PrimOp::Normal, &[Value::Float(0.0), Value::Float(0.0)]),
+            code(PrimOp::Normal, &[fl(0.0), fl(0.0)]),
             codes::BAD_PARAMETER,
             "σ must be positive"
         );
         assert_eq!(
-            code(PrimOp::Poisson, &[Value::Float(f64::NAN)]),
-            codes::BAD_PARAMETER
-        );
-        assert_eq!(
-            code(PrimOp::Bernoulli, &[Value::Float(f64::INFINITY)]),
+            code(PrimOp::Bernoulli, &[fl(f64::INFINITY)]),
             codes::BAD_PARAMETER
         );
         // `Categorical` takes the list of pairs the language builds.
         let items = list([
-            Value::Tuple(Rc::from([Value::Int(1), Value::Float(1.0)])),
-            Value::Tuple(Rc::from([Value::Int(2), Value::Float(3.0)])),
+            Value::Tuple(Rc::from([Value::Int(1), fl(1.0)])),
+            Value::Tuple(Rc::from([Value::Int(2), fl(3.0)])),
         ]);
         let categorical = call(PrimOp::Categorical, &[items]).expect("valid");
         match call(PrimOp::Prob, &[categorical, Value::Int(2)]).expect("prob") {
-            Value::Float(p) => assert!((p - 0.75).abs() < 1e-12, "p(2) = {p}"),
+            Value::Float(p) => {
+                let p = p.get();
+                assert!((p - 0.75).abs() < 1e-12, "p(2) = {p}")
+            }
             other => panic!("expected a Float, got {}", other.kind_name()),
         }
     }
@@ -672,7 +797,7 @@ mod tests {
     /// the message names both the query and the kind.
     #[test]
     fn inapplicable_queries_report_k0510() {
-        let normal = call(PrimOp::Normal, &[Value::Float(0.0), Value::Float(1.0)]).expect("valid");
+        let normal = call(PrimOp::Normal, &[fl(0.0), fl(1.0)]).expect("valid");
         for query in [PrimOp::LogEvidence, PrimOp::Ess, PrimOp::Samples] {
             let error = call(query, std::slice::from_ref(&normal)).expect_err("not applicable");
             assert_eq!(error.code, codes::NOT_APPLICABLE, "{}", query.name());
@@ -688,14 +813,14 @@ mod tests {
             codes::NOT_APPLICABLE
         );
         // Beta and Gamma quantiles are the two v0.1 leaves out.
-        let beta = call(PrimOp::Beta, &[Value::Float(2.0), Value::Float(3.0)]).expect("valid");
+        let beta = call(PrimOp::Beta, &[fl(2.0), fl(3.0)]).expect("valid");
         assert_eq!(
-            code(PrimOp::Quantile, &[beta, Value::Float(0.5)]),
+            code(PrimOp::Quantile, &[beta, fl(0.5)]),
             codes::NOT_APPLICABLE
         );
         // A probability outside [0, 1] is a bad argument, not an inapplicable one.
         assert_eq!(
-            code(PrimOp::Quantile, &[normal, Value::Float(1.5)]),
+            code(PrimOp::Quantile, &[normal, fl(1.5)]),
             codes::BAD_PARAMETER
         );
     }
@@ -705,11 +830,17 @@ mod tests {
     fn applicable_queries_answer() {
         let die = call(PrimOp::UniformInt, &[Value::Int(1), Value::Int(6)]).expect("valid");
         match call(PrimOp::Mean, std::slice::from_ref(&die)).expect("mean") {
-            Value::Float(x) => assert!((x - 3.5).abs() < 1e-12, "mean = {x}"),
+            Value::Float(x) => {
+                let x = x.get();
+                assert!((x - 3.5).abs() < 1e-12, "mean = {x}")
+            }
             other => panic!("expected a Float, got {}", other.kind_name()),
         }
-        match call(PrimOp::Quantile, &[die.clone(), Value::Float(0.5)]).expect("quantile") {
-            Value::Float(x) => assert!((x - 3.0).abs() < 1e-12, "median = {x}"),
+        match call(PrimOp::Quantile, &[die.clone(), fl(0.5)]).expect("quantile") {
+            Value::Float(x) => {
+                let x = x.get();
+                assert!((x - 3.0).abs() < 1e-12, "median = {x}")
+            }
             other => panic!("expected a Float, got {}", other.kind_name()),
         }
         // `table` of a finite support is a list of value–probability pairs.
@@ -720,7 +851,7 @@ mod tests {
                     .iter()
                     .map(|item| match item {
                         Value::Tuple(fields) => match fields[1] {
-                            Value::Float(p) => p,
+                            Value::Float(p) => p.get(),
                             _ => panic!("the second field is a probability"),
                         },
                         _ => panic!("pairs"),
diff --git a/crates/kestrel-machine/src/value.rs b/crates/kestrel-machine/src/value.rs
index 92154809816cfb203efa116c0e42e2f4266009cc..9a0df5b444148eb955808dec87fffb4656cf1449 100644
--- a/crates/kestrel-machine/src/value.rs
+++ b/crates/kestrel-machine/src/value.rs
@@ -10,15 +10,81 @@ use std::rc::Rc;
 use kestrel_core::ir::{GlobalId, Lam, PrimOp, Program, Tag};
 
 use crate::dist::{Dist, print_dist};
+use crate::error::Undefined;
 use crate::list::List;
 
 pub type Env<'p> = List<Value<'p>>;
+
+/// The number a `Float` value holds: any `f64` except `NaN` (stage 2 spec § 3.2).
+///
+/// `NaN` does not exist in Kestrel, and this type is where that is held: its only
+/// constructors refuse `NaN`, so every place that puts a number into a [`Value`] has
+/// to decide what a refusal means there — the compiler does not let a new path forget.
+/// Infinities are ordinary values. Numbers *inside* the machine's functions stay plain
+/// `f64`; only what becomes a program value passes through here.
+///
+/// Without `NaN`, `==` on the number is reflexive and the order is total, so `Eq` and
+/// `Ord` hold. Both treat `-0.0` and `0.0` as the same number, as the language does
+/// (§ 3.1 p. 5, § 3.4); the sign survives in the bits and in printing.
+#[derive(Clone, Copy)]
+pub struct NotNan(f64);
+
+impl NotNan {
+    /// `None` for `NaN`, the number otherwise.
+    pub fn new(x: f64) -> Option<NotNan> {
+        if x.is_nan() { None } else { Some(NotNan(x)) }
+    }
+
+    /// The number, or K0514 with the message `what` builds — called only on refusal,
+    /// so a message that formats arguments costs nothing on the ordinary path.
+    pub fn or_undefined(x: f64, what: impl FnOnce() -> String) -> Result<NotNan, Undefined> {
+        NotNan::new(x).ok_or_else(|| Undefined(what()))
+    }
+
+    pub fn get(self) -> f64 {
+        self.0
+    }
+}
+
+impl PartialEq for NotNan {
+    fn eq(&self, other: &NotNan) -> bool {
+        self.0 == other.0
+    }
+}
+
+impl Eq for NotNan {}
+
+impl PartialOrd for NotNan {
+    fn partial_cmp(&self, other: &NotNan) -> Option<Ordering> {
+        Some(self.cmp(other))
+    }
+}
+
+impl Ord for NotNan {
+    fn cmp(&self, other: &NotNan) -> Ordering {
+        // Neither side is `NaN`, so exactly one of the three holds; the zeros fall to
+        // `Equal`, unlike `total_cmp`.
+        if self.0 < other.0 {
+            Ordering::Less
+        } else if self.0 > other.0 {
+            Ordering::Greater
+        } else {
+            Ordering::Equal
+        }
+    }
+}
+
+impl fmt::Debug for NotNan {
+    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
+        write!(f, "{:?}", self.0)
+    }
+}
 pub type ValueList<'p> = List<Value<'p>>;
 
 #[derive(Clone)]
 pub enum Value<'p> {
     Int(i64),
-    Float(f64),
+    Float(NotNan),
     Bool(bool),
     Str(Rc<str>),
     Unit,
@@ -53,6 +119,11 @@ impl<'p> Value<'p> {
         Value::Str(Rc::from(s.as_ref()))
     }
 
+    /// A `Float` value, or K0514 with the message `what` builds when `x` is `NaN`.
+    pub fn float(x: f64, what: impl FnOnce() -> String) -> Result<Value<'p>, Undefined> {
+        NotNan::or_undefined(x, what).map(Value::Float)
+    }
+
     /// The name used when a value is reported in a diagnostic.
     pub fn kind_name(&self) -> &'static str {
         match self {
@@ -175,7 +246,8 @@ pub fn compare_values(a: &Value<'_>, b: &Value<'_>) -> Option<Ordering> {
         (Value::Unit, Value::Unit) => Ordering::Equal,
         (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
         (Value::Int(x), Value::Int(y)) => x.cmp(y),
-        (Value::Float(x), Value::Float(y)) => x.total_cmp(y),
+        // Consistent with `==`: the zeros are one value (§ 3.4).
+        (Value::Float(x), Value::Float(y)) => x.cmp(y),
         (Value::Str(x), Value::Str(y)) => x.as_ref().cmp(y.as_ref()),
         (Value::Tuple(x), Value::Tuple(y)) => return compare_slices(x, y),
         (Value::List(x), Value::List(y)) => {
@@ -193,6 +265,31 @@ pub fn compare_values(a: &Value<'_>, b: &Value<'_>) -> Option<Ordering> {
     })
 }
 
+/// The value with every `-0.0` inside it replaced by `0.0`: the representative a
+/// canonical table keeps when the zeros merge into one row (§ 3.4). A value without a
+/// negative zero comes back as a clone, sharing everything.
+pub fn canonical<'p>(v: &Value<'p>) -> Value<'p> {
+    if !has_negative_zero(v) {
+        return v.clone();
+    }
+    match v {
+        Value::Float(_) => Value::Float(NotNan(0.0)),
+        Value::Tuple(xs) => Value::Tuple(xs.iter().map(canonical).collect()),
+        Value::Ctor(tag, xs) => Value::Ctor(*tag, xs.iter().map(canonical).collect()),
+        Value::List(xs) => Value::List(xs.iter().map(canonical).collect()),
+        _ => unreachable!("only numbers and containers hold a negative zero"),
+    }
+}
+
+fn has_negative_zero(v: &Value<'_>) -> bool {
+    match v {
+        Value::Float(x) => x.0 == 0.0 && x.0.is_sign_negative(),
+        Value::Tuple(xs) | Value::Ctor(_, xs) => xs.iter().any(has_negative_zero),
+        Value::List(xs) => xs.iter().any(has_negative_zero),
+        _ => false,
+    }
+}
+
 fn compare_slices(xs: &[Value<'_>], ys: &[Value<'_>]) -> Option<Ordering> {
     let xs: Vec<&Value<'_>> = xs.iter().collect();
     let ys: Vec<&Value<'_>> = ys.iter().collect();
@@ -263,13 +360,17 @@ fn slices_equal(xs: &[Value<'_>], ys: &[Value<'_>]) -> Option<bool> {
 }
 
 /// The printed form used by `print`, `to_string` and the golden files.
-pub fn print_value(v: &Value<'_>, p: &Program) -> String {
+///
+/// Printing a distribution computes its statistics — a mean, quantiles, an ESS — and
+/// one of those may have no answer (K0514, § 3.2). A value without a distribution
+/// inside always prints.
+pub fn print_value(v: &Value<'_>, p: &Program) -> Result<String, Undefined> {
     let mut out = String::new();
-    write_value(v, p, &mut out);
-    out
+    write_value(v, p, &mut out)?;
+    Ok(out)
 }
 
-fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
+fn write_value(v: &Value<'_>, p: &Program, out: &mut String) -> Result<(), Undefined> {
     match v {
         Value::Int(n) => out.push_str(&n.to_string()),
         Value::Float(x) => out.push_str(&format!("{x:?}")),
@@ -278,12 +379,12 @@ fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
         Value::Unit => out.push_str("()"),
         Value::Tuple(items) => {
             out.push('(');
-            write_all(items.iter(), p, out);
+            write_all(items.iter(), p, out)?;
             out.push(')');
         }
         Value::List(items) => {
             out.push('[');
-            write_all(items.iter(), p, out);
+            write_all(items.iter(), p, out)?;
             out.push(']');
         }
         Value::Ctor(tag, fields) => {
@@ -297,12 +398,12 @@ fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
                     }
                     out.push_str(field);
                     out.push_str(": ");
-                    write_value(&fields[i], p, out);
+                    write_value(&fields[i], p, out)?;
                 }
                 out.push_str(" }");
             } else if !fields.is_empty() {
                 out.push('(');
-                write_all(fields.iter(), p, out);
+                write_all(fields.iter(), p, out)?;
                 out.push(')');
             }
         }
@@ -310,21 +411,23 @@ fn write_value(v: &Value<'_>, p: &Program, out: &mut String) {
         Value::Model(_) => out.push_str("<модель>"),
         // A distribution is what the user wants to look at, so it prints in full
         // (plan-4 spec § 7) rather than as a placeholder.
-        Value::Dist(d) => out.push_str(print_dist(d, p).trim_end()),
+        Value::Dist(d) => out.push_str(print_dist(d, p)?.trim_end()),
     }
+    Ok(())
 }
 
 fn write_all<'a, 'p: 'a>(
     items: impl Iterator<Item = &'a Value<'p>>,
     p: &Program,
     out: &mut String,
-) {
+) -> Result<(), Undefined> {
     for (i, item) in items.enumerate() {
         if i > 0 {
             out.push_str(", ");
         }
-        write_value(item, p, out);
+        write_value(item, p, out)?;
     }
+    Ok(())
 }
 
 #[cfg(test)]
@@ -334,6 +437,82 @@ mod tests {
     use kestrel_core::ir::{Atom, Expr};
     use kestrel_syntax::ast::Lit;
 
+    fn fl(x: f64) -> Value<'static> {
+        Value::Float(NotNan::new(x).expect("not NaN"))
+    }
+
+    /// The only way into a `Float` value refuses `NaN` and nothing else.
+    #[test]
+    fn not_nan_refuses_nan_and_keeps_every_other_number() {
+        assert!(NotNan::new(f64::NAN).is_none());
+        assert!(NotNan::new(-f64::NAN).is_none());
+        for x in [
+            0.0,
+            -0.0,
+            1.5,
+            -1.5,
+            f64::INFINITY,
+            f64::NEG_INFINITY,
+            f64::MIN_POSITIVE,
+            5e-324,
+        ] {
+            let n = NotNan::new(x).expect("not NaN");
+            assert_eq!(n.get().to_bits(), x.to_bits(), "{x}: the bits survive");
+        }
+        let refused = NotNan::or_undefined(f64::NAN, || "`0.0 / 0.0` не определено".to_string())
+            .expect_err("NaN");
+        assert_eq!(refused.0, "`0.0 / 0.0` не определено");
+        assert_eq!(
+            NotNan::or_undefined(2.0, || unreachable!("built only on refusal")).map(NotNan::get),
+            Ok(2.0)
+        );
+        assert!(Value::float(f64::NAN, String::new).is_err());
+    }
+
+    /// Equality is reflexive, the zeros are one number in `==` and in the order, and
+    /// infinities sit at the ends — the order a canonical table relies on.
+    #[test]
+    fn not_nan_equality_and_order_agree() {
+        let n = |x: f64| NotNan::new(x).unwrap();
+        for x in [0.0, -0.0, 1.0, f64::INFINITY, f64::NEG_INFINITY] {
+            assert!(n(x) == n(x), "{x} == {x}");
+            assert_eq!(n(x).cmp(&n(x)), Ordering::Equal);
+        }
+        assert!(n(-0.0) == n(0.0));
+        assert_eq!(n(-0.0).cmp(&n(0.0)), Ordering::Equal);
+        assert_eq!(n(0.0).partial_cmp(&n(-0.0)), Some(Ordering::Equal));
+        assert_eq!(n(1.0).cmp(&n(2.0)), Ordering::Less);
+        assert_eq!(n(2.0).cmp(&n(1.0)), Ordering::Greater);
+        assert_eq!(n(f64::NEG_INFINITY).cmp(&n(-1e308)), Ordering::Less);
+        assert_eq!(n(f64::INFINITY).cmp(&n(1e308)), Ordering::Greater);
+        assert_eq!(format!("{:?}", n(-0.0)), "-0.0");
+        assert_eq!(compare_values(&fl(-0.0), &fl(0.0)), Some(Ordering::Equal));
+        assert_eq!(values_equal(&fl(-0.0), &fl(0.0)), Some(true));
+    }
+
+    /// `canonical` turns every negative zero into `0.0`, however deep, and leaves
+    /// everything else as it was.
+    #[test]
+    fn canonical_replaces_negative_zeros_only() {
+        let p = Program {
+            enums: vec![],
+            globals: vec![],
+            main: Expr::Ret(Atom::Lit(Lit::Unit)),
+        };
+        let nested = Value::Tuple(Rc::from(vec![
+            fl(-0.0),
+            Value::List(ValueList::new().push(fl(-0.0)).push(fl(-1.0))),
+            Value::Int(0),
+        ]));
+        assert_eq!(
+            print_value(&canonical(&nested), &p).unwrap(),
+            "(0.0, [-1.0, 0.0], 0)"
+        );
+        assert_eq!(print_value(&canonical(&fl(-0.0)), &p).unwrap(), "0.0");
+        assert_eq!(print_value(&canonical(&fl(-2.0)), &p).unwrap(), "-2.0");
+        assert_eq!(print_value(&canonical(&fl(0.0)), &p).unwrap(), "0.0");
+    }
+
     /// One value of every `Value` variant — plus a tuple, a constructor and a list
     /// each with and without a `Float`, and a shape nested two levels deep — matched
     /// against what `contains_float` should say, written by hand from what the
@@ -357,7 +536,7 @@ mod tests {
         };
         let cases: [(&str, Value<'_>, bool); 18] = [
             ("Int", Value::Int(1), false),
-            ("Float", Value::Float(1.0), true),
+            ("Float", fl(1.0), true),
             ("Bool", Value::Bool(true), false),
             ("Str", Value::str("s"), false),
             ("Unit", Value::Unit, false),
@@ -368,7 +547,7 @@ mod tests {
             ),
             (
                 "Tuple с Float",
-                Value::Tuple(Rc::from(vec![Value::Int(1), Value::Float(2.0)])),
+                Value::Tuple(Rc::from(vec![Value::Int(1), fl(2.0)])),
                 true,
             ),
             (
@@ -378,7 +557,7 @@ mod tests {
             ),
             (
                 "Ctor с Float",
-                Value::Ctor(tag, Rc::from(vec![Value::Float(1.0)])),
+                Value::Ctor(tag, Rc::from(vec![fl(1.0)])),
                 true,
             ),
             (
@@ -388,7 +567,7 @@ mod tests {
             ),
             (
                 "List с Float",
-                Value::List(ValueList::new().push(Value::Float(3.0))),
+                Value::List(ValueList::new().push(fl(3.0))),
                 true,
             ),
             (
@@ -400,9 +579,7 @@ mod tests {
             ),
             (
                 "Tuple(List) с Float, два уровня",
-                Value::Tuple(Rc::from(vec![Value::List(
-                    ValueList::new().push(Value::Float(1.0)),
-                )])),
+                Value::Tuple(Rc::from(vec![Value::List(ValueList::new().push(fl(1.0)))])),
                 true,
             ),
             (
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "feat: keep NaN out of Float values and report undefined results as K0514"
```

### Task 3: Внутренний `NaN` плотностей, весов и цепочек — `K0514` там, где возник

Спецификация § 3.3. `Builtin::log_prob`/`Dist::log_prob` возвращают `Result<f64, Undefined>` (отказать могут `Beta` и `Gamma` при крайних параметрах); формула без проверки остаётся приватной `log_density` для дискретного кода, где `NaN` невозможен. `error::Fault { code, message }` заменяет повсеместное превращение ошибок построения результата в `K0503` (`driver.rs`, `mh.rs`, `smc.rs`): `NaN`-вес — `K0514`, `+inf` и пустая таблица — `K0506`, несравнимые — `K0503`, нет массы — `K0512`. `num::logsumexp` распространяет `NaN`; сложение лог-весов в `run_once` и `Enumerate` проверяется; `Trace::log_gamma` fallible, чтобы MH не перезапускал `NaN`-трассу до `K0512`; принятие MH — чистая `log_acceptance`, перевзвешивание SMC — чистая `reweigh`. ESS цепочки MH проверяется сразу при вычислении, отказ — `K0514` на `infer` (решение: точка возникновения; цена — цепочка с бесконечностью роняет `infer`, даже если программа спрашивает только `.mean`). `Forward` не считает плотность наблюдения, поэтому `K0514` не даёт.

**Files:**
- Code: `crates/kestrel-infer/src/driver.rs`
- Code: `crates/kestrel-infer/src/mh.rs`
- Code: `crates/kestrel-infer/src/smc.rs`
- Code: `crates/kestrel-infer/src/trace.rs`
- Code: `crates/kestrel-machine/src/dist.rs`
- Code: `crates/kestrel-machine/src/error.rs`
- Code: `crates/kestrel-machine/src/num.rs`
- Code: `crates/kestrel-machine/src/prim.rs`
- Test: `crates/kestrel-infer/tests/conformance/numbers.rs`
- Test: `crates/kestrel-infer/tests/conformance/points.rs`

**Interfaces:**
- Consumes: `Undefined`, `NotNan`, `Dist::defined` (задача 2).
- Produces: `Builtin::log_prob`/`Dist::log_prob -> Result<f64, Undefined>`; `kestrel_machine::error::Fault { code, message }` с `.at(span)` и `From<Undefined>`; `Dist::{exact, empirical, chain} -> Result<_, Fault>`; `num::{defined, add_log_weights}`; `Trace::log_gamma() -> Result<…>`.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-infer/tests/conformance/numbers.rs b/crates/kestrel-infer/tests/conformance/numbers.rs
index b96d61dc9dcb19d8911572c450a5c0bb3653e494..071352258c830351c0d6caa5f17bcbae27f67aff 100644
--- a/crates/kestrel-infer/tests/conformance/numbers.rs
+++ b/crates/kestrel-infer/tests/conformance/numbers.rs
@@ -294,6 +294,25 @@ const CELLS: &[Cell] = &[
         "Categorical([(inf, 0.5), (-inf, 0.5)])",
         Prints("Categorical([(-inf, 0.5), (inf, 0.5)])"),
     ),
+    // --- плотность при крайних параметрах: § 3.3 --------------------------------------
+    c(
+        "log_prob",
+        "Beta(MAX, MAX) — inf - inf в формуле",
+        "Beta(1.7976931348623157e308, 1.7976931348623157e308).log_prob(0.5)",
+        Fails(
+            UNDEFINED,
+            "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5",
+        ),
+    ),
+    c(
+        "prob",
+        "Gamma(MAX, MAX) — inf - inf в формуле",
+        "Gamma(1.7976931348623157e308, 1.7976931348623157e308).prob(1.0)",
+        Fails(
+            UNDEFINED,
+            "`Gamma(1.7976931348623157e308, 1.7976931348623157e308)` в 1.0",
+        ),
+    ),
     c(
         "table",
         "-0.0 и 0.0 — одна строка 0.0",
@@ -456,3 +475,65 @@ fn samplers_summaries_and_inference_tables_have_no_nan() {
     }
     assert!(wrong.is_empty(), "{}", wrong.join("\n"));
 }
+
+/// Внутренние числа машины и стратегий (§ 3.3): `NaN`, возникший не в значении
+/// программы, — `K0514` там, где он возник, а не другой диагноз. `observe` на
+/// `Beta(MAX, MAX)` раньше давал вес `NaN`, который `logsumexp` читал как `-inf`, и
+/// `Importance(1)` отвечал «нулевое правдоподобие» (`K0512`); `ESS` цепочки `MH` над
+/// `inf` был `NaN`.
+///
+/// Нормировка весов, `log Z`, вероятность принятия `MH` и перевыборка `SMC` из программы
+/// `NaN` не получают: веса складываются из плотностей, а плотности `inf` ни одно
+/// распределение не возвращает. Их охраны проверены тестами уровня Rust в `num.rs`,
+/// `dist.rs`, `mh.rs` и `smc.rs` (§ 3.6).
+#[test]
+fn internal_numbers_are_undefined_where_they_arise() {
+    let observed = |strategy: &str| {
+        format!(
+            "model m() -> Float {{\n    \
+             observe(Beta(1.7976931348623157e308, 1.7976931348623157e308), 0.5)\n    \
+             1.0\n}}\n\
+             print(infer({strategy}, m()).mean)\n"
+        )
+    };
+    let beta = "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5";
+    let mut cases: Vec<(String, String, Expect)> =
+        ["Importance(1)", "Enumerate", "SMC(3)", "MH(3, 0)"]
+            .iter()
+            .map(|s| {
+                (
+                    format!("observe на Beta(MAX, MAX) под {s}"),
+                    observed(s),
+                    Fails(UNDEFINED, beta),
+                )
+            })
+            .collect();
+    cases.extend([
+        (
+            "Forward не считает плотность наблюдения и не падает на ней".to_string(),
+            observed("Forward(1)"),
+            Prints("1.0"),
+        ),
+        (
+            "ESS цепочки MH над константой inf".to_string(),
+            "model m() -> Float {\n    1.0 / 0.0\n}\nprint(infer(MH(20, 0), m()).ess)\n"
+                .to_string(),
+            Fails(UNDEFINED, "ESS цепочки `MH` не определено"),
+        ),
+        (
+            "ESS цепочки MH, где inf встречается не всегда".to_string(),
+            "model m() -> Float {\n    if sample(Bernoulli(0.5)) { 1.0 / 0.0 } else { 1.0 }\n}\n\
+             print(infer(MH(50, 0), m()).ess)\n"
+                .to_string(),
+            Fails(UNDEFINED, "ESS цепочки `MH` не определено"),
+        ),
+    ]);
+    let mut wrong = Vec::new();
+    for (class, src, expect) in &cases {
+        let got = crate::support::run(src);
+        if let Some(what) = judge(expect, &got) {
+            wrong.push(format!("{class}: {what}"));
+        }
+    }
+    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
+}
diff --git a/crates/kestrel-infer/tests/conformance/points.rs b/crates/kestrel-infer/tests/conformance/points.rs
index 4a7b5046c5d7e1ebe104d0d379ec6aa8a9d43646..27e7e12e6560ceb10ce3b6803ac4dab9a192b713 100644
--- a/crates/kestrel-infer/tests/conformance/points.rs
+++ b/crates/kestrel-infer/tests/conformance/points.rs
@@ -414,7 +414,7 @@ fn the_quantile_of_the_middle_of_a_step_is_that_step() {
             } else {
                 Value::Int(k)
             };
-            cumulative += dist.log_prob(&point).exp();
+            cumulative += dist.log_prob(&point).unwrap().exp();
             // Ступень нулевой ширины (вероятность ноль) серединой не проверяется: у неё
             // нет середины, и обобщённая обратная её пропускает.
             if cumulative - previous <= 0.0 {
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-infer --test conformance`
Expected: FAIL — `conformance` не компилируется: `points.rs` вызывает `.unwrap()` у `log_prob`, который ещё возвращает `f64`.

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-infer/src/driver.rs b/crates/kestrel-infer/src/driver.rs
index b4fb4363300b9cf4798f8a8b2bb3e946bd677172..1208a3a095491832ceb0e1b41df2cb5b9978a394 100644
--- a/crates/kestrel-infer/src/driver.rs
+++ b/crates/kestrel-infer/src/driver.rs
@@ -10,7 +10,7 @@ use std::io::Write;
 use std::rc::Rc;
 
 use kestrel_core::ir::Program;
-use kestrel_machine::num::{logmeanexp, logsumexp};
+use kestrel_machine::num::{add_log_weights, logmeanexp, logsumexp};
 use kestrel_machine::value::ModelValue;
 use kestrel_machine::{Addr, Dist, Machine, RuntimeError, Step, Value, codes, run};
 use kestrel_syntax::Span;
@@ -158,9 +158,11 @@ impl<'p> Driver<'p, '_, '_> {
         } else {
             points.into_iter().map(|(v, _)| (v, 0.0)).collect()
         };
+        // A refusal keeps its own code: values that cannot be compared are K0503, an
+        // undefined weight K0514 (stage 2 spec § 3.3).
         Dist::empirical(points, log_z)
             .map(Rc::new)
-            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
+            .map_err(|fault| fault.at(span))
     }
 
     /// One execution of a model, and the only place a `sample` gets its value.
@@ -206,7 +208,7 @@ impl<'p> Driver<'p, '_, '_> {
                         },
                     };
                     if let Some(t) = trace.as_deref_mut() {
-                        let log_p = d.log_prob(&value);
+                        let log_p = d.log_prob(&value).map_err(|e| e.at(span))?;
                         // Two clones of a reused value — one for the trace, one for
                         // the machine, which needs ownership. Deliberately left: a
                         // `Value` clone is an `Rc` bump for anything compound and a
@@ -224,16 +226,19 @@ impl<'p> Driver<'p, '_, '_> {
                     // cannot be interpreted by *any* strategy, so every strategy says the
                     // same thing. `Forward` would otherwise ignore the question and
                     // answer as though the observation were not there.
-                    let log_p = d.observe_log_prob(&value).map_err(|m| {
-                        RuntimeError::new(codes::OBSERVE_EMPIRICAL_CONTINUOUS, m, k.span())
-                    })?;
+                    let span = k.span();
+                    d.observable(&value).map_err(|f| f.at(span))?;
                     // `Forward` ignores observations, so it does not pay for a
-                    // density it will never look at — but it does pay for the check
-                    // above, which costs a walk of one value.
+                    // density it will never look at — nor fail on one with no value —
+                    // but it does pay for the check above, which costs a walk of one
+                    // value.
                     if !run_as.barrier && !run_as.weighted {
                         machine = k.resume(Value::Unit);
                         continue;
                     }
+                    // A density with no value is K0514 here, at the `observe` — not a
+                    // weight that would later read as zero likelihood (§ 3.3).
+                    let log_p = d.log_prob(&value).map_err(|e| e.at(span))?;
                     if run_as.barrier {
                         return Ok(Halt::Barrier {
                             log_alpha: log_p,
@@ -241,7 +246,8 @@ impl<'p> Driver<'p, '_, '_> {
                             fuel,
                         });
                     }
-                    log_w += log_p;
+                    log_w =
+                        add_log_weights(log_w, log_p, "вес выполнения").map_err(|e| e.at(span))?;
                     if let Some(t) = trace.as_deref_mut() {
                         t.weigh(log_p);
                     }
@@ -256,7 +262,8 @@ impl<'p> Driver<'p, '_, '_> {
                         });
                     }
                     if run_as.weighted {
-                        log_w += w;
+                        log_w = add_log_weights(log_w, w, "вес выполнения")
+                            .map_err(|e| e.at(k.span()))?;
                         if let Some(t) = trace.as_deref_mut() {
                             t.weigh(w);
                         }
@@ -379,22 +386,29 @@ impl<'p> Driver<'p, '_, '_> {
                             pruned += 1;
                             continue;
                         }
-                        stack.push((k.clone().resume(value), log_w + log_p, fuel));
+                        let log_w = add_log_weights(log_w, log_p, "вес пути `Enumerate`")
+                            .map_err(|e| e.at(k.span()))?;
+                        stack.push((k.clone().resume(value), log_w, fuel));
                     }
                 }
                 Step::Observe { dist, value, k, .. } => {
-                    let log_p = dist_of(&dist).observe_log_prob(&value).map_err(|m| {
-                        RuntimeError::new(codes::OBSERVE_EMPIRICAL_CONTINUOUS, m, k.span())
-                    })?;
+                    let span = k.span();
+                    let log_p = dist_of(&dist)
+                        .observe_log_prob(&value)
+                        .map_err(|f| f.at(span))?;
                     if log_p > f64::NEG_INFINITY {
-                        stack.push((k.resume(Value::Unit), log_w + log_p, fuel));
+                        let log_w = add_log_weights(log_w, log_p, "вес пути `Enumerate`")
+                            .map_err(|e| e.at(span))?;
+                        stack.push((k.resume(Value::Unit), log_w, fuel));
                     } else {
                         pruned += 1;
                     }
                 }
                 Step::Factor { log_w: w, k } => {
                     if w > f64::NEG_INFINITY {
-                        stack.push((k.resume(Value::Unit), log_w + w, fuel));
+                        let log_w = add_log_weights(log_w, w, "вес пути `Enumerate`")
+                            .map_err(|e| e.at(k.span()))?;
+                        stack.push((k.resume(Value::Unit), log_w, fuel));
                     } else {
                         pruned += 1;
                     }
@@ -422,7 +436,7 @@ impl<'p> Driver<'p, '_, '_> {
         }
         Dist::exact(done)
             .map(Rc::new)
-            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
+            .map_err(|fault| fault.at(span))
     }
 
     /// A nested `infer`: its own deterministic seed from this context and the
diff --git a/crates/kestrel-infer/src/mh.rs b/crates/kestrel-infer/src/mh.rs
index 6aa803c0189a988479ce265e700a4b97c4dda74b..aebb58afb4c8af243f528a59605d119ef80612da 100644
--- a/crates/kestrel-infer/src/mh.rs
+++ b/crates/kestrel-infer/src/mh.rs
@@ -10,7 +10,8 @@
 
 use std::rc::Rc;
 
-use kestrel_machine::num::chain_ess;
+use kestrel_machine::error::Undefined;
+use kestrel_machine::num::{chain_ess, defined};
 use kestrel_machine::value::{ModelValue, compare_values, values_equal};
 use kestrel_machine::{Addr, Dist, RuntimeError, Value, codes};
 use kestrel_syntax::Span;
@@ -41,7 +42,9 @@ impl<'p> Driver<'p, '_, '_> {
         let (mut state, mut trace) = self.start(model, &mut rng, &seed, depth, span)?;
         let mut points: Vec<(Value<'p>, f64)> = Vec::with_capacity(n);
         for step in 0..burn + n {
-            if let Some((value, accepted)) = self.propose(model, &mut rng, &seed, depth, &trace)? {
+            if let Some((value, accepted)) =
+                self.propose(model, &mut rng, &seed, depth, &trace, span)?
+            {
                 state = value;
                 trace = accepted;
             }
@@ -51,10 +54,18 @@ impl<'p> Driver<'p, '_, '_> {
         }
         // Equal weights, and an effective sample size that says what the chain is
         // worth rather than how many points it holds (§ 4.4).
-        let ess = chain_ess_of(&points);
+        // The autocorrelation of a chain that holds an infinity is `inf - inf`: K0514
+        // here, where it arises, rather than a `NaN` kept inside the result (stage 2
+        // spec § 3.3).
+        let ess = defined(chain_ess_of(&points), || {
+            "ESS цепочки `MH` не определено: автокорреляция её значений не вычисляется \
+             (среди них бесконечность или числа на грани переполнения)"
+                .to_string()
+        })
+        .map_err(|e| e.at(span))?;
         Dist::chain(points, ess)
             .map(Rc::new)
-            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
+            .map_err(|fault| fault.at(span))
     }
 
     /// The first state: run with fresh values until the weight is finite.
@@ -89,7 +100,7 @@ impl<'p> Driver<'p, '_, '_> {
             let Halt::Done { value, .. } = halt else {
                 unreachable!("no barrier was asked for")
             };
-            if trace.log_gamma() > f64::NEG_INFINITY {
+            if trace.log_gamma().map_err(|e| e.at(span))? > f64::NEG_INFINITY {
                 return Ok((value, trace));
             }
         }
@@ -111,6 +122,7 @@ impl<'p> Driver<'p, '_, '_> {
         seed: &[u8; 32],
         depth: u32,
         trace: &Trace<'p>,
+        span: Span,
     ) -> Result<Option<(Value<'p>, Trace<'p>)>, RuntimeError> {
         // A trace with no choices has nothing to resample: the chain stands still
         // on a deterministic answer, which is the right answer.
@@ -151,7 +163,8 @@ impl<'p> Driver<'p, '_, '_> {
             proposed.contains(&site),
             "the resampled address disappeared from the proposal: {site}"
         );
-        if proposed.log_gamma() == f64::NEG_INFINITY {
+        let proposed_gamma = proposed.log_gamma().map_err(|e| e.at(span))?;
+        if proposed_gamma == f64::NEG_INFINITY {
             return Ok(None);
         }
         // `fresh` are the addresses the proposal drew; `stale` are the ones the
@@ -165,12 +178,41 @@ impl<'p> Driver<'p, '_, '_> {
             .collect();
         let log_q_fwd = -libm::log(trace.len() as f64) + proposed.log_density_at(proposed.fresh());
         let log_q_rev = -libm::log(proposed.len() as f64) + trace.log_density_at(&stale);
-        let log_alpha = proposed.log_gamma() - trace.log_gamma() + log_q_rev - log_q_fwd;
+        let current_gamma = trace.log_gamma().map_err(|e| e.at(span))?;
+        let log_alpha = log_acceptance(proposed_gamma, current_gamma, log_q_rev, log_q_fwd)
+            .map_err(|e| e.at(span))?;
         let accept = log_alpha >= 0.0 || libm::log(unit(rng)) < log_alpha;
         Ok(accept.then_some((value, proposed)))
     }
 }
 
+/// The log acceptance ratio `log γ(x') − log γ(x) + log q_rev − log q_fwd`, or K0514
+/// when it has no value.
+///
+/// Every comparison with a `NaN` is false, so an undefined ratio would reject the
+/// proposal without a word, and the chain would quietly stand where the arithmetic
+/// failed (stage 2 spec § 2, § 3.3). From a program the terms are finite — the
+/// current trace has a finite weight, a proposal of weight `-inf` never gets here —
+/// so the guard answers for densities of `inf`, which no distribution is known to
+/// return; the tests below reach it directly.
+fn log_acceptance(
+    proposed_gamma: f64,
+    current_gamma: f64,
+    log_q_rev: f64,
+    log_q_fwd: f64,
+) -> Result<f64, Undefined> {
+    defined(
+        proposed_gamma - current_gamma + log_q_rev - log_q_fwd,
+        || {
+            format!(
+                "вероятность принятия `MH` не определена: \
+                 log γ' = {proposed_gamma:?}, log γ = {current_gamma:?}, \
+                 log q_rev = {log_q_rev:?}, log q_fwd = {log_q_fwd:?}"
+            )
+        },
+    )
+}
+
 /// The chain's effective sample size (§ 4.4).
 ///
 /// Numeric states are measured directly. For anything else there is no
@@ -265,6 +307,50 @@ mod tests {
         values.into_iter().map(|v| (v, log_w)).collect()
     }
 
+    /// The acceptance ratio is the arithmetic of § 7.1, and an undefined one is K0514
+    /// naming every term — never a `NaN` that rejects the proposal because every
+    /// comparison with it is false (stage 2 spec § 3.3). Programs cannot reach the
+    /// refusal: it needs a density of `inf`.
+    #[test]
+    fn an_undefined_acceptance_ratio_is_refused() {
+        assert_eq!(log_acceptance(-1.0, -3.0, -0.5, -2.0), Ok(3.5));
+        assert_eq!(
+            log_acceptance(f64::NEG_INFINITY, -3.0, 0.0, 0.0),
+            Ok(f64::NEG_INFINITY)
+        );
+        assert_eq!(
+            log_acceptance(f64::INFINITY, f64::INFINITY, 0.0, 0.0),
+            Err(Undefined(
+                "вероятность принятия `MH` не определена: log γ' = inf, log γ = inf, \
+                 log q_rev = 0.0, log q_fwd = 0.0"
+                    .to_string()
+            ))
+        );
+        assert!(log_acceptance(0.0, 0.0, f64::INFINITY, f64::INFINITY).is_err());
+    }
+
+    /// The weight of a trace meets its prior and its likelihood: `inf` against `-inf`
+    /// is K0514, which `MH` would otherwise take for "not finite" and skip in silence.
+    #[test]
+    fn an_undefined_trace_weight_is_refused() {
+        let mut trace = Trace::new();
+        trace.record(Addr::root(), Value::Int(1), -1.5, true);
+        trace.weigh(-2.0);
+        assert_eq!(trace.log_gamma(), Ok(-3.5));
+        trace.weigh(f64::NEG_INFINITY);
+        assert_eq!(trace.log_gamma(), Ok(f64::NEG_INFINITY));
+
+        let mut torn = Trace::new();
+        torn.record(Addr::root(), Value::Int(1), f64::INFINITY, true);
+        torn.weigh(f64::NEG_INFINITY);
+        assert_eq!(
+            torn.log_gamma(),
+            Err(Undefined(
+                "вес трассы `MH`: `inf + -inf` не определено".to_string()
+            ))
+        );
+    }
+
     /// A chain of numbers is summarized by the numeric kernel, whatever kind of number
     /// it holds — and the chain has to be one where the two branches *disagree*.
     ///
diff --git a/crates/kestrel-infer/src/smc.rs b/crates/kestrel-infer/src/smc.rs
index f5dbb1aa7ff8e5de5b454a43ff7708388eb81abd..9f506c5e0fa87a2aa221b8d7bb1d0d59721486da 100644
--- a/crates/kestrel-infer/src/smc.rs
+++ b/crates/kestrel-infer/src/smc.rs
@@ -9,7 +9,8 @@
 
 use std::rc::Rc;
 
-use kestrel_machine::num::logsumexp;
+use kestrel_machine::error::Undefined;
+use kestrel_machine::num::{add_log_weights, defined, logsumexp};
 use kestrel_machine::value::ModelValue;
 use kestrel_machine::{Dist, Machine, RuntimeError, Value, codes};
 use kestrel_syntax::Span;
@@ -93,8 +94,7 @@ impl<'p> Driver<'p, '_, '_> {
                 }
             }
 
-            let combined: Vec<f64> = log_w.iter().zip(&log_alpha).map(|(w, a)| w + a).collect();
-            let total = logsumexp(&combined);
+            let total = reweigh(&mut log_w, &log_alpha).map_err(|e| e.at(span))?;
             if total == f64::NEG_INFINITY {
                 return Err(RuntimeError::new(
                     codes::ZERO_LIKELIHOOD,
@@ -109,10 +109,7 @@ impl<'p> Driver<'p, '_, '_> {
             // are normalized — which is why resampling below leaves it alone: the
             // contribution is already counted, and a running product of normalized
             // weights would count the old likelihoods again.
-            log_z += total;
-            for (w, c) in log_w.iter_mut().zip(&combined) {
-                *w = c - total;
-            }
+            log_z = add_log_weights(log_z, total, "evidence `SMC`").map_err(|e| e.at(span))?;
 
             // Systematic resampling, once the weights have collapsed onto too few
             // particles. One uniform for the whole operation, not `n`: cheaper, and
@@ -132,10 +129,39 @@ impl<'p> Driver<'p, '_, '_> {
             .collect();
         Dist::empirical(points, Some(log_z))
             .map(Rc::new)
-            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
+            .map_err(|fault| fault.at(span))
     }
 }
 
+/// One step of the weights: each particle's barrier weight `log_alpha` joins its
+/// normalized `log_w`, and the results are normalized again in place. Returns the
+/// step's total — its contribution to the evidence — which is `-inf` when every
+/// particle was rejected; the caller reports that as K0512, before anything reads
+/// the weights this leaves behind.
+///
+/// K0514 where a weight stops being a number: `-inf + inf` when a rejected particle
+/// meets a barrier of `inf`, `inf - inf` when the total is `inf`. Resampling and the
+/// evidence read only what passed here, so a `NaN` can reach neither (stage 2 spec
+/// § 3.3). No distribution is known to return a density of `inf`, so programs do not
+/// get here; the tests below do.
+fn reweigh(log_w: &mut [f64], log_alpha: &[f64]) -> Result<f64, Undefined> {
+    let combined = log_w
+        .iter()
+        .zip(log_alpha)
+        .map(|(w, a)| add_log_weights(*w, *a, "вес частицы `SMC`"))
+        .collect::<Result<Vec<f64>, Undefined>>()?;
+    let total = logsumexp(&combined);
+    if total == f64::NEG_INFINITY {
+        return Ok(total);
+    }
+    for (w, c) in log_w.iter_mut().zip(&combined) {
+        *w = defined(c - total, || {
+            format!("нормировка веса частицы `SMC` не определена: `{c:?} - {total:?}`")
+        })?;
+    }
+    Ok(total)
+}
+
 /// Systematic resampling: one uniform offset, then `n` equally spaced points
 /// through the cumulative weights. Copying a particle is two `Rc` clones for a
 /// running one and a value clone for a finished one.
@@ -216,6 +242,44 @@ fn unit(rng: &mut ChaCha20Rng) -> f64 {
 mod tests {
     use super::*;
 
+    /// One step of the weights: barrier weights join the normalized ones, which are
+    /// normalized again, and the total is the step's evidence. A weight that stops
+    /// being a number is K0514 at the step — resampling never sees it (stage 2 spec
+    /// § 3.3). Programs cannot reach the refusals: they need a density of `inf`.
+    #[test]
+    fn reweighing_normalizes_and_refuses_an_undefined_weight() {
+        let half = -2.0_f64.ln();
+        let mut log_w = vec![half, half];
+        let total = reweigh(&mut log_w, &[0.0, f64::NEG_INFINITY]).unwrap();
+        assert!((total - half).abs() < 1e-15, "total {total}");
+        assert_eq!(log_w[0], 0.0);
+        assert_eq!(log_w[1], f64::NEG_INFINITY);
+
+        // Everything rejected: the total says so and the caller reports K0512.
+        let mut log_w = vec![half, half];
+        let all = [f64::NEG_INFINITY, f64::NEG_INFINITY];
+        assert_eq!(reweigh(&mut log_w, &all), Ok(f64::NEG_INFINITY));
+
+        // A rejected particle meets a barrier of `inf`.
+        let mut log_w = vec![f64::NEG_INFINITY, 0.0];
+        assert_eq!(
+            reweigh(&mut log_w, &[f64::INFINITY, 0.0]),
+            Err(Undefined(
+                "вес частицы `SMC`: `-inf + inf` не определено".to_string()
+            ))
+        );
+
+        // A barrier of `inf` makes the total `inf`, and that particle's share is
+        // `inf - inf`.
+        let mut log_w = vec![half, half];
+        assert_eq!(
+            reweigh(&mut log_w, &[f64::INFINITY, 0.0]),
+            Err(Undefined(
+                "нормировка веса частицы `SMC` не определена: `inf - inf`".to_string()
+            ))
+        );
+    }
+
     /// The resampling decision, over every particle count from one to eight and three
     /// shapes of weight: equal, collapsed onto one particle, and split evenly between
     /// two. The domain is small enough to enumerate, so the test does not sample it.
diff --git a/crates/kestrel-infer/src/trace.rs b/crates/kestrel-infer/src/trace.rs
index f793f7697f1eb4d72c37642d64a9e735288235d2..1879b792f8e2ecc00cc90c3d344361f3fb9305bf 100644
--- a/crates/kestrel-infer/src/trace.rs
+++ b/crates/kestrel-infer/src/trace.rs
@@ -9,6 +9,8 @@
 
 use std::collections::HashMap;
 
+use kestrel_machine::error::Undefined;
+use kestrel_machine::num::add_log_weights;
 use kestrel_machine::{Addr, Value};
 
 /// One recorded choice.
@@ -85,8 +87,13 @@ impl<'p> Trace<'p> {
     /// `log γ(x)`: the prior of the choices times the likelihood of the
     /// observations. The two halves are kept apart because the acceptance ratio
     /// needs the prior alone for `q_fwd` and `q_rev`.
-    pub fn log_gamma(&self) -> f64 {
-        self.log_prior + self.log_like
+    ///
+    /// K0514 when the product has no value — a prior of `inf` against a likelihood
+    /// of `-inf`. Checked here, where both halves meet, because a `NaN` in either
+    /// sum reaches this point too: `MH` would otherwise read it as neither finite
+    /// nor `-inf` and quietly skip the trace (stage 2 spec § 3.3).
+    pub fn log_gamma(&self) -> Result<f64, Undefined> {
+        add_log_weights(self.log_prior, self.log_like, "вес трассы `MH`")
     }
 
     /// The density of the values `MH` drew in this execution, at the addresses
diff --git a/crates/kestrel-machine/src/dist.rs b/crates/kestrel-machine/src/dist.rs
index 5321d6715d578331034a981d3929723daa7ff5e5..0d096c9bf5741814692fe8c0fb6f0467b7afbdc5 100644
--- a/crates/kestrel-machine/src/dist.rs
+++ b/crates/kestrel-machine/src/dist.rs
@@ -6,9 +6,9 @@
 //! - **parameters are valid** — they are checked once, when the constructor runs.
 //!   Valid parameters do not make every computation defined, though: at extreme
 //!   ones a sampler or a statistic may have no admissible answer, and then it is
-//!   K0514 rather than a `NaN` (stage 2 spec § 3.3). So `sample` either gives a
-//!   value or [`Undefined`], and a statistic that becomes a program value passes
-//!   through [`Dist::defined`];
+//!   K0514 rather than a `NaN` (stage 2 spec § 3.3). So `sample` and `log_prob`
+//!   either give a number or [`Undefined`], and a statistic that becomes a program
+//!   value passes through [`Dist::defined`];
 //! - **weights are normalized** — `Exact` holds `log p` summing to one and
 //!   `Empirical` holds `log w` summing to one, with the evidence kept apart in
 //!   `log_z`, so every query reads the same numbers.
@@ -24,8 +24,8 @@ use rand_core::Rng;
 
 use kestrel_core::ir::Program;
 
-use crate::error::Undefined;
-use crate::num::{lgamma, logsumexp, norm_inv};
+use crate::error::{Fault, Undefined, codes};
+use crate::num::{defined, lgamma, logsumexp, norm_inv};
 use crate::value::{NotNan, Value, canonical, compare_values, print_value};
 
 /// The ten built-in distributions of § 4.9. Parameters are validated by the
@@ -862,9 +862,28 @@ fn ln_or_neg_inf(x: f64) -> f64 {
 }
 
 impl<'p> Builtin<'p> {
-    /// The log density (continuous) or log probability (discrete) of `v`.
+    /// The log density (continuous) or log probability (discrete) of `v`, or K0514
+    /// naming the distribution and the value when the formula has no answer there.
     /// A value outside the support — including `±∞` — gives `-inf` (§ 4.9).
-    pub fn log_prob(&self, v: &Value<'p>) -> f64 {
+    ///
+    /// Only `Beta` and `Gamma` can fail, and only at extreme parameters: their
+    /// formulas add `lgamma` terms that overflow to `inf` against a logarithmic term
+    /// that overflows to `-inf`, so `Beta(MAX, MAX).log_prob(0.5)` is `inf - inf`
+    /// (stage 2 spec § 3.3). The other formulas never meet an infinity of each sign.
+    pub fn log_prob(&self, v: &Value<'p>) -> Result<f64, Undefined> {
+        defined(self.log_density(v), || {
+            format!(
+                "`log_prob` от `{}` в {:?} не определено",
+                self.signature(),
+                numeric(v)
+            )
+        })
+    }
+
+    /// The formula behind [`Builtin::log_prob`], unchecked. The discrete
+    /// distributions use it directly for their pmf: no term of theirs reaches an
+    /// infinity, so it cannot be `NaN` there.
+    fn log_density(&self, v: &Value<'p>) -> f64 {
         if let Value::Float(x) = v {
             if !x.get().is_finite() {
                 return f64::NEG_INFINITY;
@@ -993,7 +1012,7 @@ impl<'p> Builtin<'p> {
             }
             Builtin::Binomial(n, p) => {
                 let mode = (((*n as f64 + 1.0) * p).floor() as i64).clamp(0, *n);
-                let pmf = |k: i64| libm::exp(self.log_prob(&Value::Int(k)));
+                let pmf = |k: i64| libm::exp(self.log_density(&Value::Int(k)));
                 let mean = *n as f64 * p;
                 if mean.min(*n as f64 - mean) < 10.0 {
                     // A narrow distribution: the walk touches a handful of terms,
@@ -1025,7 +1044,7 @@ impl<'p> Builtin<'p> {
                 } else {
                     // Above 30 the walk from the mode costs O(√λ) pmf evaluations
                     // per draw; the envelope costs about 1.28 attempts at any λ.
-                    let pmf = |k: i64| libm::exp(self.log_prob(&Value::Int(k)));
+                    let pmf = |k: i64| libm::exp(self.log_density(&Value::Int(k)));
                     let envelope = Envelope::new(
                         lambda.floor() as i64,
                         lambda.sqrt(),
@@ -1103,7 +1122,7 @@ impl<'p> Builtin<'p> {
             }
             Builtin::Binomial(n, _) => Some(
                 (0..=*n)
-                    .map(|k| (Value::Int(k), self.log_prob(&Value::Int(k))))
+                    .map(|k| (Value::Int(k), self.log_density(&Value::Int(k))))
                     .collect(),
             ),
             _ => None,
@@ -1225,7 +1244,7 @@ impl<'p> Builtin<'p> {
                     (mean * (1.0 - p)).sqrt(),
                     0,
                     Some(*n),
-                    |k| self.log_prob(&Value::Int(k)),
+                    |k| self.log_density(&Value::Int(k)),
                     |k| {
                         if k >= *n {
                             0.0
@@ -1249,7 +1268,7 @@ impl<'p> Builtin<'p> {
                     lambda.sqrt(),
                     0,
                     None,
-                    |k| self.log_prob(&Value::Int(k)),
+                    |k| self.log_density(&Value::Int(k)),
                     |k| lambda / (k + 1) as f64,
                 )
             }
@@ -1297,14 +1316,12 @@ fn discrete_quantile(support: &[(Value<'_>, f64)], q: f64) -> f64 {
 impl<'p> Dist<'p> {
     /// The exact result of `Enumerate`: aggregates equal values, sorts them and
     /// normalizes, keeping the evidence in `log_z`.
-    pub fn exact(points: Vec<(Value<'p>, f64)>) -> Result<Self, BuildError> {
+    pub fn exact(points: Vec<(Value<'p>, f64)>) -> Result<Self, Fault> {
         check_weights(&points)?;
-        let mut table = aggregate(points)?;
+        let mut table =
+            aggregate(points).map_err(|message| Fault::new(codes::NOT_COMPARABLE, message))?;
         let log_z = logsumexp(&table.iter().map(|(_, w)| *w).collect::<Vec<_>>());
-        require(
-            log_z > f64::NEG_INFINITY,
-            "все выполнения получили нулевой вес",
-        )?;
+        some_weight(log_z)?;
         for (_, w) in table.iter_mut() {
             *w -= log_z;
         }
@@ -1314,16 +1331,10 @@ impl<'p> Dist<'p> {
     /// The result of a sampling strategy: keeps the points in sampling order and
     /// normalizes their weights; `log_z` is the evidence, when the strategy has
     /// one.
-    pub fn empirical(
-        points: Vec<(Value<'p>, f64)>,
-        log_z: Option<f64>,
-    ) -> Result<Self, BuildError> {
+    pub fn empirical(points: Vec<(Value<'p>, f64)>, log_z: Option<f64>) -> Result<Self, Fault> {
         check_weights(&points)?;
         let total = logsumexp(&points.iter().map(|(_, w)| *w).collect::<Vec<_>>());
-        require(
-            total > f64::NEG_INFINITY,
-            "все выполнения получили нулевой вес",
-        )?;
+        some_weight(total)?;
         let points = points
             .into_iter()
             .map(|(v, w)| (v, w - total))
@@ -1338,7 +1349,7 @@ impl<'p> Dist<'p> {
     /// The result of a Markov chain: equal weights, no evidence, and an effective
     /// sample size the chain itself measured rather than one implied by weights
     /// that are all the same.
-    pub fn chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Self, BuildError> {
+    pub fn chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Self, Fault> {
         check_weights(&points)?;
         let total = libm::log(points.len() as f64);
         let points = points
@@ -1372,9 +1383,11 @@ impl<'p> Dist<'p> {
         }
     }
 
-    pub fn log_prob(&self, v: &Value<'p>) -> f64 {
-        match self {
-            Dist::Builtin(b) => b.log_prob(v),
+    /// Only a built-in computes a formula, so only it can fail; a table reads
+    /// normalized weights, which are numbers or `-inf`.
+    pub fn log_prob(&self, v: &Value<'p>) -> Result<f64, Undefined> {
+        Ok(match self {
+            Dist::Builtin(b) => b.log_prob(v)?,
             Dist::Exact { table, .. } => {
                 match table
                     .binary_search_by(|(u, _)| compare_values(u, v).unwrap_or(Ordering::Less))
@@ -1391,7 +1404,7 @@ impl<'p> Dist<'p> {
                     .collect();
                 logsumexp(&equal)
             }
-        }
+        })
     }
 
     /// A draw; only a built-in sampler computes a number, so only it can fail.
@@ -1476,8 +1489,8 @@ impl<'p> Dist<'p> {
         }
     }
 
-    /// The log-density of an **observation**, or why this distribution cannot answer at
-    /// all (§ 7.2).
+    /// Whether this distribution can answer an **observation** of `value` at all
+    /// (§ 7.2): K0513 when it cannot.
     ///
     /// A distribution of samples has no density: its points are atoms, and a continuous
     /// value almost never lands on one. Answering `-inf` would be arithmetically true and
@@ -1485,16 +1498,24 @@ impl<'p> Dist<'p> {
     /// «the posterior is undefined» (K0512) under a weighted strategy and *nothing at
     /// all* under `Forward`, which ignores observations. § 7.2 has promised a dedicated
     /// error since v0.1; it was never built, and no test asked for it through five plans.
-    pub fn observe_log_prob(&self, value: &Value<'p>) -> Result<f64, BuildError> {
+    pub fn observable(&self, value: &Value<'p>) -> Result<(), Fault> {
         if matches!(self, Dist::Empirical { .. }) && value.contains_float() {
-            return Err(
+            return Err(Fault::new(
+                codes::OBSERVE_EMPIRICAL_CONTINUOUS,
                 "`observe` на эмпирическом непрерывном распределении не поддерживается: \
                  его точки — атомы, и плотности у него нет; наблюдайте встроенное \
-                 распределение или сравнивайте значения через `condition`"
-                    .to_string(),
-            );
+                 распределение или сравнивайте значения через `condition`",
+            ));
         }
-        Ok(self.log_prob(value))
+        Ok(())
+    }
+
+    /// The log-density of an observation, or why there is none: K0513 from
+    /// [`Dist::observable`], K0514 for a density with no value (stage 2 spec § 3.3) —
+    /// never K0512, which a `NaN` weight used to turn into.
+    pub fn observe_log_prob(&self, value: &Value<'p>) -> Result<f64, Fault> {
+        self.observable(value)?;
+        Ok(self.log_prob(value)?)
     }
 
     /// `None` for a built-in distribution and for `Forward`, which has no
@@ -1581,22 +1602,52 @@ impl<'p> Dist<'p> {
 /// `NaN` or `+∞` weight would poison normalization, an empty table has no
 /// distribution, and a value that cannot be compared cannot be aggregated or
 /// looked up. `-∞` is fine — it is a point with zero weight.
-fn check_weights(points: &[(Value<'_>, f64)]) -> Result<(), BuildError> {
-    require(!points.is_empty(), "распределение не может быть пустым")?;
+///
+/// Each refusal has its own code. The strategies guard every weight where it is
+/// formed, so from a program only the comparison can fail here; the others are
+/// checked by the tests of this module (stage 2 spec § 3.6). An empty table would
+/// come from a strategy that ran zero times — a bad strategy parameter, K0506.
+fn check_weights(points: &[(Value<'_>, f64)]) -> Result<(), Fault> {
+    if points.is_empty() {
+        return Err(Fault::new(
+            codes::BAD_PARAMETER,
+            "распределение не может быть пустым",
+        ));
+    }
     for (v, w) in points {
-        require(
-            !w.is_nan() && *w < f64::INFINITY,
-            format!("вес выполнения должен быть числом или `-inf`, а не {w}"),
-        )?;
-        require(
-            v.comparable(),
-            "значения этого вида нельзя сравнивать: функция или модель не может \
-             быть значением распределения",
-        )?;
+        if w.is_nan() {
+            return Err(Fault::new(codes::UNDEFINED, "вес выполнения не определён"));
+        }
+        if *w == f64::INFINITY {
+            return Err(Fault::new(
+                codes::BAD_PARAMETER,
+                "вес выполнения должен быть числом или `-inf`, а не inf",
+            ));
+        }
+        if !v.comparable() {
+            return Err(Fault::new(
+                codes::NOT_COMPARABLE,
+                "значения этого вида нельзя сравнивать: функция или модель не может \
+                 быть значением распределения",
+            ));
+        }
     }
     Ok(())
 }
 
+/// K0512 when the weights, already summed in log space, leave nothing: every
+/// execution was rejected, so there is no posterior to normalize.
+fn some_weight(log_total: f64) -> Result<(), Fault> {
+    if log_total > f64::NEG_INFINITY {
+        Ok(())
+    } else {
+        Err(Fault::new(
+            codes::ZERO_LIKELIHOOD,
+            "все выполнения получили нулевой вес",
+        ))
+    }
+}
+
 /// Sums the weights of equal values in log space and sorts the result.
 fn aggregate<'p>(points: Vec<(Value<'p>, f64)>) -> Result<Vec<(Value<'p>, f64)>, BuildError> {
     // Sort first, then merge neighbours. The obvious version — scanning the table
@@ -2073,7 +2124,7 @@ mod tests {
         ];
         for (d, v, density) in cases {
             close(
-                d.log_prob(&v).exp(),
+                d.log_prob(&v).unwrap().exp(),
                 density,
                 1e-12,
                 &format!("{} at {v:?}", d.name()),
@@ -2101,7 +2152,7 @@ mod tests {
         ];
         for (d, v) in cases {
             assert_eq!(
-                d.log_prob(&v),
+                d.log_prob(&v).unwrap(),
                 f64::NEG_INFINITY,
                 "{} at {v:?} must be outside the support",
                 d.name()
@@ -2111,12 +2162,22 @@ mod tests {
         assert_eq!(
             Builtin::bernoulli(1.0)
                 .unwrap()
-                .log_prob(&Value::Bool(false)),
+                .log_prob(&Value::Bool(false))
+                .unwrap(),
             f64::NEG_INFINITY
         );
-        assert_eq!(Builtin::binomial(3, 0.0).unwrap().log_prob(&int(0)), 0.0);
         assert_eq!(
-            Builtin::binomial(3, 0.0).unwrap().log_prob(&int(1)),
+            Builtin::binomial(3, 0.0)
+                .unwrap()
+                .log_prob(&int(0))
+                .unwrap(),
+            0.0
+        );
+        assert_eq!(
+            Builtin::binomial(3, 0.0)
+                .unwrap()
+                .log_prob(&int(1))
+                .unwrap(),
             f64::NEG_INFINITY
         );
     }
@@ -2198,9 +2259,9 @@ mod tests {
             })
             .collect();
         assert_eq!(values, vec![1, 3], "sorted, duplicates merged");
-        close(d.log_prob(&int(1)).exp(), 2.0 / 6.0, 1e-12, "p(1)");
-        close(d.log_prob(&int(3)).exp(), 4.0 / 6.0, 1e-12, "p(3)");
-        assert_eq!(d.log_prob(&int(2)), f64::NEG_INFINITY);
+        close(d.log_prob(&int(1)).unwrap().exp(), 2.0 / 6.0, 1e-12, "p(1)");
+        close(d.log_prob(&int(3)).unwrap().exp(), 4.0 / 6.0, 1e-12, "p(3)");
+        assert_eq!(d.log_prob(&int(2)).unwrap(), f64::NEG_INFINITY);
         close(d.mean(), (2.0 + 12.0) / 6.0, 1e-12, "mean");
     }
 
@@ -2296,7 +2357,7 @@ mod tests {
             for _ in 0..n {
                 let v = d.sample(&mut rng).expect("drawn");
                 assert!(
-                    d.log_prob(&v) > f64::NEG_INFINITY,
+                    d.log_prob(&v).unwrap() > f64::NEG_INFINITY,
                     "{} produced {v:?} outside its own support",
                     d.name()
                 );
@@ -2392,8 +2453,11 @@ mod tests {
             "log evidence is the raw total",
         );
         close(d.mean(), 0.25 + 3.75, 1e-12, "mean");
-        assert!(d.log_prob(&int(5)) <= 0.0, "tabular log_prob is ≤ 0");
-        assert_eq!(d.log_prob(&int(2)), f64::NEG_INFINITY);
+        assert!(
+            d.log_prob(&int(5)).unwrap() <= 0.0,
+            "tabular log_prob is ≤ 0"
+        );
+        assert_eq!(d.log_prob(&int(2)).unwrap(), f64::NEG_INFINITY);
         assert_eq!(d.ess(), None, "an exact table has no sample size");
         // `samples` on Exact is the table (§ 4.11).
         assert_eq!(d.samples().unwrap().len(), 2);
@@ -2404,9 +2468,12 @@ mod tests {
         let points = vec![(int(1), 0.0), (int(2), 0.0), (int(1), 0.0)];
         let d = Dist::empirical(points, Some(1.5)).unwrap();
         // Equal weights: log_prob(1) = ln(2/3), log_prob(2) = ln(1/3).
-        close(d.log_prob(&int(1)).exp(), 2.0 / 3.0, 1e-12, "p(1)");
-        close(d.log_prob(&int(2)).exp(), 1.0 / 3.0, 1e-12, "p(2)");
-        assert!(d.log_prob(&int(1)) <= 0.0, "tabular log_prob is ≤ 0");
+        close(d.log_prob(&int(1)).unwrap().exp(), 2.0 / 3.0, 1e-12, "p(1)");
+        close(d.log_prob(&int(2)).unwrap().exp(), 1.0 / 3.0, 1e-12, "p(2)");
+        assert!(
+            d.log_prob(&int(1)).unwrap() <= 0.0,
+            "tabular log_prob is ≤ 0"
+        );
         close(d.ess().unwrap(), 3.0, 1e-12, "equal weights give ess = n");
         assert_eq!(d.log_evidence(), Some(1.5));
         // `table` aggregates, `samples` keeps every point.
@@ -2449,7 +2516,7 @@ mod tests {
         )
         .unwrap();
         for (name, d) in [("exact", exact), ("empirical", empirical)] {
-            let want = d.log_prob(&int(1)).exp();
+            let want = d.log_prob(&int(1)).unwrap().exp();
             assert!(
                 (want - 2.0 / 3.0).abs() < 1e-12,
                 "{name}: the table itself says p(1) = {want}"
@@ -2477,8 +2544,8 @@ mod tests {
     #[test]
     fn categorical_survives_extreme_weights() {
         let d = Builtin::categorical(&[(int(1), f64::MAX), (int(2), f64::MAX)]).unwrap();
-        close(d.log_prob(&int(1)).exp(), 0.5, 1e-12, "p(1)");
-        close(d.log_prob(&int(2)).exp(), 0.5, 1e-12, "p(2)");
+        close(d.log_prob(&int(1)).unwrap().exp(), 0.5, 1e-12, "p(1)");
+        close(d.log_prob(&int(2)).unwrap().exp(), 0.5, 1e-12, "p(2)");
         let total: f64 = d
             .support()
             .unwrap()
@@ -2489,8 +2556,13 @@ mod tests {
         // A tiny weight beside a huge one keeps its (vanishing) place as long as
         // the ratio is representable: 1 / f64::MAX is about 5.6e-309.
         let skewed = Builtin::categorical(&[(int(1), f64::MAX), (int(2), 1.0)]).unwrap();
-        close(skewed.log_prob(&int(1)).exp(), 1.0, 1e-12, "p(1) ≈ 1");
-        let tiny = skewed.log_prob(&int(2));
+        close(
+            skewed.log_prob(&int(1)).unwrap().exp(),
+            1.0,
+            1e-12,
+            "p(1) ≈ 1",
+        );
+        let tiny = skewed.log_prob(&int(2)).unwrap();
         assert!(
             tiny > f64::NEG_INFINITY && tiny < -700.0,
             "a representable tiny probability must survive: log p = {tiny}"
@@ -2501,12 +2573,12 @@ mod tests {
         let unrepresentable =
             Builtin::categorical(&[(int(1), f64::MAX), (int(2), f64::MIN_POSITIVE)]).unwrap();
         assert_eq!(
-            unrepresentable.log_prob(&int(2)),
+            unrepresentable.log_prob(&int(2)).unwrap(),
             f64::NEG_INFINITY,
             "below 5e-324 of the largest weight the probability underflows"
         );
         close(
-            unrepresentable.log_prob(&int(1)).exp(),
+            unrepresentable.log_prob(&int(1)).unwrap().exp(),
             1.0,
             1e-12,
             "the surviving value takes the whole mass",
@@ -2519,7 +2591,7 @@ mod tests {
     fn uniform_int_covers_the_whole_i64_range() {
         let d = Builtin::uniform_int(i64::MIN, i64::MAX).unwrap();
         assert_eq!(d.support_len(), Some(1u128 << 64));
-        let log_p = d.log_prob(&int(0));
+        let log_p = d.log_prob(&int(0)).unwrap();
         close(
             log_p,
             -(64.0 * std::f64::consts::LN_2),
@@ -2529,8 +2601,8 @@ mod tests {
         assert!(d.variance().is_finite(), "variance must not overflow");
         // Both endpoints belong to the support, and draws land on both sides of
         // zero — a broken offset would collapse into one half.
-        assert!(d.log_prob(&int(i64::MIN)) > f64::NEG_INFINITY);
-        assert!(d.log_prob(&int(i64::MAX)) > f64::NEG_INFINITY);
+        assert!(d.log_prob(&int(i64::MIN)).unwrap() > f64::NEG_INFINITY);
+        assert!(d.log_prob(&int(i64::MAX)).unwrap() > f64::NEG_INFINITY);
         let mut rng = rng();
         let (mut negative, mut positive) = (0, 0);
         for _ in 0..1000 {
@@ -2581,7 +2653,7 @@ mod tests {
                 other => panic!("unexpected {}", other.name()),
             };
             for k in (mode - 60).max(0)..=(mode + 60) {
-                let want = d.log_prob(&int(k)).exp();
+                let want = d.log_prob(&int(k)).unwrap().exp();
                 if want > 0.01 {
                     let got = *counts.get(&k).unwrap_or(&0) as f64 / n as f64;
                     // The count of one outcome is binomial, so four standard
@@ -2612,7 +2684,7 @@ mod tests {
                 };
                 let k = sample_outward(unit(&mut rng), mode, 0, hi, |k| {
                     calls += 1;
-                    d.log_prob(&int(k)).exp()
+                    d.log_prob(&int(k)).unwrap().exp()
                 });
                 worst_calls = worst_calls.max(calls);
                 sum += k as f64;
@@ -2631,25 +2703,62 @@ mod tests {
         }
     }
 
-    /// Both tabular constructors reject input that would poison normalization.
+    /// Every tabular constructor rejects input that would poison normalization, and
+    /// each refusal carries its own code: the driver reports the code it is handed,
+    /// so a numeric failure stays K0514 instead of becoming "not comparable" (stage 2
+    /// spec § 3.3). From a program only the comparison can fail — the strategies guard
+    /// every weight where it is formed — so the other codes are held here (§ 3.6).
     #[test]
     fn tabular_constructors_reject_unusable_weights() {
+        type Build = fn(Vec<(Value<'static>, f64)>) -> Result<Dist<'static>, Fault>;
+        let code = |built: Result<Dist<'static>, Fault>| built.err().map(|f| f.code);
         let f: Value<'static> = Value::Builtin(kestrel_core::ir::PrimOp::Len);
-        for build in [
-            Dist::exact as fn(Vec<(Value<'static>, f64)>) -> Result<Dist<'static>, BuildError>,
-            |points| Dist::empirical(points, None),
+        for (name, build) in [
+            ("exact", Dist::exact as Build),
+            ("empirical", |points| Dist::empirical(points, None)),
+            ("chain", |points| Dist::chain(points, 1.0)),
         ] {
-            assert!(build(vec![]).is_err(), "empty");
-            assert!(build(vec![(int(1), f64::NAN)]).is_err(), "NaN weight");
-            assert!(build(vec![(int(1), f64::INFINITY)]).is_err(), "+inf weight");
-            assert!(
-                build(vec![(int(1), f64::NEG_INFINITY)]).is_err(),
-                "no mass at all"
+            assert_eq!(
+                code(build(vec![])),
+                Some(codes::BAD_PARAMETER),
+                "{name}: empty"
+            );
+            assert_eq!(
+                code(build(vec![(int(1), 0.0), (int(2), f64::NAN)])),
+                Some(codes::UNDEFINED),
+                "{name}: NaN weight"
+            );
+            assert_eq!(
+                code(build(vec![(int(1), 0.0), (int(2), f64::INFINITY)])),
+                Some(codes::BAD_PARAMETER),
+                "{name}: +inf weight"
+            );
+            assert_eq!(
+                code(build(vec![(int(1), 0.0), (f.clone(), 0.0)])),
+                Some(codes::NOT_COMPARABLE),
+                "{name}: function value"
             );
-            assert!(build(vec![(f.clone(), 0.0)]).is_err(), "function value");
             // A zero-weight point beside a real one is fine.
             assert!(build(vec![(int(1), 0.0), (int(2), f64::NEG_INFINITY)]).is_ok());
         }
+        // A chain has equal weights by construction, so only the weighted kinds can
+        // lose all their mass — and that is the zero likelihood of K0512.
+        for (name, build) in [
+            ("exact", Dist::exact as Build),
+            ("empirical", |points| Dist::empirical(points, None)),
+        ] {
+            assert_eq!(
+                code(build(vec![(int(1), f64::NEG_INFINITY)])),
+                Some(codes::ZERO_LIKELIHOOD),
+                "{name}: no mass at all"
+            );
+        }
+        // A function hidden inside a tuple is refused with the same code.
+        let hidden: Value<'static> = Value::Tuple(Rc::new([int(1), f.clone()]));
+        assert_eq!(
+            code(Dist::exact(vec![(hidden, 0.0)])),
+            Some(codes::NOT_COMPARABLE)
+        );
     }
 
     /// At `q = 0` the answer is the smallest value that can actually occur, not
@@ -2705,7 +2814,7 @@ mod tests {
             (1.7e308_f64 - -1.7e308_f64).is_infinite(),
             "the width really does overflow"
         );
-        let log_p = wide.log_prob(&float(0.0));
+        let log_p = wide.log_prob(&float(0.0)).unwrap();
         assert!(log_p.is_finite(), "log density is {log_p}");
         close(
             log_p,
@@ -2740,7 +2849,7 @@ mod tests {
                     let x = x.get();
                     assert!((1.0e307..=1.7e308).contains(&x), "sampled {x}");
                     assert!(
-                        same_sign.log_prob(&float(x)).is_finite(),
+                        same_sign.log_prob(&float(x)).unwrap().is_finite(),
                         "a draw outside its own support: {x}"
                     );
                 }
@@ -2750,7 +2859,7 @@ mod tests {
         // A half-width range keeps the straightforward path working.
         let ordinary = Builtin::uniform(-1.0, 3.0).unwrap();
         close(
-            ordinary.log_prob(&float(0.0)),
+            ordinary.log_prob(&float(0.0)).unwrap(),
             -(4.0_f64.ln()),
             1e-12,
             "log density",
@@ -2925,7 +3034,7 @@ mod tests {
                     lambda.sqrt(),
                     lambda,
                     None,
-                    |k| d.log_prob(&int(k)).exp(),
+                    |k| d.log_prob(&int(k)).unwrap().exp(),
                     |k| lambda / (k + 1) as f64,
                 );
             }
@@ -2952,7 +3061,7 @@ mod tests {
                 (mean * (1.0 - p)).sqrt(),
                 n as f64,
                 Some(n),
-                |k| d.log_prob(&int(k)).exp(),
+                |k| d.log_prob(&int(k)).unwrap().exp(),
                 move |k| {
                     if k >= n {
                         0.0
@@ -2974,7 +3083,7 @@ mod tests {
             let calls = std::cell::Cell::new(0u64);
             let pmf = |k: i64| {
                 calls.set(calls.get() + 1);
-                d.log_prob(&int(k)).exp()
+                d.log_prob(&int(k)).unwrap().exp()
             };
             let envelope = Envelope::new(
                 lambda.floor() as i64,
@@ -3060,7 +3169,7 @@ mod tests {
                     continue;
                 }
                 let got = d.quantile(q).unwrap();
-                let want = brute(|k| d.log_prob(&int(k)).exp(), q, hi);
+                let want = brute(|k| d.log_prob(&int(k)).unwrap().exp(), q, hi);
                 assert!(
                     (got - want).abs() < 0.5,
                     "{}: quantile({q}) = {got}, brute force says {want}",
@@ -3279,7 +3388,7 @@ mod tests {
     fn envelope_masses_match_a_direct_sum() {
         for (n, p) in [(10i64, 0.9), (10, 0.1), (12, 0.5), (40, 0.75)] {
             let d = Builtin::binomial(n, p).unwrap();
-            let pmf = |k: i64| d.log_prob(&int(k)).exp();
+            let pmf = |k: i64| d.log_prob(&int(k)).unwrap().exp();
             let mean = n as f64 * p;
             let mode = (((n as f64 + 1.0) * p).floor() as i64).clamp(0, n);
             let ratio = move |k: i64| {
@@ -3418,7 +3527,7 @@ mod tests {
     fn envelope_tails_agree_with_an_independent_computation() {
         for (n, p) in [(20i64, 0.5), (200, 0.1), (1000, 0.5)] {
             let d = Builtin::binomial(n, p).unwrap();
-            let pmf = |k: i64| d.log_prob(&int(k)).exp();
+            let pmf = |k: i64| d.log_prob(&int(k)).unwrap().exp();
             let mean = n as f64 * p;
             let mode = (((n as f64 + 1.0) * p).floor() as i64).clamp(0, n);
             let ratio = move |k: i64| {
@@ -3492,6 +3601,43 @@ mod tests {
         }
     }
 
+    /// A density whose formula meets an infinity of each sign is K0514 naming the
+    /// distribution and the point — and an observation of it says the same, with its
+    /// own code rather than the K0512 a `NaN` weight used to become (stage 2 spec
+    /// § 3.3). The question an empirical distribution cannot answer keeps K0513.
+    #[test]
+    fn a_density_with_no_value_is_refused_by_name() {
+        let max = f64::MAX;
+        let beta = Dist::Builtin(Builtin::beta(max, max).unwrap());
+        let refusal = Undefined(
+            "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5 \
+             не определено"
+                .to_string(),
+        );
+        assert_eq!(beta.log_prob(&float(0.5)), Err(refusal.clone()));
+        assert_eq!(
+            beta.observe_log_prob(&float(0.5)),
+            Err(Fault::from(refusal))
+        );
+        // Outside the support there is no formula to fail: `-inf`, as always.
+        assert_eq!(beta.log_prob(&float(1.5)), Ok(f64::NEG_INFINITY));
+
+        let gamma = Dist::Builtin(Builtin::gamma(max, max).unwrap());
+        assert!(gamma.log_prob(&float(1.0)).is_err());
+
+        let ordinary = Dist::Builtin(Builtin::beta(2.0, 3.0).unwrap());
+        assert_eq!(
+            ordinary.observe_log_prob(&float(0.5)),
+            Ok(ordinary.log_prob(&float(0.5)).unwrap())
+        );
+        let sampled = Dist::empirical(vec![(float(0.5), 0.0)], None).unwrap();
+        assert_eq!(
+            sampled.observe_log_prob(&float(0.5)).map_err(|f| f.code),
+            Err(codes::OBSERVE_EMPIRICAL_CONTINUOUS)
+        );
+        assert_eq!(sampled.observable(&int(1)), Ok(()));
+    }
+
     /// Every constructor refuses a `NaN` parameter itself and names it (K0506 at the
     /// call). No program can reach this any more — `0.0 / 0.0` stops at the division
     /// (stage 2 spec § 3.6) — so the guard is held here, where `NaN` can be passed in.
@@ -3640,12 +3786,12 @@ mod tests {
         ] {
             let d = Dist::Builtin(Builtin::categorical(&items).unwrap());
             assert_eq!(print_dist(&d, &p).unwrap(), "Categorical([(0.0, 1.0)])");
-            assert_eq!(d.log_prob(&float(-0.0)), 0.0);
+            assert_eq!(d.log_prob(&float(-0.0)).unwrap(), 0.0);
             let exact = Dist::exact(items.iter().map(|(v, _)| (v.clone(), 0.0)).collect()).unwrap();
             let table = exact.table().unwrap().unwrap();
             assert_eq!(table.len(), 1);
             assert_eq!(print_value(&table[0].0, &p).unwrap(), "0.0");
-            assert_eq!(exact.log_prob(&float(-0.0)), 0.0);
+            assert_eq!(exact.log_prob(&float(-0.0)).unwrap(), 0.0);
         }
     }
 }
diff --git a/crates/kestrel-machine/src/error.rs b/crates/kestrel-machine/src/error.rs
index f17d648b29112ee8eda899890f5c8276d71ccc55..8fde70a059a03fde1a36d9e5c71e0ba1c59600b4 100644
--- a/crates/kestrel-machine/src/error.rs
+++ b/crates/kestrel-machine/src/error.rs
@@ -81,3 +81,34 @@ impl Undefined {
         RuntimeError::new(codes::UNDEFINED, self.0, span)
     }
 }
+
+/// A runtime error with its code but not yet its place: what a constructor of the
+/// machine refuses with when the code depends on why it refused. The caller that knows
+/// the span places it with [`Fault::at`]. Building the result of `infer` is the case
+/// that needs it: an unusable weight, values that cannot be compared and an undefined
+/// number are three different diagnoses, and one code for all of them would turn a
+/// numeric failure into "not comparable" (stage 2 spec § 3.3).
+#[derive(Clone, Debug, PartialEq, Eq)]
+pub struct Fault {
+    pub code: &'static str,
+    pub message: String,
+}
+
+impl Fault {
+    pub fn new(code: &'static str, message: impl Into<String>) -> Fault {
+        Fault {
+            code,
+            message: message.into(),
+        }
+    }
+
+    pub fn at(self, span: Span) -> RuntimeError {
+        RuntimeError::new(self.code, self.message, span)
+    }
+}
+
+impl From<Undefined> for Fault {
+    fn from(e: Undefined) -> Fault {
+        Fault::new(codes::UNDEFINED, e.0)
+    }
+}
diff --git a/crates/kestrel-machine/src/num.rs b/crates/kestrel-machine/src/num.rs
index 74c845115e63c4b4bb91022d01a996a5af69d75e..d688154842696c70e125414b5be17b1a6c66d269 100644
--- a/crates/kestrel-machine/src/num.rs
+++ b/crates/kestrel-machine/src/num.rs
@@ -2,6 +2,8 @@
 //! implemented from series and iterations rather than from tables of magic
 //! constants, so every value can be checked against an independent reference.
 
+use crate::error::Undefined;
+
 /// `log(Γ(x))` for `x > 0` — Lanczos approximation, g = 7, 9 coefficients.
 ///
 /// Distribution parameters are validated before a `Dist` exists, so `x` is
@@ -56,9 +58,33 @@ fn stirling_lgamma(x: f64) -> f64 {
         + inv / 12.0 * (1.0 - inv2 / 30.0 + inv2 * inv2 / 105.0)
 }
 
+/// `x`, or K0514 with the message `what` builds when `x` is `NaN` — the guard the
+/// machine and the strategies put where an internal number could stop being one
+/// (stage 2 spec § 3.3). `what` names the operation, and runs only on refusal.
+pub fn defined(x: f64, what: impl FnOnce() -> String) -> Result<f64, Undefined> {
+    if x.is_nan() {
+        Err(Undefined(what()))
+    } else {
+        Ok(x)
+    }
+}
+
+/// `a + b` of two log weights, or K0514 naming `what` when the sum has no value:
+/// `inf + -inf`, a certainty met by an impossibility.
+pub fn add_log_weights(a: f64, b: f64, what: &str) -> Result<f64, Undefined> {
+    defined(a + b, || format!("{what}: `{a:?} + {b:?}` не определено"))
+}
+
 /// `log(Σ exp(xs))`, computed by subtracting the maximum. `-inf` entries do not
 /// contribute; an all-`-inf` slice gives `-inf`.
+///
+/// A `NaN` entry gives `NaN`: an undefined term makes the sum undefined, and the
+/// caller's guard reports it. `f64::max` skips a `NaN`, so without the check a lone
+/// `NaN` would come out as `-inf` — "every weight is zero", the wrong diagnosis.
 pub fn logsumexp(xs: &[f64]) -> f64 {
+    if xs.iter().any(|x| x.is_nan()) {
+        return f64::NAN;
+    }
     let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
     if max == f64::NEG_INFINITY {
         return f64::NEG_INFINITY;
@@ -520,6 +546,47 @@ mod tests {
         assert!(logmeanexp(&[]).is_nan());
     }
 
+    /// An undefined weight makes the sum undefined. Each position matters: `f64::max`
+    /// skips a `NaN`, so a lone one used to give `-inf`, and one beside `inf` used to
+    /// give `inf`.
+    #[test]
+    fn logsumexp_propagates_nan() {
+        assert!(logsumexp(&[f64::NAN]).is_nan());
+        assert!(logsumexp(&[0.0, f64::NAN]).is_nan());
+        assert!(logsumexp(&[f64::NAN, f64::INFINITY]).is_nan());
+        assert!(logsumexp(&[f64::NEG_INFINITY, f64::NAN]).is_nan());
+        assert!(logmeanexp(&[f64::NAN, 0.0]).is_nan());
+    }
+
+    #[test]
+    fn defined_refuses_only_nan() {
+        assert_eq!(defined(1.5, || unreachable!()), Ok(1.5));
+        assert_eq!(defined(f64::INFINITY, || unreachable!()), Ok(f64::INFINITY));
+        assert_eq!(
+            defined(f64::NAN, || "операция".to_string()),
+            Err(Undefined("операция".to_string()))
+        );
+    }
+
+    #[test]
+    fn adding_log_weights_refuses_only_inf_plus_neg_inf() {
+        assert_eq!(add_log_weights(-1.0, -2.5, "вес"), Ok(-3.5));
+        assert_eq!(
+            add_log_weights(f64::NEG_INFINITY, -1.0, "вес"),
+            Ok(f64::NEG_INFINITY)
+        );
+        assert_eq!(
+            add_log_weights(f64::INFINITY, 1.0, "вес"),
+            Ok(f64::INFINITY)
+        );
+        assert_eq!(
+            add_log_weights(f64::INFINITY, f64::NEG_INFINITY, "сложение весов"),
+            Err(Undefined(
+                "сложение весов: `inf + -inf` не определено".to_string()
+            ))
+        );
+    }
+
     #[test]
     fn erf_matches_reference_values() {
         let reference: [(f64, f64); 6] = [
diff --git a/crates/kestrel-machine/src/prim.rs b/crates/kestrel-machine/src/prim.rs
index 3063f1dde0a93e7a79d19a9952ea371db5edc31d..c326aaea22896b72b4c68a0cb0b6b2cb16abc6ad 100644
--- a/crates/kestrel-machine/src/prim.rs
+++ b/crates/kestrel-machine/src/prim.rs
@@ -352,13 +352,17 @@ pub fn eval<'p>(
         Exponential => dist(Builtin::exponential(float_of(&args[0])), span),
 
         // --- queries ---------------------------------------------------------
+        // A density with no value is K0514 naming the distribution and the point
+        // (stage 2 spec § 3.3).
         Prob => {
             let d = dist_of(&args[0]);
-            statistic(d, "prob", libm::exp(d.log_prob(&args[1])), program, span)
+            let log_p = d.log_prob(&args[1]).map_err(|e| e.at(span))?;
+            statistic(d, "prob", libm::exp(log_p), program, span)
         }
         LogProb => {
             let d = dist_of(&args[0]);
-            statistic(d, "log_prob", d.log_prob(&args[1]), program, span)
+            let log_p = d.log_prob(&args[1]).map_err(|e| e.at(span))?;
+            statistic(d, "log_prob", log_p, program, span)
         }
         Mean => {
             let d = dist_of(&args[0]);
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "fix: report internal NaN of densities, weights and chains as K0514 where it arises"
```

### Task 4: Новые числовые функции prelude

Спецификация § 4.1. `ceil`, `trunc`, `clamp`, `log1p`, `expm1`, `log2`, `log10`, `sigmoid`, `logit`, `logsumexp`, `lgamma`, `div_floor`, `mod_floor`, `sort` — примитивы машины, добавленные как на этапе 1 (таблица prelude, `PrimOp`, понижение, `prim.rs`); `clamp` и `sort` над `N: Num` понижаются в Int/Float-варианты, как `min`/`max`/`sum`. `sort` — устойчивая `sort_by_key` по порядку `NotNan`. `lgamma` при `x < ½` считается как `lgamma(x+1) - ln x`: прежний ряд вычислялся в `x-1`, терял младшие биты `x` и давал `inf` ниже ~1e-16 (`lgamma(1e-10)` был неверен с седьмой цифры); это меняет пять записей корпуса (три `inf` → 744.44/708.40/690.78, `1e-10` — точное значение, `0.3` — на один ulp). Всего встроенных функций 80.

**Files:**
- Code: `crates/kestrel-core/src/lower.rs`
- Code: `crates/kestrel-core/src/prim.rs`
- Code: `crates/kestrel-machine/src/libm_corpus.rs`
- Code: `crates/kestrel-machine/src/num.rs`
- Code: `crates/kestrel-machine/src/prim.rs`
- Code: `crates/kestrel-types/src/prelude.rs`
- Test: `crates/kestrel-infer/tests/conformance/lists.rs`
- Test: `crates/kestrel-infer/tests/conformance/numbers.rs`
- Test: `crates/kestrel-types/tests/prelude.rs`

**Interfaces:**
- Consumes: `NotNan`, `Undefined` (задача 2); `num::logsumexp`, `num::lgamma`.
- Produces: `PrimOp` для 14 функций; тесты полноты `every_numeric_builtin_has_cells` и `sort_handles_a_hundred_thousand_elements`.

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-infer/tests/conformance/lists.rs b/crates/kestrel-infer/tests/conformance/lists.rs
index 10609640f25ac37da33075630c12d2019ead99d8..2b35accba2aa1699e97929e2a69c73227cfb646b 100644
--- a/crates/kestrel-infer/tests/conformance/lists.rs
+++ b/crates/kestrel-infer/tests/conformance/lists.rs
@@ -363,6 +363,22 @@ const CELLS: &[Cell] = &[
         "sum([9223372036854775807, 1])",
         Fails("K0501", "переполнение"),
     ),
+    // Числовые границы `sort` и `logsumexp` — в `numbers.rs` (этап 2); здесь — классы
+    // списка: пустой, один элемент, повторы.
+    c("sort", "пустой Int", "sort(empty)", Prints("[]")),
+    c("sort", "один элемент", "sort([5])", Prints("[5]")),
+    c(
+        "sort",
+        "с повторами",
+        "sort([2, 1, 2, 1])",
+        Prints("[1, 1, 2, 2]"),
+    ),
+    c(
+        "logsumexp",
+        "один элемент",
+        "logsumexp([2.5])",
+        Prints("2.5"),
+    ),
     c(
         "zip",
         "короче по меньшему",
diff --git a/crates/kestrel-infer/tests/conformance/numbers.rs b/crates/kestrel-infer/tests/conformance/numbers.rs
index 071352258c830351c0d6caa5f17bcbae27f67aff..809b7f39496a05a805dcf26d5aa89eff4268625e 100644
--- a/crates/kestrel-infer/tests/conformance/numbers.rs
+++ b/crates/kestrel-infer/tests/conformance/numbers.rs
@@ -10,6 +10,12 @@
 //! `-0.0`, так что `min(-0.0, 0.0) = -0.0` и `min(0.0, -0.0) = 0.0` — разные ячейки.
 //!
 //! **Свойство § 6:** ни одна ячейка с успешным результатом не печатает `NaN`.
+//!
+//! **Полнота (§ 6).** `every_numeric_builtin_has_cells` требует ячейки для каждой
+//! числовой функции prelude — и перечисленной в `NUMERIC`, и любой новой функции с
+//! `Float` или ограничением `Num` в сигнатуре, которую в `NUMERIC` забыли внести.
+
+use kestrel_types::prelude::{BuiltinKind, builtins};
 
 enum Expect {
     /// Программа печатает ровно это (без перевода строки).
@@ -343,6 +349,510 @@ const CELLS: &[Cell] = &[
         "Categorical([((-0.0, 1), 0.5), ((0.0, 1), 0.5)]).table",
         Prints("[((0.0, 1), 1.0)]"),
     ),
+    // --- to_float: § 4 ---------------------------------------------------------------
+    c("to_float", "0", "to_float(0)", Prints("0.0")),
+    c(
+        "to_float",
+        "i64::MAX округляется до 2^63",
+        "to_float(9223372036854775807)",
+        Prints("9.223372036854776e18"),
+    ),
+    c(
+        "to_float",
+        "i64::MIN",
+        "to_float(-9223372036854775807 - 1)",
+        Prints("-9.223372036854776e18"),
+    ),
+    // --- ceil/trunc: § 4.1, § 3.1 п. 4 -----------------------------------------------
+    c("ceil", "обычный", "ceil(2.1)", Prints("3")),
+    c("ceil", "отрицательная половина", "ceil(-2.5)", Prints("-2")),
+    c("ceil", "-0.5 — к нулю", "ceil(-0.5)", Prints("0")),
+    c("ceil", "0", "ceil(0.0)", Prints("0")),
+    c("ceil", "-0.0", "ceil(-0.0)", Prints("0")),
+    c(
+        "ceil",
+        "ровно -2^63",
+        "ceil(-9223372036854775808.0)",
+        Prints("-9223372036854775808"),
+    ),
+    c(
+        "ceil",
+        "наибольшее f64 ниже 2^63",
+        "ceil(9223372036854774784.0)",
+        Prints("9223372036854774784"),
+    ),
+    c(
+        "ceil",
+        "9223372036854775807.0 — это 2^63",
+        "ceil(9223372036854775807.0)",
+        Fails(ARITHMETIC, "`ceil(9.223372036854776e18)`"),
+    ),
+    c(
+        "ceil",
+        "inf",
+        "ceil(inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "ceil",
+        "-inf",
+        "ceil(-inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c("trunc", "к нулю сверху", "trunc(2.7)", Prints("2")),
+    c("trunc", "к нулю снизу", "trunc(-2.7)", Prints("-2")),
+    c("trunc", "0", "trunc(0.0)", Prints("0")),
+    c("trunc", "-0.0", "trunc(-0.0)", Prints("0")),
+    c(
+        "trunc",
+        "ровно -2^63",
+        "trunc(-9223372036854775808.0)",
+        Prints("-9223372036854775808"),
+    ),
+    c(
+        "trunc",
+        "ближайшее f64 ниже -2^63",
+        "trunc(-9223372036854777856.0)",
+        Fails(ARITHMETIC, "`trunc(-9.223372036854778e18)`"),
+    ),
+    c(
+        "trunc",
+        "9223372036854775807.0 — это 2^63",
+        "trunc(9223372036854775807.0)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "trunc",
+        "inf",
+        "trunc(inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    c(
+        "trunc",
+        "-inf",
+        "trunc(-inf)",
+        Fails(ARITHMETIC, "переполнение Int"),
+    ),
+    // --- clamp: § 4.1, lo > hi — K0514 и для Int, и для Float (§ 3.5) -----------------
+    c("clamp", "Int выше hi", "clamp(5, 0, 3)", Prints("3")),
+    c("clamp", "Int ниже lo", "clamp(-1, 0, 3)", Prints("0")),
+    c("clamp", "Int внутри", "clamp(2, 0, 3)", Prints("2")),
+    c("clamp", "Int lo = hi", "clamp(7, 3, 3)", Prints("3")),
+    c(
+        "clamp",
+        "Int на границах Int",
+        "clamp(9223372036854775807, -9223372036854775807 - 1, 0)",
+        Prints("0"),
+    ),
+    c(
+        "clamp",
+        "Int lo > hi",
+        "clamp(1, 3, 0)",
+        Fails(UNDEFINED, "`clamp(1, 3, 0)`"),
+    ),
+    c(
+        "clamp",
+        "Float внутри",
+        "clamp(0.5, 0.0, 1.0)",
+        Prints("0.5"),
+    ),
+    c(
+        "clamp",
+        "Float выше hi",
+        "clamp(2.0, 0.0, 1.0)",
+        Prints("1.0"),
+    ),
+    c(
+        "clamp",
+        "-0.0 внутри — сам x",
+        "clamp(-0.0, 0.0, 1.0)",
+        Prints("-0.0"),
+    ),
+    c(
+        "clamp",
+        "0.0 при lo = -0.0 — сам x",
+        "clamp(0.0, -0.0, 1.0)",
+        Prints("0.0"),
+    ),
+    c(
+        "clamp",
+        "hi = -0.0 ниже lo = 0.0 — нули равны, не ошибка",
+        "clamp(1.0, 0.0, -0.0)",
+        Prints("-0.0"),
+    ),
+    c(
+        "clamp",
+        "inf и конечная hi",
+        "clamp(inf, 0.0, 1.0)",
+        Prints("1.0"),
+    ),
+    c(
+        "clamp",
+        "бесконечные границы",
+        "clamp(2.0, -inf, inf)",
+        Prints("2.0"),
+    ),
+    c(
+        "clamp",
+        "-inf на границе -inf",
+        "clamp(-inf, -inf, 0.0)",
+        Prints("-inf"),
+    ),
+    c(
+        "clamp",
+        "Float lo > hi",
+        "clamp(0.5, 1.0, 0.0)",
+        Fails(UNDEFINED, "`clamp(0.5, 1.0, 0.0)`"),
+    ),
+    c(
+        "clamp",
+        "inf > -inf",
+        "clamp(0.0, inf, -inf)",
+        Fails(UNDEFINED, "`clamp(0.0, inf, -inf)`"),
+    ),
+    c(
+        "clamp",
+        "не число — ошибка типа",
+        "clamp(\"a\", \"b\", \"c\")",
+        Fails("K0205", "не числовой"),
+    ),
+    // --- log1p, expm1: § 4.1 ---------------------------------------------------------
+    c("log1p", "-1", "log1p(-1.0)", Prints("-inf")),
+    c("log1p", "0", "log1p(0.0)", Prints("0.0")),
+    c("log1p", "-0.0", "log1p(-0.0)", Prints("-0.0")),
+    c("log1p", "inf", "log1p(inf)", Prints("inf")),
+    c(
+        "log1p",
+        "меньше -1",
+        "log1p(-2.0)",
+        Fails(UNDEFINED, "`log1p` от числа меньше -1: -2.0"),
+    ),
+    c(
+        "log1p",
+        "-inf",
+        "log1p(-inf)",
+        Fails(UNDEFINED, "`log1p` от числа меньше -1: -inf"),
+    ),
+    c("expm1", "-inf", "expm1(-inf)", Prints("-1.0")),
+    c("expm1", "0", "expm1(0.0)", Prints("0.0")),
+    c("expm1", "-0.0", "expm1(-0.0)", Prints("-0.0")),
+    c("expm1", "inf", "expm1(inf)", Prints("inf")),
+    c("expm1", "переполнение", "expm1(1000.0)", Prints("inf")),
+    // --- log2, log10: как log, § 4.1 -------------------------------------------------
+    c("log2", "0", "log2(0.0)", Prints("-inf")),
+    c("log2", "-0.0", "log2(-0.0)", Prints("-inf")),
+    c("log2", "inf", "log2(inf)", Prints("inf")),
+    c("log2", "степень двойки", "log2(8.0)", Prints("3.0")),
+    c(
+        "log2",
+        "отрицательное",
+        "log2(-1.0)",
+        Fails(UNDEFINED, "`log2` от отрицательного числа: -1.0"),
+    ),
+    c(
+        "log2",
+        "-inf",
+        "log2(-inf)",
+        Fails(UNDEFINED, "`log2` от отрицательного числа: -inf"),
+    ),
+    c("log10", "0", "log10(0.0)", Prints("-inf")),
+    c("log10", "-0.0", "log10(-0.0)", Prints("-inf")),
+    c("log10", "inf", "log10(inf)", Prints("inf")),
+    c("log10", "степень десяти", "log10(1000.0)", Prints("3.0")),
+    c(
+        "log10",
+        "отрицательное",
+        "log10(-1.0)",
+        Fails(UNDEFINED, "`log10` от отрицательного числа: -1.0"),
+    ),
+    c(
+        "log10",
+        "-inf",
+        "log10(-inf)",
+        Fails(UNDEFINED, "`log10` от отрицательного числа: -inf"),
+    ),
+    // --- sigmoid, logit: § 4.1 -------------------------------------------------------
+    c("sigmoid", "0", "sigmoid(0.0)", Prints("0.5")),
+    c("sigmoid", "-0.0", "sigmoid(-0.0)", Prints("0.5")),
+    c("sigmoid", "inf", "sigmoid(inf)", Prints("1.0")),
+    c("sigmoid", "-inf", "sigmoid(-inf)", Prints("0.0")),
+    c(
+        "sigmoid",
+        "большое положительное — без переполнения exp",
+        "sigmoid(1000.0)",
+        Prints("1.0"),
+    ),
+    c(
+        "sigmoid",
+        "большое отрицательное — без переполнения exp",
+        "sigmoid(-1000.0)",
+        Prints("0.0"),
+    ),
+    c(
+        "sigmoid",
+        "отрицательная ветвь точна в хвосте",
+        "sigmoid(-40.0)",
+        Prints("4.248354255291589e-18"),
+    ),
+    c("logit", "0", "logit(0.0)", Prints("-inf")),
+    c("logit", "-0.0", "logit(-0.0)", Prints("-inf")),
+    c("logit", "1", "logit(1.0)", Prints("inf")),
+    c("logit", "½", "logit(0.5)", Prints("0.0")),
+    c(
+        "logit",
+        "больше 1",
+        "logit(1.5)",
+        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: 1.5"),
+    ),
+    c(
+        "logit",
+        "меньше 0",
+        "logit(-0.1)",
+        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: -0.1"),
+    ),
+    c(
+        "logit",
+        "inf",
+        "logit(inf)",
+        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: inf"),
+    ),
+    c(
+        "logit",
+        "-inf",
+        "logit(-inf)",
+        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: -inf"),
+    ),
+    // --- logsumexp: § 4.1 ------------------------------------------------------------
+    c(
+        "logsumexp",
+        "пустой список",
+        "logsumexp(empty)",
+        Prints("-inf"),
+    ),
+    c(
+        "logsumexp",
+        "все -inf",
+        "logsumexp([-inf, -inf])",
+        Prints("-inf"),
+    ),
+    c(
+        "logsumexp",
+        "inf среди конечных",
+        "logsumexp([0.0, inf])",
+        Prints("inf"),
+    ),
+    c(
+        "logsumexp",
+        "inf и -inf",
+        "logsumexp([-inf, inf])",
+        Prints("inf"),
+    ),
+    c(
+        "logsumexp",
+        "два нуля — ln 2",
+        "logsumexp([0.0, 0.0])",
+        Prints("0.6931471805599453"),
+    ),
+    c(
+        "logsumexp",
+        "без переполнения",
+        "logsumexp([1000.0, 1000.0])",
+        Prints("1000.6931471805599"),
+    ),
+    c(
+        "logsumexp",
+        "-inf не вносит вклада",
+        "logsumexp([-inf, 1.5])",
+        Prints("1.5"),
+    ),
+    // --- lgamma: § 4.1 ---------------------------------------------------------------
+    c("lgamma", "0 — полюс", "lgamma(0.0)", Prints("inf")),
+    c("lgamma", "-0.0 — полюс", "lgamma(-0.0)", Prints("inf")),
+    c("lgamma", "inf", "lgamma(inf)", Prints("inf")),
+    c("lgamma", "Γ(1) = 1", "lgamma(1.0)", Prints("0.0")),
+    c("lgamma", "Γ(2) = 1", "lgamma(2.0)", Prints("0.0")),
+    // Ланцош (g = 7), которым пользуются распределения (§ 4.1): точные значения —
+    // 0.5723649429247001 и 12.801827480081469, приближение отстоит от них на несколько ulp.
+    c(
+        "lgamma",
+        "Γ(½) = √π",
+        "lgamma(0.5)",
+        Prints("0.5723649429246995"),
+    ),
+    c(
+        "lgamma",
+        "ln 9!",
+        "lgamma(10.0)",
+        Prints("12.801827480081474"),
+    ),
+    c(
+        "lgamma",
+        "наименьшее субнормальное — около -ln x, не inf",
+        "lgamma(5e-324)",
+        Prints("744.4400719213812"),
+    ),
+    c(
+        "lgamma",
+        "1e-300 — около -ln x, не inf",
+        "lgamma(1e-300)",
+        Prints("690.7755278982137"),
+    ),
+    c(
+        "lgamma",
+        "отрицательное",
+        "lgamma(-1.0)",
+        Fails(UNDEFINED, "`lgamma` от отрицательного числа: -1.0"),
+    ),
+    c(
+        "lgamma",
+        "отрицательное нецелое",
+        "lgamma(-0.5)",
+        Fails(UNDEFINED, "`lgamma` от отрицательного числа: -0.5"),
+    ),
+    c(
+        "lgamma",
+        "-inf",
+        "lgamma(-inf)",
+        Fails(UNDEFINED, "`lgamma` от отрицательного числа: -inf"),
+    ),
+    // --- div_floor, mod_floor: § 4.1, ошибки — K0501, как у / и % -------------------
+    c(
+        "div_floor",
+        "вниз, не к нулю",
+        "div_floor(-5, 2)",
+        Prints("-3"),
+    ),
+    c("div_floor", "положительные", "div_floor(5, 2)", Prints("2")),
+    c(
+        "div_floor",
+        "отрицательный делитель",
+        "div_floor(5, -2)",
+        Prints("-3"),
+    ),
+    c(
+        "div_floor",
+        "оба отрицательные",
+        "div_floor(-5, -2)",
+        Prints("2"),
+    ),
+    c("div_floor", "нацело", "div_floor(-6, 2)", Prints("-3")),
+    c("div_floor", "0", "div_floor(0, -3)", Prints("0")),
+    c(
+        "div_floor",
+        "i64::MIN / 1",
+        "div_floor(-9223372036854775807 - 1, 1)",
+        Prints("-9223372036854775808"),
+    ),
+    c(
+        "div_floor",
+        "i64::MIN / 2 нацело",
+        "div_floor(-9223372036854775807 - 1, 2)",
+        Prints("-4611686018427387904"),
+    ),
+    c(
+        "div_floor",
+        "делитель 0",
+        "div_floor(5, 0)",
+        Fails(ARITHMETIC, "`div_floor(5, 0)`: деление на ноль"),
+    ),
+    c(
+        "div_floor",
+        "i64::MIN / -1",
+        "div_floor(-9223372036854775807 - 1, -1)",
+        Fails(
+            ARITHMETIC,
+            "переполнение Int: `div_floor(-9223372036854775808, -1)`",
+        ),
+    ),
+    c(
+        "mod_floor",
+        "знак делителя +",
+        "mod_floor(-5, 3)",
+        Prints("1"),
+    ),
+    c(
+        "mod_floor",
+        "знак делителя -",
+        "mod_floor(5, -3)",
+        Prints("-1"),
+    ),
+    c("mod_floor", "положительные", "mod_floor(5, 3)", Prints("2")),
+    c(
+        "mod_floor",
+        "оба отрицательные",
+        "mod_floor(-5, -3)",
+        Prints("-2"),
+    ),
+    c("mod_floor", "нацело", "mod_floor(-6, 3)", Prints("0")),
+    c(
+        "mod_floor",
+        "i64::MIN, -1 — остаток есть",
+        "mod_floor(-9223372036854775807 - 1, -1)",
+        Prints("0"),
+    ),
+    c(
+        "mod_floor",
+        "i64::MIN, 3",
+        "mod_floor(-9223372036854775807 - 1, 3)",
+        Prints("1"),
+    ),
+    c(
+        "mod_floor",
+        "i64::MAX, -2",
+        "mod_floor(9223372036854775807, -2)",
+        Prints("-1"),
+    ),
+    c(
+        "mod_floor",
+        "делитель 0",
+        "mod_floor(5, 0)",
+        Fails(ARITHMETIC, "`mod_floor(5, 0)`: остаток от деления на ноль"),
+    ),
+    // --- sort: § 4.1, § 3.4 ----------------------------------------------------------
+    c("sort", "Int", "sort([3, 1, 2])", Prints("[1, 2, 3]")),
+    c(
+        "sort",
+        "Int на границах Int",
+        "sort([9223372036854775807, -9223372036854775807 - 1, 0])",
+        Prints("[-9223372036854775808, 0, 9223372036854775807]"),
+    ),
+    c("sort", "пустой", "sort(empty)", Prints("[]")),
+    c(
+        "sort",
+        "нули равны — порядок [0.0, -0.0] сохраняется",
+        "sort([0.0, -0.0])",
+        Prints("[0.0, -0.0]"),
+    ),
+    c(
+        "sort",
+        "нули равны — порядок [-0.0, 0.0] сохраняется",
+        "sort([-0.0, 0.0])",
+        Prints("[-0.0, 0.0]"),
+    ),
+    c(
+        "sort",
+        "нули среди других чисел",
+        "sort([2.0, 0.0, -1.0, -0.0, 1.0])",
+        Prints("[-1.0, 0.0, -0.0, 1.0, 2.0]"),
+    ),
+    c(
+        "sort",
+        "-inf и inf по краям",
+        "sort([inf, 1.0, -inf, -1.0])",
+        Prints("[-inf, -1.0, 1.0, inf]"),
+    ),
+    c(
+        "sort",
+        "устойчивость на равных",
+        "sort([1.0, 0.0, 1.0, -0.0, 0.0])",
+        Prints("[0.0, -0.0, 0.0, 1.0, 1.0]"),
+    ),
+    c(
+        "sort",
+        "не число — ошибка типа",
+        "sort([\"b\", \"a\"])",
+        Fails("K0205", "не числовой"),
+    ),
 ];
 
 fn program(cell: &Cell) -> String {
@@ -537,3 +1047,92 @@ fn internal_numbers_are_undefined_where_they_arise() {
     }
     assert!(wrong.is_empty(), "{}", wrong.join("\n"));
 }
+
+/// Числовые функции prelude (§ 4.1, § 4.2). `div_floor`/`mod_floor` здесь явно: в их
+/// сигнатуре только `Int`, и по типу их не отличить от `len` или `range`.
+const NUMERIC: &[&str] = &[
+    "to_float",
+    "abs",
+    "min",
+    "max",
+    "floor",
+    "round",
+    "ceil",
+    "trunc",
+    "clamp",
+    "exp",
+    "log",
+    "log1p",
+    "expm1",
+    "log2",
+    "log10",
+    "sqrt",
+    "pow",
+    "sigmoid",
+    "logit",
+    "logsumexp",
+    "lgamma",
+    "div_floor",
+    "mod_floor",
+    "sum",
+    "sort",
+];
+
+/// § 6: у каждой числовой функции prelude есть ячейки. Числовой считается и функция
+/// из `NUMERIC`, и любая функция prelude с `Float` или `N: Num` в сигнатуре, кроме
+/// распределений и запросов к ним (у них свои матрицы, `matrix.rs` и `points.rs`).
+#[test]
+fn every_numeric_builtin_has_cells() {
+    let checker_enums =
+        std::collections::HashMap::from([("Strategy".to_string(), 0), ("Option".to_string(), 1)]);
+    let all = builtins(&checker_enums);
+    let mut missing = Vec::new();
+    for name in NUMERIC {
+        assert!(
+            all.iter().any(|b| b.name == *name),
+            "`{name}` нет в prelude"
+        );
+    }
+    for b in &all {
+        let ty = format!("{:?}", b.scheme.ty);
+        let numeric = b.kind == BuiltinKind::Function
+            && !ty.contains("Dist(")
+            && (ty.contains("Float") || b.scheme.gens.iter().any(|(_, g)| g.num));
+        if (numeric || NUMERIC.contains(&b.name)) && !CELLS.iter().any(|c| c.op == b.name) {
+            missing.push(b.name);
+        }
+    }
+    assert!(missing.is_empty(), "нет ячеек для: {missing:?}");
+}
+
+/// § 6: `sort` на 100 000 элементов — без переполнения стека, по возрастанию и
+/// устойчиво (нули с разными знаками сохраняют исходный порядок).
+#[test]
+fn sort_handles_a_hundred_thousand_elements() {
+    let cases = [
+        (
+            "let s = sort(reverse(range(0, 100000)))\nprint((head(s), last(s), len(s)))",
+            "(0, 99999, 100000)",
+        ),
+        (
+            "let s = sort(map(reverse(range(0, 100000)), |i| to_float(i)))\n\
+             print((head(s), last(s)))",
+            "(0.0, 99999.0)",
+        ),
+        (
+            "let s = sort(map(range(0, 100000), |i| if i % 2 == 0 { -0.0 } else { 0.0 }))\n\
+             print(take(s, 4))\nprint(last(s))",
+            "[-0.0, 0.0, -0.0, 0.0]\n0.0",
+        ),
+        // Новый список; исходный не меняется.
+        (
+            "let xs = [3.0, 1.0, 2.0]\nlet s = sort(xs)\nprint(xs)\nprint(s)",
+            "[3.0, 1.0, 2.0]\n[1.0, 2.0, 3.0]",
+        ),
+    ];
+    for (src, want) in cases {
+        let got =
+            crate::support::run(&format!("{src}\n")).unwrap_or_else(|e| panic!("{src}: {e:?}"));
+        assert_eq!(got, format!("{want}\n"), "{src}");
+    }
+}
diff --git a/crates/kestrel-types/tests/prelude.rs b/crates/kestrel-types/tests/prelude.rs
index 6e7e34a010066f028a11e9d4b221d17f0a64ccb0..d536313b7253942612d0d15767a7f513c9d6f65b 100644
--- a/crates/kestrel-types/tests/prelude.rs
+++ b/crates/kestrel-types/tests/prelude.rs
@@ -47,7 +47,7 @@ fn every_builtin_signature_builds_and_names_are_unique() {
     let all = builtins(&strategy());
     let names: HashSet<&str> = all.iter().map(|b| b.name).collect();
     assert_eq!(names.len(), all.len(), "duplicate builtin name");
-    assert_eq!(all.len(), 66);
+    assert_eq!(all.len(), 80);
 }
 
 #[test]
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-infer --test conformance`
Expected: FAIL — ячейки `numbers` и `lists` отвергнуты с `K0101` (функций ещё нет), `every_numeric_builtin_has_cells` не находит функций.

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-core/src/lower.rs b/crates/kestrel-core/src/lower.rs
index c8be59d96c0194b203ad71d4f063147349c25f32..486cdd83c5425f428222e1341901262bfe498731 100644
--- a/crates/kestrel-core/src/lower.rs
+++ b/crates/kestrel-core/src/lower.rs
@@ -32,8 +32,8 @@ type Binds = Vec<(String, Comp)>;
 enum Lowering {
     /// One primitive for every type.
     Op(PrimOp),
-    /// Chosen by the type of the first argument (`abs`, `min`, `max`) or of its
-    /// elements (`sum`).
+    /// Chosen by the type of the first argument (`abs`, `min`, `max`, `clamp`) or
+    /// of its elements (`sum`, `sort`).
     NumOp {
         int: PrimOp,
         float: PrimOp,
@@ -726,6 +726,19 @@ impl<'a> Lowerer<'a> {
             "log" => Lowering::Op(PrimOp::Log),
             "sqrt" => Lowering::Op(PrimOp::Sqrt),
             "pow" => Lowering::Op(PrimOp::Pow),
+            "ceil" => Lowering::Op(PrimOp::Ceil),
+            "trunc" => Lowering::Op(PrimOp::Trunc),
+            "clamp" => num(PrimOp::IntClamp, PrimOp::FloatClamp),
+            "log1p" => Lowering::Op(PrimOp::Log1p),
+            "expm1" => Lowering::Op(PrimOp::Expm1),
+            "log2" => Lowering::Op(PrimOp::Log2),
+            "log10" => Lowering::Op(PrimOp::Log10),
+            "sigmoid" => Lowering::Op(PrimOp::Sigmoid),
+            "logit" => Lowering::Op(PrimOp::Logit),
+            "logsumexp" => Lowering::Op(PrimOp::Logsumexp),
+            "lgamma" => Lowering::Op(PrimOp::Lgamma),
+            "div_floor" => Lowering::Op(PrimOp::DivFloor),
+            "mod_floor" => Lowering::Op(PrimOp::ModFloor),
             "inf" => Lowering::Const(f64::INFINITY),
             "pi" => Lowering::Const(std::f64::consts::PI),
             "len" => Lowering::Op(PrimOp::Len),
@@ -738,6 +751,11 @@ impl<'a> Lowerer<'a> {
                 float: PrimOp::FloatSum,
                 on_elem: true,
             },
+            "sort" => Lowering::NumOp {
+                int: PrimOp::IntSort,
+                float: PrimOp::FloatSort,
+                on_elem: true,
+            },
             "zip" => Lowering::Op(PrimOp::Zip),
             "head" => Lowering::Op(PrimOp::Head),
             "tail" => Lowering::Op(PrimOp::Tail),
diff --git a/crates/kestrel-core/src/prim.rs b/crates/kestrel-core/src/prim.rs
index e236e83d1cc43d07fb8986970263b3c233e6e563..2e1105ec4e2637616cb757247567f16c2d789091 100644
--- a/crates/kestrel-core/src/prim.rs
+++ b/crates/kestrel-core/src/prim.rs
@@ -47,11 +47,27 @@ pub enum PrimOp {
     Log,
     Sqrt,
     Pow,
+    Ceil,
+    Trunc,
+    IntClamp,
+    FloatClamp,
+    Log1p,
+    Expm1,
+    Log2,
+    Log10,
+    Sigmoid,
+    Logit,
+    Logsumexp,
+    Lgamma,
+    DivFloor,
+    ModFloor,
     // Lists.
     Len,
     Range,
     IntSum,
     FloatSum,
+    IntSort,
+    FloatSort,
     Zip,
     Head,
     Tail,
@@ -138,10 +154,26 @@ impl PrimOp {
             Log => "log",
             Sqrt => "sqrt",
             Pow => "pow",
+            Ceil => "ceil",
+            Trunc => "trunc",
+            IntClamp => "int_clamp",
+            FloatClamp => "float_clamp",
+            Log1p => "log1p",
+            Expm1 => "expm1",
+            Log2 => "log2",
+            Log10 => "log10",
+            Sigmoid => "sigmoid",
+            Logit => "logit",
+            Logsumexp => "logsumexp",
+            Lgamma => "lgamma",
+            DivFloor => "div_floor",
+            ModFloor => "mod_floor",
             Len => "len",
             Range => "range",
             IntSum => "int_sum",
             FloatSum => "float_sum",
+            IntSort => "int_sort",
+            FloatSort => "float_sort",
             Zip => "zip",
             Head => "head",
             Tail => "tail",
diff --git a/crates/kestrel-machine/src/libm_corpus.rs b/crates/kestrel-machine/src/libm_corpus.rs
index cca45491fcf3b36ad80ac5d40921191e1a6127fe..e473b99d4cd230a2c7d70a381bc609b5963999bb 100644
--- a/crates/kestrel-machine/src/libm_corpus.rs
+++ b/crates/kestrel-machine/src/libm_corpus.rs
@@ -304,11 +304,11 @@ log10(-0.5) = NaN
 log10(-1.0) = NaN
 log10(-2.0) = NaN
 log10(-1.7976931348623157e308) = NaN
-lgamma(5e-324) = 0x7ff0000000000000
-lgamma(2.2250738585072014e-308) = 0x7ff0000000000000
-lgamma(1e-300) = 0x7ff0000000000000
-lgamma(1e-10) = 0x4037069e293f0ce5
-lgamma(0.3) = 0x3ff188637a6c4198
+lgamma(5e-324) = 0x40874385446d71c3
+lgamma(2.2250738585072014e-308) = 0x4086232bdd7abcd2
+lgamma(1e-300) = 0x4085963447f87fb5
+lgamma(1e-10) = 0x4037069e2aa26ae4
+lgamma(0.3) = 0x3ff188637a6c4199
 lgamma(0.5) = 0x3fe250d048e7a1b8
 lgamma(0.9999999999999999) = 0x0000000000000000
 lgamma(1.0) = 0x0000000000000000
diff --git a/crates/kestrel-machine/src/num.rs b/crates/kestrel-machine/src/num.rs
index d688154842696c70e125414b5be17b1a6c66d269..b5b737407cd6127e99c0b2f6372d1f05d60a6879 100644
--- a/crates/kestrel-machine/src/num.rs
+++ b/crates/kestrel-machine/src/num.rs
@@ -6,13 +6,22 @@ use crate::error::Undefined;
 
 /// `log(Γ(x))` for `x > 0` — Lanczos approximation, g = 7, 9 coefficients.
 ///
-/// Distribution parameters are validated before a `Dist` exists, so `x` is
-/// always positive and the reflection formula is not needed.
+/// Distribution parameters are validated before a `Dist` exists, and the prelude
+/// `lgamma` answers `±0` and negative arguments itself (stage 2 spec § 4.1), so `x`
+/// is always positive and the reflection formula is not needed.
 pub fn lgamma(x: f64) -> f64 {
     debug_assert!(x > 0.0, "lgamma is only defined here for x > 0");
     if x.is_infinite() {
         return f64::INFINITY;
     }
+    // Below ½ the series loses `x` itself: it is evaluated at `x - 1`, and `x - 1 + 1`
+    // keeps only the bits of `x` above `2^-53`, so `lgamma(1e-10)` was off in the
+    // seventh digit and anything below `1e-16` gave `inf` (`G[1] / 0`) instead of
+    // about `-ln x`. `Γ(x) = Γ(x + 1) / x` moves the argument into `[1, 1.5)`, where
+    // the series is exact enough, and `ln x` is computed from `x` without rounding.
+    if x < 0.5 {
+        return lgamma(x + 1.0) - libm::log(x);
+    }
     // Γ(1) = Γ(2) = 1 exactly. The series is accurate but not exact there, and
     // these two points carry the binomial coefficients of small counts, where a
     // stray 1e-16 would leave an `Enumerate` table summing to just under one.
@@ -516,6 +525,33 @@ mod tests {
         assert_eq!(lgamma(f64::INFINITY), f64::INFINITY);
     }
 
+    /// Below ½ the series alone lost `x` (`lgamma(1e-10)` off in the seventh digit,
+    /// `inf` below `1e-16`); `lgamma(x + 1) - ln x` keeps it. Near zero
+    /// `lgamma(x) = -ln x - γx + O(x²)`, so `-ln x` is the reference to the last bit
+    /// once `γx` is below half an ulp of it.
+    #[test]
+    fn lgamma_keeps_tiny_arguments() {
+        for x in [5e-324, f64::MIN_POSITIVE, 1e-300, 1e-20] {
+            assert_eq!(lgamma(x), -x.ln(), "lgamma({x})");
+        }
+        // Python's `math.lgamma` (the C library's): 23.025850929882736, 1.0957979948180754.
+        let reference = [
+            (1e-10, 23.025_850_929_882_736),
+            (0.3, 1.095_797_994_818_075_4),
+        ];
+        for (x, want) in reference {
+            let got = lgamma(x);
+            assert!(
+                (got - want).abs() <= 1e-14 * want,
+                "lgamma({x}) = {got}, want {want}"
+            );
+        }
+        // Continuous across the switch at ½.
+        let below = lgamma(0.5 - f64::EPSILON / 4.0);
+        let at = lgamma(0.5);
+        assert!((below - at).abs() < 1e-14, "{below} vs {at}");
+    }
+
     /// The Stirling branch must join the Lanczos branch smoothly.
     #[test]
     fn lgamma_branches_agree_at_the_switch() {
diff --git a/crates/kestrel-machine/src/prim.rs b/crates/kestrel-machine/src/prim.rs
index c326aaea22896b72b4c68a0cb0b6b2cb16abc6ad..21b59d31834d0966394dba352863b4b32d97920f 100644
--- a/crates/kestrel-machine/src/prim.rs
+++ b/crates/kestrel-machine/src/prim.rs
@@ -2,6 +2,7 @@
 //! number and the types of the arguments, and lowering has already chosen the
 //! `Int` or the `Float` variant, so nothing here dispatches on a type.
 
+use std::fmt;
 use std::io::Write;
 use std::rc::Rc;
 
@@ -10,6 +11,7 @@ use kestrel_syntax::Span;
 
 use crate::dist::{BuildError, Builtin, Dist};
 use crate::error::{RuntimeError, Undefined, codes};
+use crate::num;
 use crate::value::{NotNan, Value, ValueList, print_value, values_equal};
 
 type Res<'p> = Result<Value<'p>, RuntimeError>;
@@ -36,8 +38,9 @@ pub fn eval<'p>(
             format!("`{a:?} {sign} {b:?}` не определено")
         })
     };
-    // `floor`/`round` into `Int`: anything outside `[-2^63, 2^63)`, infinities
-    // included, is an `Int` overflow, never a silently different number (§ 3.1 p. 4).
+    // `floor`/`round`/`ceil`/`trunc` into `Int`: anything outside `[-2^63, 2^63)`,
+    // infinities included, is an `Int` overflow, never a silently different number
+    // (§ 3.1 p. 4).
     let to_int = |name: &str, x: f64, r: f64| -> Res<'p> {
         // `2^63` is exact in `f64`, so both bounds are; `i64::MAX as f64` rounds up to
         // `2^63` itself, which is why the upper bound is strict.
@@ -120,6 +123,15 @@ pub fn eval<'p>(
             let x = float_of(&args[0]);
             to_int("round", x, x.round())
         }
+        Ceil => {
+            let x = float_of(&args[0]);
+            to_int("ceil", x, x.ceil())
+        }
+        // Towards zero.
+        Trunc => {
+            let x = float_of(&args[0]);
+            to_int("trunc", x, x.trunc())
+        }
         IntAbs => int(int_of(&args[0]).checked_abs().ok_or_else(overflow)?),
         // `abs(-0.0) = 0.0`, `abs(-inf) = inf`.
         FloatAbs => Ok(Value::Float(
@@ -168,6 +180,142 @@ pub fn eval<'p>(
                 )
             })
         }
+        // `lo` when `x < lo`, `hi` when `x > hi`, otherwise the argument `x` itself, so
+        // `clamp(-0.0, 0.0, 1.0) = -0.0`. Bounds that cross have no answer (§ 3.5).
+        IntClamp => {
+            let (x, lo, hi) = (int_of(&args[0]), int_of(&args[1]), int_of(&args[2]));
+            if lo > hi {
+                return Err(Undefined(clamp_crossed(x, lo, hi)).at(span));
+            }
+            int(if x < lo {
+                lo
+            } else if x > hi {
+                hi
+            } else {
+                x
+            })
+        }
+        FloatClamp => {
+            let (x, lo, hi) = (float_of(&args[0]), float_of(&args[1]), float_of(&args[2]));
+            if lo > hi {
+                return Err(Undefined(clamp_crossed(x, lo, hi)).at(span));
+            }
+            Ok(if x < lo {
+                args[1].clone()
+            } else if x > hi {
+                args[2].clone()
+            } else {
+                args[0].clone()
+            })
+        }
+        // `log1p(-1.0) = -inf`; below `-1` there is no answer.
+        Log1p => {
+            let x = float_of(&args[0]);
+            defined(libm::log1p(x), &|| {
+                format!("`log1p` от числа меньше -1: {x:?}")
+            })
+        }
+        // `expm1(-inf) = -1.0`, `expm1(inf) = inf`: always a number.
+        Expm1 => Ok(Value::Float(
+            NotNan::new(libm::expm1(float_of(&args[0]))).expect("`expm1` of a number is a number"),
+        )),
+        Log2 => {
+            let x = float_of(&args[0]);
+            defined(libm::log2(x), &|| {
+                format!("`log2` от отрицательного числа: {x:?}")
+            })
+        }
+        Log10 => {
+            let x = float_of(&args[0]);
+            defined(libm::log10(x), &|| {
+                format!("`log10` от отрицательного числа: {x:?}")
+            })
+        }
+        // `exp` of a non-positive number only, so it never overflows: `1 / (1 + e^-x)`
+        // for `x ≥ 0`, `e^x / (1 + e^x)` below. `sigmoid(±inf)` is `1.0`/`0.0`.
+        Sigmoid => {
+            let x = float_of(&args[0]);
+            let y = if x >= 0.0 {
+                1.0 / (1.0 + libm::exp(-x))
+            } else {
+                let e = libm::exp(x);
+                e / (1.0 + e)
+            };
+            Ok(Value::Float(
+                NotNan::new(y).expect("`sigmoid` of a number is a number"),
+            ))
+        }
+        // `log(p) - log1p(-p)`: `logit(0) = -inf`, `logit(1) = inf`; outside `[0, 1]`
+        // one of the two logarithms has no answer.
+        Logit => {
+            let p = float_of(&args[0]);
+            defined(libm::log(p) - libm::log1p(-p), &|| {
+                format!("`logit` от числа вне [0, 1]: {p:?}")
+            })
+        }
+        // `m + log(Σ exp(xᵢ - m))`, summed left to right; `-inf` for an empty list or
+        // when every term is `-inf`, `inf` when one is `inf` (§ 4.1). Without `NaN`
+        // among the terms it is always a number.
+        Logsumexp => {
+            let xs: Vec<f64> = list_of(&args[0]).iter().map(float_of).collect();
+            Ok(Value::Float(
+                NotNan::new(num::logsumexp(&xs)).expect("`logsumexp` of numbers is a number"),
+            ))
+        }
+        // The Lanczos `lgamma` the distributions use (§ 4.1): `±0` is a pole, so
+        // `inf`; a negative argument is outside what it covers.
+        Lgamma => {
+            let x = float_of(&args[0]);
+            let y = if x == 0.0 {
+                f64::INFINITY
+            } else if x < 0.0 {
+                f64::NAN
+            } else {
+                num::lgamma(x)
+            };
+            defined(y, &|| format!("`lgamma` от отрицательного числа: {x:?}"))
+        }
+        // Rounded down, unlike `/`: `div_floor(-5, 2) = -3`. The same refusals as `/`.
+        DivFloor => {
+            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
+            if b == 0 {
+                return Err(err(
+                    &format!("`div_floor({a}, 0)`: деление на ноль"),
+                    codes::ARITHMETIC,
+                ));
+            }
+            let q = a.checked_div(b).ok_or_else(|| {
+                err(
+                    &format!("переполнение Int: `div_floor({a}, {b})`"),
+                    codes::ARITHMETIC,
+                )
+            })?;
+            // A remainder whose sign differs from the divisor's means `q` was
+            // rounded up towards zero.
+            int(if a % b != 0 && (a < 0) != (b < 0) {
+                q - 1
+            } else {
+                q
+            })
+        }
+        // The sign of the divisor: `mod_floor(-5, 3) = 1`, `mod_floor(5, -3) = -1`.
+        // `mod_floor(i64::MIN, -1) = 0` — the remainder exists even though the
+        // quotient overflows, so it is computed without the quotient.
+        ModFloor => {
+            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
+            if b == 0 {
+                return Err(err(
+                    &format!("`mod_floor({a}, 0)`: остаток от деления на ноль"),
+                    codes::ARITHMETIC,
+                ));
+            }
+            let r = a.wrapping_rem(b);
+            int(if r != 0 && (r < 0) != (b < 0) {
+                r + b
+            } else {
+                r
+            })
+        }
 
         // --- lists ---------------------------------------------------------
         Len => int(list_of(&args[0]).len() as i64),
@@ -192,6 +340,22 @@ pub fn eval<'p>(
                 .fold(0.0, |acc, x| acc + x),
             &|| "`sum` не определена: в списке есть и `inf`, и `-inf`".to_string(),
         ),
+        // Ascending and stable: equal elements — the two zeros among them (§ 3.4) —
+        // keep their order and their signs. `sort_by` is an iterative merge sort,
+        // so a long list cannot overflow the stack.
+        IntSort => {
+            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
+            items.sort_by_key(int_of);
+            Ok(Value::List(items.into_iter().collect()))
+        }
+        FloatSort => {
+            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
+            items.sort_by_key(|v| match v {
+                Value::Float(x) => *x,
+                _ => unreachable!("the type checker guarantees a Float"),
+            });
+            Ok(Value::List(items.into_iter().collect()))
+        }
         Zip => {
             let items: Vec<Value> = list_of(&args[0])
                 .iter()
@@ -531,6 +695,11 @@ fn statistic<'p>(d: &Dist<'p>, query: &str, x: f64, program: &Program, span: Spa
         .map_err(|e: Undefined| e.at(span))
 }
 
+/// The K0514 message of `clamp` whose bounds cross.
+fn clamp_crossed(x: impl fmt::Debug, lo: impl fmt::Debug, hi: impl fmt::Debug) -> String {
+    format!("`clamp({x:?}, {lo:?}, {hi:?})` не определено: нижняя граница больше верхней")
+}
+
 /// `-x`: negation never makes a `NaN` out of a number.
 fn negate<'p>(v: &Value<'p>) -> NotNan {
     NotNan::new(-float_of(v)).expect("the negation of a number is a number")
diff --git a/crates/kestrel-types/src/prelude.rs b/crates/kestrel-types/src/prelude.rs
index f708e730d881ef065c8cdbb4d39c63b1520078e4..0afa0a4096c40ca37496494e4a23f45fc9a778ad 100644
--- a/crates/kestrel-types/src/prelude.rs
+++ b/crates/kestrel-types/src/prelude.rs
@@ -88,6 +88,19 @@ const TABLE: &[(&str, &str, &str, BuiltinKind)] = &[
     ("log", "", "(Float) -> Float", Function),
     ("sqrt", "", "(Float) -> Float", Function),
     ("pow", "", "(Float, Float) -> Float", Function),
+    ("ceil", "", "(Float) -> Int", Function),
+    ("trunc", "", "(Float) -> Int", Function),
+    ("clamp", "N: Num", "(N, N, N) -> N", Function),
+    ("log1p", "", "(Float) -> Float", Function),
+    ("expm1", "", "(Float) -> Float", Function),
+    ("log2", "", "(Float) -> Float", Function),
+    ("log10", "", "(Float) -> Float", Function),
+    ("sigmoid", "", "(Float) -> Float", Function),
+    ("logit", "", "(Float) -> Float", Function),
+    ("logsumexp", "", "(List<Float>) -> Float", Function),
+    ("lgamma", "", "(Float) -> Float", Function),
+    ("div_floor", "", "(Int, Int) -> Int", Function),
+    ("mod_floor", "", "(Int, Int) -> Int", Function),
     ("inf", "", "Float", Constant),
     ("pi", "", "Float", Constant),
     ("len", "T", "(List<T>) -> Int", Function),
@@ -96,6 +109,7 @@ const TABLE: &[(&str, &str, &str, BuiltinKind)] = &[
     ("filter", "A", "(List<A>, (A) -> Bool) -> List<A>", Function),
     ("fold", "A, B", "(List<A>, B, (B, A) -> B) -> B", Function),
     ("sum", "N: Num", "(List<N>) -> N", Function),
+    ("sort", "N: Num", "(List<N>) -> List<N>", Function),
     (
         "zip",
         "A, B",
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "feat: add the stage 2 numeric prelude functions"
```

### Task 5: README и golden-программа логит-регрессии

Спецификация § 3.1 п. 7 и § 6. Golden-программа `logit_regression` обновляет оценку в логит-пространстве, считает правдоподобия логистической регрессии на сетке и нормирует их `logsumexp`; `Enumerate` на той же сетке совпадает с ней до ~1e-16, так что вывод проверяет сам себя. README: список числовых функций, правило «`NaN` в языке не существует» и абзац о несовместимом изменении. `examples/feature_update.ksr` не переводится в логит-пространство: входы 0 и 1 стали бы `±inf`, а их смесь — `K0514`, так что вывод перестал бы быть осмысленным.

**Files:**
- Code: `README.md`
- Test: `crates/kestrel-cli/tests/programs/logit_regression.expected`
- Test: `crates/kestrel-cli/tests/programs/logit_regression.ksr`

**Interfaces:**
- Consumes: всё из задач 1–4.
- Produces: golden-программа, раздел README.

- [ ] **Step 1: Применить изменения**

У задачи нет красного шага: golden-программа проверяет функции, уже добавленные задачей 4, а README — документация.

```diff
diff --git a/README.md b/README.md
index 04b525dac4ffcfd7bd42acf97b57e67c73cf3c58..24b37a3a812f8ebde8a2b7dddcff3d8dad78f0d3 100644
--- a/README.md
+++ b/README.md
@@ -178,8 +178,41 @@ print(unwrap_or(lookup(table, "drone"), 0.9))   // 0.9
 теперь встроенные: программа, которая сама объявляет функцию, enum, запись или
 конструктор с таким именем, получает `K0102`.
 
-Числами можно оперировать с помощью `abs`, `min`, `max`, `floor`,
-`round`, `exp`, `log`, `sqrt` и `pow`.
+Числами можно оперировать с помощью `abs`, `min`, `max`, `clamp`, `floor`,
+`round`, `ceil`, `trunc`, `exp`, `expm1`, `log`, `log1p`, `log2`, `log10`,
+`sqrt`, `pow`, `lgamma`, `sigmoid`, `logit`, `div_floor` и `mod_floor`; над
+списками чисел — `sum`, `sort` (по возрастанию, устойчивая) и `logsumexp`.
+`div_floor`/`mod_floor` округляют вниз (`div_floor(-5, 2) = -3`,
+`mod_floor(-5, 3) = 1`), а `/` и `%` над `Int` по-прежнему округляют к нулю.
+`sigmoid`, `logit` и `logsumexp` вычисляются в устойчивой форме, поэтому
+оценки удобно складывать в логит-пространстве:
+
+```kestrel
+let score = fold([1.2, -0.4, 0.9], logit(0.2), |acc, c| acc + c)
+print(sigmoid(score))                     // 0.5777895068857082
+print(logsumexp([-1000.0, -1000.0]))      // -999.3068528194401
+```
+
+**`NaN` в языке не существует.** Операция, результат которой по IEEE 754 был
+бы `NaN`, падает с `K0514` и называет операцию и аргументы: `0.0 / 0.0`,
+`inf - inf`, `log(-1.0)`, `sqrt(-1.0)`, `pow(-8.0, 1.0 / 3.0)`, `logit(1.5)`,
+`sum([inf, -inf])`, `clamp(x, lo, hi)` с `lo > hi`, а также неопределённое
+число внутри распределений и стратегий вывода — `K0514` прерывает весь `infer`.
+Бесконечности законны: `1.0 / 0.0 = inf`, `log(0.0) = -inf`, `exp(1000.0) = inf`.
+`floor`, `round`, `ceil` и `trunc` от бесконечности или от числа вне диапазона
+`Int` дают `K0501`, как переполнение целой арифметики. Равенство рефлексивно,
+`-0.0 == 0.0`, и в таблицах распределений нули сливаются в одну строку.
+Трансцендентные функции считаются через крейт `libm`, поэтому вывод с
+одним и тем же seed побитово совпадает на macOS aarch64 и Linux x86_64.
+
+**Несовместимое изменение.** Программа, которая раньше печатала `NaN`, теперь
+падает с `K0514`; `floor`/`round` от бесконечности или вне диапазона `Int`
+раньше молча давали `0` или `9223372036854775807`, теперь — `K0501`. Новые
+имена встроенные: своя функция или конструктор с таким именем получает
+`K0102`. Видимые мелочи: `sum([])` над `Float` печатает `0.0`; после перехода
+на `libm` некоторые числа печатаются с отличием в последний знак (например,
+вес `0.3` в таблице `Enumerate` печатается как `0.29999999999999993`);
+`lgamma` точнее при `x < 1/2`.
 
 Полноценные библиотеки `json`, `csv`, `regex` и `os` пока не реализованы.
 JSON сейчас доступен на host-границе через Native input; файловый и системный
@@ -298,7 +331,7 @@ Kestrel рассчитан на модели, которые **проще опи
 |---|---|
 | K00xx | лексер и парсер |
 | K01xx–K04xx | имена, типы, эффекты, образцы |
-| K05xx | выполнение: арифметика, списки, несравнимые значения, лимит шагов, вероятностные конструкции |
+| K05xx | выполнение: арифметика, списки, несравнимые значения, лимит шагов, вероятностные конструкции, неопределённый результат числа (`K0514`) |
 
 ```
 [K0501] Error: деление на ноль
diff --git a/crates/kestrel-cli/tests/programs/logit_regression.expected b/crates/kestrel-cli/tests/programs/logit_regression.expected
new file mode 100644
index 0000000000000000000000000000000000000000..706c4478ed094db177ea41bd745166f95eeaf349
--- /dev/null
+++ b/crates/kestrel-cli/tests/programs/logit_regression.expected
@@ -0,0 +1,11 @@
+0.3137056388801094
+0.5777895068857082
+0.3137056388801095
+-inf
+1.0
+[0.052562164368218686, 0.15249254229260167, 0.2632952625707874, 0.3384291923049809, 0.19322083846341132]
+-1.2131243567056524
+[(0.0, 0.05256216436821866), (0.5, 0.15249254229260156), (1.0, 0.26329526257078756), (2.0, 0.33842919230498103), (4.0, 0.19322083846341118)]
+-1.213124356705652
+2.116143701177053
+0.9598523495909421
diff --git a/crates/kestrel-cli/tests/programs/logit_regression.ksr b/crates/kestrel-cli/tests/programs/logit_regression.ksr
new file mode 100644
index 0000000000000000000000000000000000000000..ec396d405cffe34325fda13e26423b264dff581d
--- /dev/null
+++ b/crates/kestrel-cli/tests/programs/logit_regression.ksr
@@ -0,0 +1,61 @@
+// Логит-регрессия этапа 2: признаки складываются в логит-пространстве,
+// вероятность возвращает `sigmoid`, апостериорные веса сетки нормирует `logsumexp`.
+
+// Обновление оценки: априорная вероятность 0.2 и три вклада признаков.
+let prior = 0.2
+let contributions = [1.2, -0.4, 0.9]
+let score = fold(contributions, logit(prior), |acc, c| acc + c)
+print(score)
+print(sigmoid(score))
+print(logit(sigmoid(score)))
+
+// Края области: вероятности 0 и 1 — бесконечные логиты, не ошибка.
+print(logit(0.0))
+print(sigmoid(logit(1.0)))
+
+// Данные: признак x и наблюдённый исход y.
+let data = [(-2.0, false), (-1.0, false), (0.0, true), (0.5, false), (1.0, true), (2.0, true)]
+
+fn log_lik(points: List<(Float, Bool)>, slope: Float) -> Float {
+    fold(points, 0.0, |acc, d| {
+        let (x, y) = d
+        let p = sigmoid(slope * x)
+        acc + if y { log(p) } else { log1p(-p) }
+    })
+}
+
+// Сетка наклонов с равномерным априорным: веса нормирует `logsumexp`.
+let slopes = [0.0, 0.5, 1.0, 2.0, 4.0]
+let lls = map(slopes, |s| log_lik(data, s))
+let log_z = logsumexp(lls)
+print(map(lls, |l| exp(l - log_z)))
+print(log_z)
+
+// Тот же вопрос через `infer`: точный перебор той же сетки. Таблица совпадает
+// с весами выше, а log Z без априорного множителя 0.2 — с `logsumexp` правдоподобий.
+model regression(grid: List<Float>, points: List<(Float, Bool)>) -> Float {
+    let slope = sample(Categorical(map(grid, |s| (s, 0.2))))
+    for d in points {
+        let (x, y) = d
+        observe(Bernoulli(sigmoid(slope * x)), y)
+    }
+    slope
+}
+
+let exact = infer(Enumerate, regression(slopes, data))
+print(exact.table)
+print(exact.log_evidence - log(0.2))
+
+// Непрерывный наклон: взвешенная выборка (seed по умолчанию — 0).
+model continuous(points: List<(Float, Bool)>) -> Float {
+    let slope = sample(Normal(0.0, 3.0))
+    for d in points {
+        let (x, y) = d
+        observe(Bernoulli(sigmoid(slope * x)), y)
+    }
+    slope
+}
+
+let sampled = infer(Importance(4000), continuous(data))
+print(sampled.mean)
+print(sigmoid(sampled.mean * 1.5))   // прогноз для x = 1.5
```

- [ ] **Step 2: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 3: Commit**

```bash
git add -A
git commit -m "docs: show logit-space math and the NaN rule in README and a golden program"
```

### Task 6: Mutation gate: выжившие мутанты и моменты над бесконечностями

Спецификация § 6 (mutation gate). Прогон по диффу этапа нашёл выживших и две ошибки: среднее результата `infer` с бесконечностью давало `K0514` вместо `-inf` (компенсирующий член `compensated_sum` становился `inf - inf`), а точка нулевого веса с бесконечным значением давала `inf · 0`. Моменты результатов `infer` и `Categorical` теперь пропускают точки нулевого веса, как уже делали квантили. Выжившие закрыты тестами и выделением чистых функций (`accepts`, `marsaglia_tsang_accepts`, `in_log_space`, `tail_guess`); циклы полярного метода и Marsaglia–Tsang ограничены `MAX_REJECTIONS = 1000` (вероятность достичь — меньше 1e-660, поток случайных чисел не меняется); эквивалентные мутанты убраны переписыванием (`ln_or_neg_inf` через `max(0.0)`, `Int clamp` через `i64::clamp`, знаки в `div_floor`/`mod_floor`).

**Files:**
- Code: `crates/kestrel-infer/src/mh.rs`
- Code: `crates/kestrel-machine/src/dist.rs`
- Code: `crates/kestrel-machine/src/num.rs`
- Code: `crates/kestrel-machine/src/prim.rs`
- Code: `crates/kestrel-machine/src/value.rs`
- Test: `crates/kestrel-cli/tests/cli.rs`
- Test: `crates/kestrel-infer/tests/conformance/numbers.rs`

**Interfaces:**
- Consumes: всё из задач 1–4.
- Produces: —

- [ ] **Step 1: Написать падающие тесты**

```diff
diff --git a/crates/kestrel-cli/tests/cli.rs b/crates/kestrel-cli/tests/cli.rs
index a9c8111ef5805df8f34f24a0f0c03f1e452bf49e..e15401f61d1d2f3f5b1346de755f66f498f5e3f8 100644
--- a/crates/kestrel-cli/tests/cli.rs
+++ b/crates/kestrel-cli/tests/cli.rs
@@ -497,3 +497,23 @@ fn run_prints_an_inferred_distribution() {
     assert!(text.contains("true   0.7500"), "{text}");
     assert!(text.contains("false  0.2500"), "{text}");
 }
+
+/// `MH(n, burn)` keeps the last `n` of `burn + n` states. Checked here, small, on
+/// purpose: this binary runs before `criteria`, whose `MH(20000, 2000)` would run for
+/// hours under a chain that took `burn · n` steps, so a wrong step count fails in
+/// seconds instead of hiding behind a timeout.
+#[test]
+fn run_keeps_the_last_n_states_of_mh() {
+    let path = source_file(
+        "mh_len.ksr",
+        "model m() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nprint(len(infer(MH(4, 3), m()).samples))\n",
+    );
+    let out = kestrel(&["run", path.to_str().unwrap()]);
+    assert_eq!(
+        out.status.code(),
+        Some(0),
+        "{}",
+        String::from_utf8_lossy(&out.stderr)
+    );
+    assert_eq!(String::from_utf8(out.stdout).unwrap(), "4\n");
+}
diff --git a/crates/kestrel-infer/tests/conformance/numbers.rs b/crates/kestrel-infer/tests/conformance/numbers.rs
index 809b7f39496a05a805dcf26d5aa89eff4268625e..77363660b3fb165e2e5b1e6cc28d46fdccc0774a 100644
--- a/crates/kestrel-infer/tests/conformance/numbers.rs
+++ b/crates/kestrel-infer/tests/conformance/numbers.rs
@@ -288,6 +288,24 @@ const CELLS: &[Cell] = &[
         "Categorical([(inf, 0.5), (-inf, 0.5)]).variance",
         Fails(UNDEFINED, "`variance`"),
     ),
+    c(
+        "mean",
+        "Categorical: inf с нулевым весом не участвует",
+        "Categorical([(inf, 0.0), (1.0, 1.0)]).mean",
+        Prints("1.0"),
+    ),
+    c(
+        "variance",
+        "Categorical: -inf с нулевым весом не участвует",
+        "Categorical([(-inf, 0.0), (1.0, 1.0)]).variance",
+        Prints("0.0"),
+    ),
+    c(
+        "mean",
+        "Categorical: inf с положительным весом решает среднее",
+        "Categorical([(inf, 0.25), (1.0, 0.75)]).mean",
+        Prints("inf"),
+    ),
     c(
         "quantile",
         "Categorical с inf и -inf — квантиль есть",
@@ -474,6 +492,12 @@ const CELLS: &[Cell] = &[
         "clamp(0.0, -0.0, 1.0)",
         Prints("0.0"),
     ),
+    c(
+        "clamp",
+        "0.0 при hi = -0.0 — сам x",
+        "clamp(0.0, -1.0, -0.0)",
+        Prints("0.0"),
+    ),
     c(
         "clamp",
         "hi = -0.0 ниже lo = 0.0 — нули равны, не ошибка",
@@ -986,6 +1010,72 @@ fn samplers_summaries_and_inference_tables_have_no_nan() {
     assert!(wrong.is_empty(), "{}", wrong.join("\n"));
 }
 
+/// Моменты результата `infer` (§ 3.1, § 3.2): `K0514` только там, где IEEE дал бы
+/// `NaN`. Бесконечность, которая может выпасть, — это и есть среднее; значение, чей вес
+/// ноль (выборку отвергло наблюдение), в моментах не участвует, как не участвует в
+/// квантиле; переполнение суммы квадратов — `inf`, а не «не определено».
+#[test]
+fn moments_of_inference_results_are_the_ieee_answers() {
+    let two = |a: &str, b: &str| {
+        format!(
+            "model m() -> Float {{\n    if sample(Bernoulli(0.5)) {{ {a} }} else {{ {b} }}\n}}\n"
+        )
+    };
+    let rejected = "model m() -> Float {\n    let x = sample(Bernoulli(0.5))\n    \
+                    observe(Bernoulli(if x { 0.0 } else { 1.0 }), true)\n    \
+                    if x { -inf } else { 1.0 }\n}\n";
+    let cases: Vec<(&str, String, Expect)> = vec![
+        (
+            "mean точного с -inf",
+            two("-inf", "1.0") + "print(infer(Enumerate, m()).mean)\n",
+            Prints("-inf"),
+        ),
+        (
+            "mean точного с inf",
+            two("inf", "1.0") + "print(infer(Enumerate, m()).mean)\n",
+            Prints("inf"),
+        ),
+        (
+            "mean выборочного с inf",
+            two("1.0", "inf") + "print(infer(Importance(20), m()).mean)\n",
+            Prints("inf"),
+        ),
+        (
+            "mean точного с inf и -inf",
+            two("inf", "-inf") + "print(infer(Enumerate, m()).mean)\n",
+            Fails(UNDEFINED, "`mean` от точного распределения"),
+        ),
+        (
+            "variance точного с inf — inf - inf",
+            two("inf", "1.0") + "print(infer(Enumerate, m()).variance)\n",
+            Fails(UNDEFINED, "`variance`"),
+        ),
+        (
+            "mean, когда -inf отвергнут наблюдением",
+            format!("{rejected}print(infer(Importance(20), m()).mean)\n"),
+            Prints("1.0"),
+        ),
+        (
+            "variance, когда -inf отвергнут наблюдением",
+            format!("{rejected}print(infer(Importance(20), m()).variance)\n"),
+            Prints("0.0"),
+        ),
+        (
+            "variance с переполнением квадратов",
+            two("1e200", "-1e200") + "print(infer(Enumerate, m()).variance)\n",
+            Prints("inf"),
+        ),
+    ];
+    let mut wrong = Vec::new();
+    for (class, src, expect) in &cases {
+        let got = crate::support::run(src);
+        if let Some(what) = judge(expect, &got) {
+            wrong.push(format!("{class}: {what}"));
+        }
+    }
+    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
+}
+
 /// Внутренние числа машины и стратегий (§ 3.3): `NaN`, возникший не в значении
 /// программы, — `K0514` там, где он возник, а не другой диагноз. `observe` на
 /// `Beta(MAX, MAX)` раньше давал вес `NaN`, который `logsumexp` читал как `-inf`, и
```

- [ ] **Step 2: Убедиться, что тесты падают**

Run: `cargo test -q -p kestrel-infer --test conformance`
Expected: FAIL — `moments_of_inference_results_are_the_ieee_answers` и ячейки моментов `Categorical` с бесконечностью нулевого веса получают `K0514`.

- [ ] **Step 3: Реализация**

```diff
diff --git a/crates/kestrel-infer/src/mh.rs b/crates/kestrel-infer/src/mh.rs
index aebb58afb4c8af243f528a59605d119ef80612da..9c0225ca5078c1d8c5eb151c9e252313f16ee4bf 100644
--- a/crates/kestrel-infer/src/mh.rs
+++ b/crates/kestrel-infer/src/mh.rs
@@ -181,11 +181,17 @@ impl<'p> Driver<'p, '_, '_> {
         let current_gamma = trace.log_gamma().map_err(|e| e.at(span))?;
         let log_alpha = log_acceptance(proposed_gamma, current_gamma, log_q_rev, log_q_fwd)
             .map_err(|e| e.at(span))?;
-        let accept = log_alpha >= 0.0 || libm::log(unit(rng)) < log_alpha;
-        Ok(accept.then_some((value, proposed)))
+        Ok(accepts(log_alpha, || unit(rng)).then_some((value, proposed)))
     }
 }
 
+/// Metropolis–Hastings acceptance: certain when `log α ≥ 0`, without drawing; otherwise
+/// a uniform is drawn and the proposal accepted when `ln u < log α` — strictly, so `u = α`
+/// rejects, as `u < α` does in the textbook form.
+fn accepts(log_alpha: f64, draw: impl FnOnce() -> f64) -> bool {
+    log_alpha >= 0.0 || libm::log(draw()) < log_alpha
+}
+
 /// The log acceptance ratio `log γ(x') − log γ(x) + log q_rev − log q_fwd`, or K0514
 /// when it has no value.
 ///
@@ -307,6 +313,17 @@ mod tests {
         values.into_iter().map(|v| (v, log_w)).collect()
     }
 
+    /// Acceptance is certain at `log α ≥ 0` and then draws nothing, so the stream of
+    /// the chain does not move; below, it is `ln u < log α`, strict at the boundary.
+    #[test]
+    fn acceptance_is_strict_and_draws_only_when_uncertain() {
+        assert!(accepts(0.0, || unreachable!("no draw at log α = 0")));
+        assert!(accepts(2.0, || unreachable!("no draw at log α > 0")));
+        assert!(!accepts(libm::log(0.5), || 0.5));
+        assert!(accepts(libm::log(0.5), || 0.25));
+        assert!(!accepts(libm::log(0.5), || 0.75));
+    }
+
     /// The acceptance ratio is the arithmetic of § 7.1, and an undefined one is K0514
     /// naming every term — never a `NaN` that rejects the proposal because every
     /// comparison with it is false (stage 2 spec § 3.3). Programs cannot reach the
diff --git a/crates/kestrel-machine/src/dist.rs b/crates/kestrel-machine/src/dist.rs
index 0d096c9bf5741814692fe8c0fb6f0467b7afbdc5..dbc999b95ebcdd0172b91c182177b3c34594f31f 100644
--- a/crates/kestrel-machine/src/dist.rs
+++ b/crates/kestrel-machine/src/dist.rs
@@ -390,10 +390,18 @@ fn below(rng: &mut dyn Rng, n: u64) -> u64 {
     }
 }
 
+/// How many rounds a rejection sampler may reject before the machine gives up on
+/// itself. Every sampler bounded by it accepts with probability above `π/4` per round,
+/// so a thousand rejections in a row has probability below `0.22¹⁰⁰⁰ ≈ 10⁻⁶⁶⁰`: reaching
+/// the bound means the sampler is broken, not unlucky, and it panics instead of
+/// spinning forever.
+const MAX_REJECTIONS: usize = 1000;
+
 /// Standard normal by the polar Box–Muller method: no tables, and only
-/// `next_u64` consumed.
+/// `next_u64` consumed. The point is taken strictly inside the unit circle and away
+/// from its centre, where `ln s / s` has no value.
 fn std_normal(rng: &mut dyn Rng) -> f64 {
-    loop {
+    for _ in 0..MAX_REJECTIONS {
         let u = 2.0 * unit(rng) - 1.0;
         let v = 2.0 * unit(rng) - 1.0;
         let s = u * u + v * v;
@@ -401,7 +409,15 @@ fn std_normal(rng: &mut dyn Rng) -> f64 {
             return u * (-2.0 * libm::log(s) / s).sqrt();
         }
     }
+    unreachable!("the polar method rejected {MAX_REJECTIONS} points in a row")
+}
+/// Whether `count_quantile` answers `q` by the log-space walk: strictly below
+/// `10⁻¹²`, the crossover its comment measures. At `10⁻¹²` itself both walks return the
+/// same `k`, so the boundary is a choice of side, and this is the side chosen.
+fn in_log_space(q: f64) -> bool {
+    q < 1e-12
 }
+
 /// The quantile of a count distribution: the smallest `k` whose cumulative
 /// probability reaches `q`.
 ///
@@ -456,7 +472,7 @@ fn count_quantile(
     };
     // A `q` this small lives where linear sums have no digits left; the log-space
     // walk answers it exactly.
-    if q < 1e-12 {
+    if in_log_space(q) {
         let log_q = libm::log(q);
         let mut log_f = log_pmf(from);
         let mut log_acc = f64::NEG_INFINITY;
@@ -728,12 +744,12 @@ impl Envelope {
     }
 
     fn g(&self, k: i64) -> f64 {
-        if k >= self.left && k <= self.right {
-            self.f_mode
-        } else if k > self.right {
+        if k > self.right {
             self.f_right * libm::pow(self.ratio_right, (k - self.right) as f64)
-        } else {
+        } else if k < self.left {
             self.f_left * libm::pow(self.ratio_left, (self.left - k) as f64)
+        } else {
+            self.f_mode
         }
     }
 
@@ -826,7 +842,7 @@ fn std_gamma(rng: &mut dyn Rng, shape: f64) -> f64 {
     }
     let d = shape - 1.0 / 3.0;
     let c = 1.0 / (9.0 * d).sqrt();
-    loop {
+    for _ in 0..MAX_REJECTIONS {
         let x = std_normal(rng);
         let v = 1.0 + c * x;
         if v <= 0.0 {
@@ -834,10 +850,17 @@ fn std_gamma(rng: &mut dyn Rng, shape: f64) -> f64 {
         }
         let v = v * v * v;
         let u = unit_open(rng);
-        if libm::log(u) < 0.5 * x * x + d - d * v + d * (libm::log(v)) {
+        if marsaglia_tsang_accepts(u, x, d, v) {
             return d * v;
         }
     }
+    unreachable!("Marsaglia–Tsang rejected {MAX_REJECTIONS} candidates in a row")
+}
+
+/// The acceptance test of Marsaglia–Tsang, `ln u < x²/2 + d − d·v + d·ln v`: strict,
+/// as the method states it, so a candidate exactly on the boundary is rejected.
+fn marsaglia_tsang_accepts(u: f64, x: f64, d: f64, v: f64) -> bool {
+    libm::log(u) < 0.5 * x * x + d - d * v + d * (libm::log(v))
 }
 
 // --- built-in operations -------------------------------------------------
@@ -852,13 +875,10 @@ fn numeric(v: &Value<'_>) -> f64 {
     }
 }
 
-/// `log(x)` that stays `-inf` instead of producing `NaN` at zero.
+/// `log(x)` of a probability or a weight: `-inf` at zero, and never `NaN` for a
+/// negative argument, which can only be a rounding residue of `1 - p`.
 fn ln_or_neg_inf(x: f64) -> f64 {
-    if x > 0.0 {
-        libm::log(x)
-    } else {
-        f64::NEG_INFINITY
-    }
+    libm::log(x.max(0.0))
 }
 
 impl<'p> Builtin<'p> {
@@ -1132,7 +1152,13 @@ impl<'p> Builtin<'p> {
     pub fn mean(&self) -> f64 {
         match self {
             Builtin::Bernoulli(p) => *p,
-            Builtin::Categorical(table) => table.iter().map(|(v, w)| numeric(v) * w).sum(),
+            // A row of weight zero cannot occur and takes no part, as in `weighted_mean`:
+            // `inf · 0` would otherwise make the mean undefined.
+            Builtin::Categorical(table) => table
+                .iter()
+                .filter(|(_, w)| *w > 0.0)
+                .map(|(v, w)| numeric(v) * w)
+                .sum(),
             Builtin::UniformInt(lo, hi) => (*lo as f64 + *hi as f64) / 2.0,
             Builtin::Binomial(n, p) => *n as f64 * p,
             Builtin::Poisson(lambda) => *lambda,
@@ -1152,6 +1178,7 @@ impl<'p> Builtin<'p> {
                 let mean = self.mean();
                 table
                     .iter()
+                    .filter(|(_, w)| *w > 0.0)
                     .map(|(v, w)| {
                         let d = numeric(v) - mean;
                         d * d * w
@@ -1714,7 +1741,13 @@ fn compensated_sum(terms: impl Iterator<Item = f64>) -> f64 {
         };
         sum = next;
     }
-    sum + compensation
+    // Once the sum is infinite the compensation is `inf - inf`: the plain sum is then
+    // the IEEE answer — the infinity, or `NaN` when both of them were added.
+    if sum.is_finite() {
+        sum + compensation
+    } else {
+        sum
+    }
 }
 
 /// The total weight, which § 7.2 says is one — and which in floating point is one only
@@ -1774,37 +1807,48 @@ fn normalized(sum: f64, total: f64) -> f64 {
 /// A conditioned-to-a-point posterior is an ordinary inference result, not a corner
 /// case, so getting it exactly right was worth that trade.
 fn weighted_mean(points: &[(Value<'_>, f64)]) -> f64 {
-    let Some((first, _)) = points.first() else {
+    // An infinity that can occur decides the mean alone: that infinity, or no number
+    // when both of them can (`inf - inf`). Shifting by an infinity would turn every
+    // difference into `NaN`, so this is answered before any shifting.
+    let occurs = |x: f64| possible(points).any(|(v, _)| v == x);
+    match (occurs(f64::INFINITY), occurs(f64::NEG_INFINITY)) {
+        (true, true) => return f64::NAN,
+        (true, false) => return f64::INFINITY,
+        (false, true) => return f64::NEG_INFINITY,
+        (false, false) => {}
+    }
+    // The first finite value, whatever its weight: an impossible point adds an exact
+    // zero to the offset, so it is as good a centre as any.
+    let Some(base) = points
+        .iter()
+        .map(|(v, _)| numeric(v))
+        .find(|x| x.is_finite())
+    else {
         return 0.0;
     };
-    let base = numeric(first);
-    if !base.is_finite() {
-        // Shifting by an infinity would turn every difference into `NaN`, and shifting
-        // by a `NaN` already is one; the plain form at least answers the infinity.
-        let sum = compensated_sum(
-            points
-                .iter()
-                .map(|(v, log_w)| numeric(v) * libm::exp(*log_w)),
-        );
-        return normalized(sum, total_weight(points));
-    }
-    let offset = compensated_sum(
-        points
-            .iter()
-            .map(|(v, log_w)| (numeric(v) - base) * libm::exp(*log_w)),
-    );
+    let offset = compensated_sum(possible(points).map(|(x, w)| (x - base) * w));
     base + normalized(offset, total_weight(points))
 }
 
 fn weighted_variance(points: &[(Value<'_>, f64)]) -> f64 {
     let mean = weighted_mean(points);
-    let sum = compensated_sum(points.iter().map(|(v, log_w)| {
-        let d = numeric(v) - mean;
-        d * d * libm::exp(*log_w)
+    let sum = compensated_sum(possible(points).map(|(x, w)| {
+        let d = x - mean;
+        d * d * w
     }));
     normalized(sum, total_weight(points))
 }
 
+/// The points that can occur, as `(value, weight)`. A point of weight zero takes no
+/// part in a moment, as it takes none in a quantile: `inf · 0` would turn a value
+/// that cannot occur — a sample the observations rejected — into `NaN`.
+fn possible<'a>(points: &'a [(Value<'_>, f64)]) -> impl Iterator<Item = (f64, f64)> + 'a {
+    points
+        .iter()
+        .map(|(v, log_w)| (numeric(v), libm::exp(*log_w)))
+        .filter(|(_, w)| *w > 0.0)
+}
+
 /// The generalized inverse CDF over weighted points: the smallest value whose
 /// cumulative weight reaches `q` (§ 6).
 fn weighted_quantile(points: &[(Value<'_>, f64)], q: f64) -> f64 {
@@ -3794,4 +3838,148 @@ mod tests {
             assert_eq!(exact.log_prob(&float(-0.0)).unwrap(), 0.0);
         }
     }
+
+    /// A generator that replays the uniforms it is given and panics past their end, so
+    /// a sampler under test can neither take more draws than the case allows nor
+    /// reject forever. Each uniform must be a multiple of `2⁻⁵³`, the grid `unit`
+    /// produces, and comes back from `unit` bit for bit.
+    struct Script(std::collections::VecDeque<u64>);
+
+    impl Script {
+        fn of(units: &[f64]) -> Script {
+            Script(
+                units
+                    .iter()
+                    .map(|u| ((u * (1u64 << 53) as f64) as u64) << 11)
+                    .collect(),
+            )
+        }
+    }
+
+    impl rand_core::TryRng for Script {
+        type Error = std::convert::Infallible;
+
+        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
+            unreachable!("the samplers draw only `next_u64`")
+        }
+
+        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
+            Ok(self
+                .0
+                .pop_front()
+                .expect("the sampler drew past its script"))
+        }
+
+        fn try_fill_bytes(&mut self, _: &mut [u8]) -> Result<(), Self::Error> {
+            unreachable!("the samplers draw only `next_u64`")
+        }
+    }
+
+    fn as_int(v: &Value<'_>) -> i64 {
+        match v {
+            Value::Int(n) => *n,
+            _ => panic!("an Int was expected"),
+        }
+    }
+
+    /// The polar method takes the point strictly inside the unit circle and away from
+    /// its centre: at `s = 0` and at `s = 1` it draws again, and the answer comes from
+    /// the next pair.
+    #[test]
+    fn the_polar_method_rejects_the_centre_and_the_circle() {
+        let want = 0.5 * (-2.0 * libm::log(0.25) / 0.25).sqrt();
+        // (0.5, 0.5) is the centre, s = 0; (0.0, 0.5) is (-1, 0), s = 1.
+        for first in [[0.5, 0.5], [0.0, 0.5]] {
+            let mut rng = Script::of(&[first[0], first[1], 0.75, 0.5]);
+            assert_eq!(std_normal(&mut rng).to_bits(), want.to_bits(), "{first:?}");
+            assert!(rng.0.is_empty(), "both pairs are drawn");
+        }
+    }
+
+    /// Marsaglia–Tsang accepts strictly below its bound: at `x = 0`, `v = 1` the bound
+    /// is `0 + d − d + 0 = 0`, so `u = 1` (`ln u = 0`) is rejected and `u = ½` is not.
+    #[test]
+    fn marsaglia_tsang_accepts_strictly_below_its_bound() {
+        assert!(!marsaglia_tsang_accepts(1.0, 0.0, 2.0, 1.0));
+        assert!(marsaglia_tsang_accepts(0.5, 0.0, 2.0, 1.0));
+        // `x²/2` raises the bound and `−d·v + d·ln v` lowers it: against ln ½ ≈ −0.69
+        // the bound is ≈ 0.46 at (x, v) = (1, 1.2) and ≈ −1.80 at (0, 3).
+        assert!(marsaglia_tsang_accepts(0.5, 1.0, 2.0, 1.2));
+        assert!(!marsaglia_tsang_accepts(0.5, 0.0, 2.0, 3.0));
+    }
+
+    /// The crossover of `count_quantile` lies strictly below `10⁻¹²`.
+    #[test]
+    fn the_log_space_walk_starts_strictly_below_the_crossover() {
+        assert!(!in_log_space(1e-12));
+        assert!(in_log_space(9.99e-13));
+        assert!(!in_log_space(0.5));
+    }
+
+    /// The envelope is the mode's height on `[left, right]`, edges included, and a
+    /// geometric tail beyond each edge. At the edges themselves the pmf is lower than at
+    /// the mode, so a tail that started one step early would be visible.
+    #[test]
+    fn the_envelope_is_flat_up_to_and_including_its_edges() {
+        let (n, p) = (40i64, 0.75);
+        let d = Builtin::binomial(n, p).unwrap();
+        let pmf = |k: i64| d.log_prob(&int(k)).unwrap().exp();
+        let ratio = move |k: i64| (n - k) as f64 * p / ((k + 1) as f64 * (1.0 - p));
+        let mode = 30;
+        let e = Envelope::new(
+            mode,
+            (n as f64 * p * (1.0 - p)).sqrt(),
+            n as f64,
+            0,
+            Some(n),
+            pmf,
+            ratio,
+        );
+        assert!(pmf(e.left) < pmf(mode) && pmf(e.right) < pmf(mode));
+        assert_eq!(e.g(e.left), pmf(mode));
+        assert_eq!(e.g(mode), pmf(mode));
+        assert_eq!(e.g(e.right), pmf(mode));
+        close(
+            e.g(e.right + 1),
+            pmf(e.right) * ratio(e.right),
+            1e-15,
+            "right tail",
+        );
+        close(
+            e.g(e.left - 1),
+            pmf(e.left) / ratio(e.left - 1),
+            1e-15,
+            "left tail",
+        );
+    }
+
+    /// A categorical draw is `u < acc`: a uniform exactly on the boundary between two
+    /// values belongs to the second.
+    #[test]
+    fn a_uniform_on_a_categorical_boundary_picks_the_next_value() {
+        let d = Builtin::categorical(&[(int(1), 1.0), (int(2), 1.0)]).unwrap();
+        assert_eq!(as_int(&d.sample(&mut Script::of(&[0.5])).unwrap()), 2);
+        assert_eq!(as_int(&d.sample(&mut Script::of(&[0.0])).unwrap()), 1);
+    }
+
+    /// A narrow `Binomial` walks outward from its mode `⌊(n + 1)p⌋`, so the smallest
+    /// uniform lands there: for `Binomial(2, 0.4)` that is `1`, the most probable count
+    /// (`⌊np⌋` would be `0`).
+    #[test]
+    fn a_narrow_binomial_walks_out_from_its_mode() {
+        let d = Builtin::binomial(2, 0.4).unwrap();
+        assert_eq!(as_int(&d.sample(&mut Script::of(&[0.0])).unwrap()), 1);
+    }
+
+    /// A sum that reaches an infinity is that infinity, not the `NaN` of its own
+    /// compensation term, and a sum of both infinities has no value.
+    #[test]
+    fn a_compensated_sum_keeps_the_ieee_infinities() {
+        let sum = |xs: &[f64]| compensated_sum(xs.iter().copied());
+        assert_eq!(sum(&[1.0, f64::INFINITY]), f64::INFINITY);
+        assert_eq!(sum(&[f64::NEG_INFINITY, 1.0]), f64::NEG_INFINITY);
+        assert_eq!(sum(&[f64::MAX, f64::MAX]), f64::INFINITY);
+        assert!(sum(&[f64::INFINITY, f64::NEG_INFINITY]).is_nan());
+        assert_eq!(sum(&[0.1, 0.2, 0.3]), 0.6);
+    }
 }
diff --git a/crates/kestrel-machine/src/num.rs b/crates/kestrel-machine/src/num.rs
index b5b737407cd6127e99c0b2f6372d1f05d60a6879..03eb7c787d8eb384a046fe5b956d2273c0a00d24 100644
--- a/crates/kestrel-machine/src/num.rs
+++ b/crates/kestrel-machine/src/num.rs
@@ -223,11 +223,7 @@ pub fn norm_inv(p: f64) -> f64 {
     if p > 0.5 {
         return -norm_inv(1.0 - p);
     }
-    // Initial guess from the tail asymptotic: with the first correction term it
-    // is already accurate to ~1e-3 even at p = 1e-300, where the plain
-    // √(-2 ln p) is off by 0.12.
-    let t = (-2.0 * libm::log(p)).sqrt();
-    let guess = -(t - (libm::log(t) + 0.5 * libm::log(std::f64::consts::TAU)) / t);
+    let guess = tail_guess(p);
     // The bracket goes around the guess rather than around the whole axis. Deep
     // in the tail the density underflows and bisection is the only tool left, and
     // bisecting (-40, 0) from there would throw the guess away — at p = 1e-315
@@ -295,6 +291,16 @@ pub fn norm_inv(p: f64) -> f64 {
     x
 }
 
+/// The initial guess of [`norm_inv`] for `p < ½`, from the tail asymptotic: with the
+/// first correction term it is already accurate to ~1e-3 even at p = 1e-300, where the
+/// plain √(-2 ln p) is off by 0.12. Only the speed of `norm_inv` depends on it — the
+/// bracketed Newton walk reaches the same root from any guess — so its accuracy is
+/// checked on its own.
+fn tail_guess(p: f64) -> f64 {
+    let t = (-2.0 * libm::log(p)).sqrt();
+    -(t - (libm::log(t) + 0.5 * libm::log(std::f64::consts::TAU)) / t)
+}
+
 /// The regularized incomplete beta function `I_x(a, b)` — the CDF of
 /// `Beta(a, b)`.
 ///
@@ -647,6 +653,42 @@ mod tests {
         assert_eq!(erfc(30.0), 0.0);
     }
 
+    /// `norm_pdf` only steers the Newton steps of `norm_inv`, which reach the same root
+    /// with any slope, so it is checked against its closed form directly.
+    #[test]
+    fn norm_pdf_matches_its_closed_form() {
+        for (x, want) in [
+            (0.0, 0.398_942_280_401_432_7),
+            (1.0, 0.241_970_724_519_143_37),
+            (-2.0, 0.053_990_966_513_188_06),
+        ] {
+            let got = norm_pdf(x);
+            assert!(
+                (got - want).abs() <= 2e-16 * want,
+                "norm_pdf({x}) = {got}, want {want}"
+            );
+        }
+    }
+
+    /// The tail guess of `norm_inv` is as close as its comment says: within 1e-3 of the
+    /// quantile from 1e-100 down, within 1e-2 already at 1e-10. A guess that loses the
+    /// correction term is off by 0.12 or more at every one of these points.
+    #[test]
+    fn the_tail_guess_is_close_to_the_quantile() {
+        for (p, want, tol) in [
+            (1e-10, -6.361_340_902_404_056, 1e-2),
+            (1e-20, -9.262340089798407, 1e-2),
+            (1e-100, -21.273453560965322, 1e-3),
+            (1e-300, -37.0470962993612, 1e-3),
+        ] {
+            let got = tail_guess(p);
+            assert!(
+                (got - want).abs() <= tol,
+                "tail_guess({p}) = {got}, want {want} ± {tol}"
+            );
+        }
+    }
+
     #[test]
     fn norm_cdf_and_inv_are_inverses() {
         let reference: [(f64, f64); 9] = [
diff --git a/crates/kestrel-machine/src/prim.rs b/crates/kestrel-machine/src/prim.rs
index 21b59d31834d0966394dba352863b4b32d97920f..473e612d7dd469660cd3edecb2d2521896f6004a 100644
--- a/crates/kestrel-machine/src/prim.rs
+++ b/crates/kestrel-machine/src/prim.rs
@@ -187,13 +187,10 @@ pub fn eval<'p>(
             if lo > hi {
                 return Err(Undefined(clamp_crossed(x, lo, hi)).at(span));
             }
-            int(if x < lo {
-                lo
-            } else if x > hi {
-                hi
-            } else {
-                x
-            })
+            // An `Int` equal to a bound is that bound, so there is no `-0.0` to keep and
+            // the standard `clamp` is exact; the crossed bounds it would panic on are
+            // refused above.
+            int(x.clamp(lo, hi))
         }
         FloatClamp => {
             let (x, lo, hi) = (float_of(&args[0]), float_of(&args[1]), float_of(&args[2]));
@@ -266,10 +263,10 @@ pub fn eval<'p>(
         // `inf`; a negative argument is outside what it covers.
         Lgamma => {
             let x = float_of(&args[0]);
-            let y = if x == 0.0 {
-                f64::INFINITY
-            } else if x < 0.0 {
+            let y = if x < 0.0 {
                 f64::NAN
+            } else if x == 0.0 {
+                f64::INFINITY
             } else {
                 num::lgamma(x)
             };
@@ -290,9 +287,10 @@ pub fn eval<'p>(
                     codes::ARITHMETIC,
                 )
             })?;
-            // A remainder whose sign differs from the divisor's means `q` was
-            // rounded up towards zero.
-            int(if a % b != 0 && (a < 0) != (b < 0) {
+            // A remainder whose sign is opposite to the divisor's means `q` was
+            // rounded up towards zero. A zero remainder has sign `0`, which is opposite
+            // to neither.
+            int(if (a % b).signum() == -b.signum() {
                 q - 1
             } else {
                 q
@@ -310,11 +308,8 @@ pub fn eval<'p>(
                 ));
             }
             let r = a.wrapping_rem(b);
-            int(if r != 0 && (r < 0) != (b < 0) {
-                r + b
-            } else {
-                r
-            })
+            // As in `div_floor`: a nonzero remainder of the opposite sign moves by `b`.
+            int(if r.signum() == -b.signum() { r + b } else { r })
         }
 
         // --- lists ---------------------------------------------------------
diff --git a/crates/kestrel-machine/src/value.rs b/crates/kestrel-machine/src/value.rs
index 9a0df5b444148eb955808dec87fffb4656cf1449..fa7bddcde9ba6ca1b6365374b784fac2dca261b9 100644
--- a/crates/kestrel-machine/src/value.rs
+++ b/crates/kestrel-machine/src/value.rs
@@ -479,6 +479,8 @@ mod tests {
             assert_eq!(n(x).cmp(&n(x)), Ordering::Equal);
         }
         assert!(n(-0.0) == n(0.0));
+        assert!(n(1.0) != n(2.0));
+        assert!(n(f64::INFINITY) != n(f64::NEG_INFINITY));
         assert_eq!(n(-0.0).cmp(&n(0.0)), Ordering::Equal);
         assert_eq!(n(0.0).partial_cmp(&n(-0.0)), Some(Ordering::Equal));
         assert_eq!(n(1.0).cmp(&n(2.0)), Ordering::Less);
@@ -511,6 +513,25 @@ mod tests {
         assert_eq!(print_value(&canonical(&fl(-0.0)), &p).unwrap(), "0.0");
         assert_eq!(print_value(&canonical(&fl(-2.0)), &p).unwrap(), "-2.0");
         assert_eq!(print_value(&canonical(&fl(0.0)), &p).unwrap(), "0.0");
+        // A constructor keeps its tag and loses the sign of its zero.
+        let tag = Tag {
+            enum_id: 0,
+            variant: 1,
+        };
+        match canonical(&Value::Ctor(tag, Rc::from(vec![fl(-0.0), fl(-1.0)]))) {
+            Value::Ctor(t, xs) => {
+                assert_eq!((t.enum_id, t.variant), (0, 1));
+                let bits: Vec<u64> = xs
+                    .iter()
+                    .map(|x| match x {
+                        Value::Float(x) => x.get().to_bits(),
+                        _ => panic!("floats only"),
+                    })
+                    .collect();
+                assert_eq!(bits, [0.0f64.to_bits(), (-1.0f64).to_bits()]);
+            }
+            _ => panic!("a constructor stays a constructor"),
+        }
     }
 
     /// One value of every `Value` variant — plus a tuple, a constructor and a list
```

- [ ] **Step 4: Проверить**

Run: `cargo fmt --all --check && cargo clippy -q --all-targets -- -D warnings && cargo test -q --no-fail-fast`
Expected: PASS — `fmt` и `clippy` без замечаний, все тесты зелёные.

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "test: close stage 2 mutation survivors and fix moments over infinities"
```

## После задач

- [ ] Статистические тесты: `cargo test --release --workspace -- --ignored`. Expected: PASS (5 из 5).
- [ ] Прогнать mutation gate по диффу этапа на свободной машине (другие тяжёлые задачи не запущены — иначе таймауты ложные):

```bash
git diff 7c0a7fa HEAD > /tmp/stage2.diff
caffeinate cargo mutants --in-diff /tmp/stage2.diff --jobs 2 --timeout 90 --test-workspace=true
scripts/mutation-gate.sh docs/mutation-baseline.txt mutants.out
```

Expected: ни одного `MISSED`, ни одного `TIMEOUT`; при проверке около 670 мутантов, из них около 45 unviable. Если таймауты есть, перепроверить их `--iterate` на тихой машине: при валидации все таймауты двух четырёхчасовых прогонов оказались зависаниями машины и при повторе были пойманы.
- [ ] Обновить трекер дорожной карты (§ 6 `docs/superpowers/plans/2026-10-27-kestrel-library-runtime-roadmap.md`): «Выполнение» у этапа 2.
