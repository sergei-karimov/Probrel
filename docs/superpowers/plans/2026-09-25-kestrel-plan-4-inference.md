# Kestrel — план 4: распределения и вывод

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Программы Kestrel впервые **считают вероятности**: десять встроенных распределений, результат вывода как значение, девять запросов к нему, печать по § 7 и три стратегии — `Forward`, `Enumerate`, `Importance`, включая вложенный `infer`. Место K0505 занимают коды K0506–K0512; `MH` и `SMC` распознаются и честно отвечают K0511 до плана 5.

**Architecture:** Числовое ядро (`num.rs`) и модуль распределений (`dist.rs`) живут в `kestrel-machine`: распределение — значение машины, поэтому `Value::Dist` и запросы к нему — обычные примитивы. Машина по-прежнему ничего не решает сама: на `sample`, `observe`, `factor` и `infer` она останавливается и отдаёт управление новому крейту `kestrel-infer`, который и есть драйвер вывода. Драйвер один цикл исполнения: `Forward` игнорирует веса, `Importance` их накапливает и считает `log Z` **до** нормализации, `Enumerate` идёт в глубину по носителю с собственным топливом на ветвь. Вложенный `infer` — рекурсия того же драйвера с seed-ом текущего уровня.

**Tech Stack:** Rust 1.97 (edition 2024), крейты workspace `kestrel-syntax`, `kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-infer`, `kestrel-cli`; `rand_core` (только трейт), `rand_chacha` (ChaCha20), `siphasher` (SipHash-1-3 для seed-ов), `insta` (inline-снимки), `clap`, `ariadne`.

**Spec:** `docs/superpowers/specs/2026-09-24-kestrel-plan-4-inference-design.md` (дизайн плана 4) и основная `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md` (§ 4.9, § 4.11, § 7.1–7.6, § 8).

## Место в дорожной карте

План 4 из 5. Планы 1 (синтаксис), 2 (типы) и 3 (Core IR и CEK-машина) лежат в `main`: программы уже выполняются, но любая вероятностная конструкция даёт K0505. План 4 снимает это ограничение. План 5 добавит `MH` и `SMC` и статистические тесты — интерфейс машины (`Step`, `Resume`) и структура адреса при этом не меняются, драйвер получит ещё две ветви `dispatch`.

## Global Constraints

- Rust edition 2024; новый крейт — `crates/kestrel-infer`; распределения живут в `kestrel-machine`, не в отдельном крейте: распределение — это значение машины.
- `kestrel-machine` **не зависит** от `kestrel-types` и не создаёт генераторов: из `rand_core` берётся только трейт, генератор передаёт драйвер.
- В Core IR нет `Rc`/`Arc`; `Builtin<'p>` и `Dist<'p>` параметризованы временем жизни программы, потому что носитель хранит значения машины.
- Распределение — **закрытое** перечисление: `Dist::Builtin`, `Dist::Exact { table, log_z }`, `Dist::Empirical { points, log_z }`. Трейт-объекта нет: набор распределений фиксирован спецификацией.
- Веса табличных распределений нормируются **при построении**, `log_z` хранится отдельно; все запросы читают одни и те же числа.
- Таблица носителя канонична: значения отсортированы полным порядком `compare_values`, одинаковые агрегированы, `log_prob` ищет двоичным поиском. Несравнимое значение — K0503.
- `NaN`/`±∞` по § 4.9: параметр-`NaN` и параметр вне области — K0506; `observe(NaN)` — K0506, `observe(±∞)` — значение вне носителя; `factor(NaN)` и `factor(+∞)` — K0506, `factor(−∞)` — отсечение, на котором стоит `condition(false)`.
- Алгоритмы сэмплирования — свои, потребляют только `next_u64`: воспроизводимость не должна зависеть от версии чужих сэмплеров.
- Seed каждого `infer` — `SipHash-1-3` от `(seed контекста, хеш пути Addr)` с фиксированными ключами, расширенный до 32 байт четырьмя блоками (точный рецепт — § 5 спецификации); генератор — `ChaCha20Rng::from_seed`. Seed не зависит от состояния генератора родителя.
- `--fuel` — лимит шагов **на одно выполнение**: каждая частица и каждая ветвь `Enumerate` получают свой запас. `--max-paths` — и лимит завершённых путей, и максимальный размер носителя, который `Enumerate` вправе материализовать. Глубина вложенности `infer` — 16.
- Коды выполнения: K0501–K0505 (план 3) плюс K0506 (недопустимый параметр), K0507 (нет конечного носителя), K0508 (лимит путей), K0509 (глубина вложенности), K0510 (запрос неприменим), K0511 (стратегия не реализована), K0512 (нулевое правдоподобие). У каждого — тест; сообщение содержит то, что требует § 8.
- Код выхода `run`: `0` — успех, `2` — ошибка выполнения, `1` — ошибка компиляции, `64` — неверные аргументы или нечитаемый файл.
- Вывод идёт в `&mut dyn Write`; `print` внутри модели печатается один раз на выполнение, порядок детерминирован.
- Перед каждым коммитом: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — чисто. Снимки планов 1–3 не меняются. `Cargo.lock` коммитится.
- Snapshot-тесты — только inline (`insta::assert_snapshot!(value, @"...")`).
- Точные ответы в тестах берутся из посчитанных **вне кода** апостериорных распределений; допуск у выборочных проверок выражается через заявленный ESS, а не круглым числом.

## Формат шагов

- **File:** — создать файл (или заменить целиком) указанным содержимым.
- **Edit:** — в существующем файле заменить ровно один фрагмент «Заменить» на «на» (фрагмент уникален в файле на момент правки).
- **Append:** — дописать текст в конец файла.
- **Delete:** — удалить файлы указанными командами.
- Модульные тесты внутренних модулей (`num.rs`, `dist.rs`) появляются вместе со своим модулем: они проверяют то, что снаружи крейта не видно. Наблюдаемое поведение (ошибки, стратегии, печать, CLI) сперва описывается падающими тестами — задачи 3, 4 и 5.

## Структура файлов после плана 4

```
Cargo.toml                                  + kestrel-infer, rand_core, rand_chacha, siphasher
crates/kestrel-machine/
  Cargo.toml                                + rand_core, rand_chacha (dev)
  src/lib.rs                                + pub mod num, pub mod dist
  src/num.rs            lgamma, logsumexp/logmeanexp, erf/erfc, norm_cdf/norm_inv
  src/dist.rs           Builtin, Dist, сэмплирование, квантили, моменты, печать § 7
  src/value.rs          + полный порядок compare_values, + Value::Dist
  src/prim.rs           + конструкторы распределений и девять запросов
  src/machine.rs        + проверки NaN/±∞ у observe и factor
  src/error.rs          + K0506–K0512
  tests/errors.rs       + тесты новых кодов
crates/kestrel-core/
  src/prim.rs           − needs_distributions (больше не нужен)
crates/kestrel-infer/
  Cargo.toml
  src/lib.rs            Limits, Strategy, seed-ы, run_program
  src/driver.rs         Driver: Forward, Enumerate, Importance, вложенный infer
  tests/common/mod.rs   компиляция и запуск программы в буфер
  tests/strategies.rs   три стратегии против аналитических ответов, лимиты, коды
  tests/nested.rs       вложенный infer, seed-ы, воспроизводимость
  tests/printing.rs     четыре формы печати распределения
crates/kestrel-cli/
  Cargo.toml            + kestrel-infer
  src/main.rs           + --seed, --max-paths
  tests/cli.rs          + тесты новых флагов
  tests/programs.rs     примеры: три запускаются, два просят план 5
  tests/programs/       + inference, sampling, no_support, all_rejected, missing_strategy
                        − probabilistic (K0505 больше не срабатывает на этой программе)
```

---
### Задача 1: Числовое ядро

**Files:**
- Create: `crates/kestrel-machine/src/num.rs`
- Modify: `crates/kestrel-machine/src/lib.rs`
- Test: модульные тесты внутри `num.rs`

**Interfaces:**
- Consumes: ничего (чистая арифметика `f64`).
- Produces: `kestrel_machine::num::{lgamma, logsumexp, logmeanexp, erf, erfc, norm_cdf, norm_pdf, norm_inv}` — все `fn(f64) -> f64`, кроме `logsumexp(&[f64]) -> f64` и `logmeanexp(&[f64]) -> f64`. Задача 2 берёт из них `lgamma`, `logsumexp` и `norm_inv`.

- [ ] **Шаг 1: Написать числовое ядро вместе с его тестами**

Модуль не зависит ни от чего в проекте, поэтому появляется целиком: реализация и таблицы эталонных значений в одном файле.

**File:** `crates/kestrel-machine/src/num.rs`

```rust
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
pub fn logmeanexp(xs: &[f64]) -> f64 {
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
    let mut x = -(t - (t.ln() + 0.5 * std::f64::consts::TAU.ln()) / t);
    // The bracket covers every p a f64 can hold: Φ(-40) is below the smallest
    // subnormal.
    let (mut lo, mut hi) = (-40.0, 0.0);
    if !(x > lo && x < hi) {
        x = 0.5 * (lo + hi);
    }
    for _ in 0..200 {
        let err = norm_cdf(x) - p;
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
}
```


- [ ] **Шаг 2: Объявить модуль публичным**

Модуль публичный намеренно: до задачи 2 его функции не используются вне тестов, и `clippy -D warnings` иначе спотыкается на мёртвом коде. Публичным он и остаётся — числовые функции полезны и снаружи.

**Edit:** `crates/kestrel-machine/src/lib.rs`

Заменить:

```rust
mod machine;
mod prim;
```

на:

```rust
mod machine;
pub mod num;
mod prim;
```


- [ ] **Шаг 3: Прогнать тесты модуля**

Выполнить: `cargo test -p kestrel-machine --lib num`
Ожидается: все тесты модуля проходят; эталонные значения `lgamma`, `erf`, `norm_inv` совпадают с таблицей с точностью, заявленной в спецификации


- [ ] **Шаг 4: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-machine/src/num.rs crates/kestrel-machine/src/lib.rs
git commit -m "feat(machine): numeric core for distributions"
```


---

### Задача 2: Распределения

**Files:**
- Create: `crates/kestrel-machine/src/dist.rs`
- Modify: `Cargo.toml`, `crates/kestrel-machine/Cargo.toml`, `crates/kestrel-machine/src/lib.rs`, `crates/kestrel-machine/src/value.rs`
- Test: модульные тесты внутри `dist.rs`

**Interfaces:**
- Consumes: `crate::num::{lgamma, logsumexp, norm_inv}` (задача 1); `crate::value::{Value, print_value}`.
- Produces: `pub enum Builtin<'p>` (десять вариантов) с конструкторами `bernoulli`, `categorical`, `uniform_int`, `binomial`, `poisson`, `normal`, `uniform`, `beta`, `gamma`, `exponential` — каждый `-> Result<Self, BuildError>`; `pub enum Dist<'p>` с `Builtin | Exact { table, log_z } | Empirical { points, log_z }`, конструкторами `exact`/`empirical` и запросами `log_prob`, `sample`, `support_len`, `support`, `mean`, `variance`, `quantile`, `log_evidence`, `ess`, `table`, `samples`, `name`, `kind`; `pub fn print_dist(&Dist, &Program) -> String`; `crate::value::compare_values(&Value, &Value) -> Option<Ordering>`.

- [ ] **Шаг 1: Подключить зависимости**

Из `rand_core` берётся только трейт генератора: машина сама генераторов не создаёт. `rand_chacha` нужен тестам, чтобы был конкретный генератор.

**Edit:** `Cargo.toml`

Заменить:

```toml
insta = "1.48"
```

на:

```toml
insta = "1.48"
rand_core = "0.10"
rand_chacha = "0.10"
```

**Edit:** `crates/kestrel-machine/Cargo.toml`

Заменить:

```toml
[dependencies]
kestrel-core.workspace = true
kestrel-syntax.workspace = true
```

на:

```toml
[dependencies]
kestrel-core.workspace = true
kestrel-syntax.workspace = true
# Only the `RngCore` trait: the machine never creates a generator, the inference
# driver passes one in.
rand_core.workspace = true
```

**Edit:** `crates/kestrel-machine/Cargo.toml`

Заменить:

```toml
kestrel-types.workspace = true
insta.workspace = true
```

на:

```toml
kestrel-types.workspace = true
insta.workspace = true
# Tests need a concrete generator; the crate itself only takes `&mut dyn RngCore`.
rand_chacha.workspace = true
```


- [ ] **Шаг 2: Добавить полный порядок на значениях**

Таблица носителя канонична, поэтому значения нужно не только сравнивать на равенство, но и упорядочивать: два прогона, перебравшие носитель в разном порядке, печатают одну и ту же таблицу, а `log_prob` ищет в ней двоичным поиском.

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
use std::fmt;
use std::rc::Rc;
```

на:

```rust
use std::cmp::Ordering;
use std::fmt;
use std::rc::Rc;
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
/// Structural equality. `None` means the values cannot be compared, which the
/// caller turns into K0503.
```

на:

```rust
/// Total order on values, used to keep distribution tables canonical: two runs
/// that enumerate the same support in a different order print the same table,
/// and `log_prob` can binary-search it.
///
/// `None` means the values cannot be ordered, which the caller turns into K0503
/// — the same rule `values_equal` follows, because a table has to compare its
/// entries to aggregate them.
pub fn compare_values(a: &Value<'_>, b: &Value<'_>) -> Option<Ordering> {
    if !a.comparable() || !b.comparable() {
        return None;
    }
    // Different kinds never mix in a well-typed program, but a stable rank keeps
    // the order total even so.
    let rank = |v: &Value<'_>| match v {
        Value::Unit => 0,
        Value::Bool(_) => 1,
        Value::Int(_) => 2,
        Value::Float(_) => 3,
        Value::Str(_) => 4,
        Value::Tuple(_) => 5,
        Value::List(_) => 6,
        Value::Ctor(..) => 7,
        Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) | Value::Model(_) => 8,
    };
    match rank(a).cmp(&rank(b)) {
        Ordering::Equal => {}
        other => return Some(other),
    }
    Some(match (a, b) {
        (Value::Unit, Value::Unit) => Ordering::Equal,
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        (Value::Int(x), Value::Int(y)) => x.cmp(y),
        (Value::Float(x), Value::Float(y)) => x.total_cmp(y),
        (Value::Str(x), Value::Str(y)) => x.as_ref().cmp(y.as_ref()),
        (Value::Tuple(x), Value::Tuple(y)) => return compare_slices(x, y),
        (Value::List(x), Value::List(y)) => {
            let xs: Vec<&Value<'_>> = x.iter().collect();
            let ys: Vec<&Value<'_>> = y.iter().collect();
            return compare_refs(&xs, &ys);
        }
        (Value::Ctor(ta, xs), Value::Ctor(tb, ys)) => {
            match (ta.enum_id, ta.variant).cmp(&(tb.enum_id, tb.variant)) {
                Ordering::Equal => return compare_slices(xs, ys),
                other => other,
            }
        }
        _ => unreachable!("ranks are equal, so the kinds match"),
    })
}

fn compare_slices(xs: &[Value<'_>], ys: &[Value<'_>]) -> Option<Ordering> {
    let xs: Vec<&Value<'_>> = xs.iter().collect();
    let ys: Vec<&Value<'_>> = ys.iter().collect();
    compare_refs(&xs, &ys)
}

/// Lexicographic order: the first differing element decides, otherwise the
/// shorter sequence comes first.
fn compare_refs(xs: &[&Value<'_>], ys: &[&Value<'_>]) -> Option<Ordering> {
    for (x, y) in xs.iter().zip(ys) {
        match compare_values(x, y)? {
            Ordering::Equal => continue,
            other => return Some(other),
        }
    }
    Some(xs.len().cmp(&ys.len()))
}

/// Structural equality. `None` means the values cannot be compared, which the
/// caller turns into K0503.
```


- [ ] **Шаг 3: Написать модуль распределений вместе с его тестами**

Самый большой файл плана и одна связная единица: перечисление, проверка параметров, плотности, носитель, сэмплирование, квантили, моменты и печать § 7. Разрезать его между задачами нельзя — промежуточное состояние не собирается.

**File:** `crates/kestrel-machine/src/dist.rs`

```rust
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
        Ok(Builtin::Binomial(n, p))
    }

    pub fn poisson(lambda: f64) -> Result<Self, BuildError> {
        ok_param("Poisson", "λ", lambda)?;
        require(
            lambda > 0.0,
            format!("у `Poisson` параметр `λ` должен быть положительным, а не {lambda}"),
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
    let step = if hi > lo {
        (hi - lo) / bins as f64
    } else {
        1.0
    };
    let mut mass = vec![0.0; bins];
    for (x, w) in &xs {
        let slot = if hi > lo {
            (((x - lo) / step).floor() as usize).min(bins - 1)
        } else {
            0
        };
        mass[slot] += w;
    }
    let peak = mass.iter().copied().fold(0.0_f64, f64::max);
    // Every bin is printed, including the empty ones: skipping them would leave
    // an invisible gap and misrepresent the shape.
    for (i, m) in mass.iter().enumerate() {
        let from = lo + step * i as f64;
        let to = from + step;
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
    }

    /// Sampling is checked statistically: the mean of many draws must land near
    /// the closed-form mean, and every draw must be inside the support.
    #[test]
    fn sampling_follows_the_distribution() {
        let cases: Vec<(Builtin<'static>, f64, f64)> = vec![
            (Builtin::bernoulli(0.3).unwrap(), 0.3, 0.02),
            (Builtin::uniform_int(1, 6).unwrap(), 3.5, 0.06),
            (Builtin::binomial(10, 0.4).unwrap(), 4.0, 0.06),
            (Builtin::poisson(3.0).unwrap(), 3.0, 0.06),
            (Builtin::poisson(40.0).unwrap(), 40.0, 0.3),
            (Builtin::normal(2.0, 1.0).unwrap(), 2.0, 0.05),
            (Builtin::uniform(0.0, 1.0).unwrap(), 0.5, 0.02),
            (Builtin::beta(2.0, 3.0).unwrap(), 0.4, 0.02),
            (Builtin::gamma(2.0, 1.0).unwrap(), 2.0, 0.08),
            (Builtin::gamma(0.5, 2.0).unwrap(), 0.25, 0.03),
            (Builtin::exponential(2.0).unwrap(), 0.5, 0.03),
        ];
        let n = 20_000;
        for (d, mean, tol) in cases {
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

    /// Sampling from a table reproduces its probabilities.
    #[test]
    fn sampling_a_table_follows_its_weights() {
        let d = Dist::exact(vec![(int(0), 0.0), (int(1), std::f64::consts::LN_2)]).unwrap();
        let mut rng = rng();
        let mut ones = 0;
        for _ in 0..20_000 {
            if matches!(d.sample(&mut rng), Value::Int(1)) {
                ones += 1;
            }
        }
        close(ones as f64 / 20_000.0, 2.0 / 3.0, 0.02, "resampled p(1)");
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
                    close(
                        got,
                        want,
                        0.01 + 0.05 * want,
                        &format!("{} frequency at {k}", d.name()),
                    );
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
```


- [ ] **Шаг 4: Объявить модуль и реэкспортировать типы**

**Edit:** `crates/kestrel-machine/src/lib.rs`

Заменить:

```rust
pub mod addr;
pub mod error;
```

на:

```rust
pub mod addr;
pub mod dist;
pub mod error;
```

**Edit:** `crates/kestrel-machine/src/lib.rs`

Заменить:

```rust
pub use addr::Addr;
pub use error::{RuntimeError, codes};
```

на:

```rust
pub use addr::Addr;
pub use dist::{Builtin, Dist};
pub use error::{RuntimeError, codes};
```


- [ ] **Шаг 5: Прогнать тесты модуля**

Выполнить: `cargo test -p kestrel-machine --lib dist`
Ожидается: все тесты модуля проходят: суммы таблиц равны единице, квантили согласованы с плотностями, широкие диапазоны не переполняются


- [ ] **Шаг 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add Cargo.toml Cargo.lock crates/kestrel-machine/Cargo.toml crates/kestrel-machine/src/dist.rs crates/kestrel-machine/src/lib.rs crates/kestrel-machine/src/value.rs
git commit -m "feat(machine): ten distributions, tabular results, sampling"
```


---

### Задача 3: Проводка распределений в машину

**Files:**
- Modify: `crates/kestrel-machine/src/value.rs`, `crates/kestrel-machine/src/prim.rs`, `crates/kestrel-machine/src/machine.rs`, `crates/kestrel-machine/src/error.rs`, `crates/kestrel-core/src/prim.rs`
- Test: `crates/kestrel-machine/tests/errors.rs`

**Interfaces:**
- Consumes: `Builtin`, `Dist`, `print_dist` (задача 2).
- Produces: `Value::Dist(Rc<Dist<'p>>)` — несравнимое значение, печатается целиком по § 7; примитивы-конструкторы десяти распределений и девять запросов (`prob`, `log_prob`, `mean`, `variance`, `quantile`, `table`, `samples`, `log_evidence`, `ess`); коды `codes::{BAD_PARAMETER, NO_SUPPORT, TOO_MANY_PATHS, TOO_DEEP, NOT_APPLICABLE, NO_STRATEGY, ZERO_LIKELIHOOD}`. Задача 4 берёт коды и `Value::Dist`, задача 5 — печать.

- [ ] **Шаг 1: Описать падающими тестами новые ошибки**

Тесты компилируют и запускают программы, поэтому собираются уже сейчас, но машина пока отвечает K0505 вместо новых кодов.

**File:** `crates/kestrel-machine/tests/errors.rs`

```rust
//! Runtime errors and the step limit (plan-3 spec § 8): every code has a test.

mod common;

use common::{err, out, run_with_fuel};
use kestrel_machine::{Machine, Step, Value, codes, run};

#[test]
fn division_by_zero_and_overflow_are_k0501() {
    assert_eq!(err("print(1 / 0)\n").code, codes::ARITHMETIC);
    assert_eq!(err("print(1 % 0)\n").code, codes::ARITHMETIC);
    let overflow = err("let big = 9223372036854775807\nprint(big + 1)\n");
    assert_eq!(overflow.code, codes::ARITHMETIC);
    assert_eq!(overflow.message, "переполнение Int");
    assert_eq!(
        err("let low = -9223372036854775807\nprint(low - 2)\n").code,
        codes::ARITHMETIC
    );
    assert_eq!(
        err("let big = 9223372036854775807\nprint(big * 2)\n").code,
        codes::ARITHMETIC
    );
    assert_eq!(
        err("let xs = [9223372036854775807, 1]\nprint(sum(xs))\n").code,
        codes::ARITHMETIC
    );
}

#[test]
fn empty_lists_and_bad_indices_are_k0502() {
    let empty = "let xs: List<Int> = []\n";
    let head = err(&format!("{empty}print(head(xs))\n"));
    assert_eq!(head.code, codes::LIST);
    assert_eq!(head.message, "`head` от пустого списка");
    assert_eq!(err(&format!("{empty}print(tail(xs))\n")).code, codes::LIST);
    let out_of_range = err("print(get([1, 2], 5))\n");
    assert_eq!(out_of_range.code, codes::LIST);
    assert_eq!(out_of_range.message, "индекс 5 вне границ списка");
    assert_eq!(err("print(get([1, 2], -1))\n").code, codes::LIST);
}

/// Types say nothing about comparability, so functions and models reach the
/// machine and fail there.
#[test]
fn comparing_functions_and_models_is_k0503() {
    let functions = err("let f = |x: Int| x\nlet g = |x: Int| x\nprint(f == g)\n");
    assert_eq!(functions.code, codes::NOT_COMPARABLE);
    assert_eq!(functions.message, "значения этого вида нельзя сравнивать");
    assert_eq!(
        err("let f = |x: Int| x\nprint((1, f) != (1, f))\n").code,
        codes::NOT_COMPARABLE
    );
    assert_eq!(
        err("model m(k: Int) -> Int {\n    k\n}\nprint(m(1) == m(2))\n").code,
        codes::NOT_COMPARABLE
    );
    assert_eq!(
        err("print(to_float == to_float)\n").code,
        codes::NOT_COMPARABLE
    );
}

/// The error points at the operation that failed.
#[test]
fn an_error_carries_the_span_of_its_operation() {
    let src = "let a = 10\nlet b = 0\nprint(a / b)\n";
    let error = err(src);
    assert_eq!(&src[error.span.range()], "a / b");
}

#[test]
fn the_step_limit_is_k0504() {
    let src =
        "fn count(n: Int) -> Int { if n == 0 { 0 } else { count(n - 1) } }\nprint(count(1000))\n";
    let (_, error) = run_with_fuel(src, 100);
    let error = error.expect("100 steps are not enough");
    assert_eq!(error.code, codes::OUT_OF_FUEL);
    assert_eq!(error.message, "превышен лимит шагов: увеличьте `--fuel`");
    // The same program finishes with enough fuel.
    let (out, error) = run_with_fuel(src, common::FUEL);
    assert!(error.is_none(), "{error:#?}");
    assert_eq!(out, "0\n");
}

/// Distributions are ordinary values now: they are built, printed and queried
/// like anything else. Only inference itself is still missing, so `infer`
/// remains K0505 until the driver arrives.
#[test]
fn distributions_are_values_and_only_infer_is_missing() {
    // Building and printing a distribution succeeds.
    assert_eq!(out("print(Bernoulli(0.25))\n"), "Bernoulli(0.25)\n");
    assert_eq!(out("print(Normal(0.0, 1.0).mean)\n"), "0.0\n");
    assert_eq!(
        out("print(UniformInt(1, 6).variance)\n"),
        "2.9166666666666665\n"
    );
    assert_eq!(out("print(Bernoulli(0.25).prob(true))\n"), "0.25\n");
    // A query that does not apply to a built-in distribution is K0510.
    let evidence = err("print(Normal(0.0, 1.0).log_evidence)\n");
    assert_eq!(evidence.code, codes::NOT_APPLICABLE);
    assert!(
        evidence.message.contains("log_evidence") && evidence.message.contains("встроенного"),
        "{}",
        evidence.message
    );
    // An invalid parameter is K0506 at the constructor's span.
    let bad = err("print(Normal(0.0, 0.0))\n");
    assert_eq!(bad.code, codes::BAD_PARAMETER);
    assert!(bad.message.contains("σ"), "{}", bad.message);

    // `infer` is what still stops the machine.
    let inference = err("model m() -> Int {\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n");
    assert_eq!(inference.code, codes::PROBABILISTIC);
    assert_eq!(
        inference.message,
        "`infer` требует вывода: он появится позже"
    );
}

/// `observe` and `factor` validate their arguments in the machine, before any
/// driver sees them (§ 4.9). The model has to be started directly: until the
/// inference driver exists, `infer` stops the program before its model runs.
#[test]
fn observe_and_factor_reject_nan_and_positive_infinity() {
    fn error_inside_model(src: &str) -> kestrel_machine::RuntimeError {
        let program = common::compile(src);
        let mut fuel = common::FUEL;
        let mut sink = Vec::new();
        // The program's own `infer` hands over the model it was given.
        let model = match run(Machine::new(&program), &mut fuel, &mut sink) {
            Step::Infer { model, .. } => match model {
                Value::Model(model) => model,
                _ => panic!("`infer` takes a model"),
            },
            _ => panic!("the program must reach `infer`"),
        };
        match run(Machine::start_model(&program, &model), &mut fuel, &mut sink) {
            Step::Error(e) => e,
            _ => panic!("the model was expected to fail"),
        }
    }

    let observe = error_inside_model(
        "model m() -> Int {\n    observe(Normal(0.0, 1.0), 0.0 / 0.0)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    assert_eq!(observe.code, codes::BAD_PARAMETER);
    assert!(observe.message.contains("NaN"), "{}", observe.message);

    let factor = error_inside_model(
        "model m() -> Int {\n    factor(1.0 / 0.0)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    assert_eq!(factor.code, codes::BAD_PARAMETER);
    assert!(factor.message.contains("factor"), "{}", factor.message);

    // `-inf` is how a program rejects a trace, so it must NOT be an error: the
    // machine stops with a factor of -inf and lets the driver decide.
    let program = common::compile(
        "model m() -> Int {\n    condition(false)\n    1\n}\nlet d = infer(Enumerate, m())\nprint(1)\n",
    );
    let mut fuel = common::FUEL;
    let mut sink = Vec::new();
    let model = match run(Machine::new(&program), &mut fuel, &mut sink) {
        Step::Infer {
            model: Value::Model(model),
            ..
        } => model,
        _ => panic!("the program must reach `infer`"),
    };
    match run(Machine::start_model(&program, &model), &mut fuel, &mut sink) {
        Step::Factor { log_w, .. } => assert_eq!(log_w, f64::NEG_INFINITY),
        other => panic!("expected a factor stop, got {}", step_name(&other)),
    }
}

fn step_name(step: &Step<'_>) -> &'static str {
    match step {
        Step::Done(_) => "done",
        Step::Sample { .. } => "sample",
        Step::Observe { .. } => "observe",
        Step::Factor { .. } => "factor",
        Step::Infer { .. } => "infer",
        Step::Error(_) => "error",
        Step::OutOfFuel(_) => "out of fuel",
    }
}

/// A program is allowed to build a model value and print it; only running the
/// model needs the inference driver.
#[test]
fn a_model_value_is_an_ordinary_value() {
    let src = "model m(k: Int) -> Int {\n    k\n}\nlet a = m(1)\nprint(a)\n";
    let (out, error) = run_with_fuel(src, common::FUEL);
    assert!(error.is_none(), "{error:#?}");
    assert_eq!(out, "<модель>\n");
}
```


- [ ] **Шаг 2: Убедиться, что тесты падают**

Выполнить: `cargo test -p kestrel-machine --test errors`
Ожидается: FAIL: новые тесты получают K0505 (или панику `unreachable!`) там, где ждут K0506 и K0510; тесты планов 1–3 проходят


- [ ] **Шаг 3: Добавить коды ошибок**

**Edit:** `crates/kestrel-machine/src/error.rs`

Заменить:

```rust
    /// A probabilistic construct: distributions and inference arrive in plan 4.
    pub const PROBABILISTIC: &str = "K0505";
}
```

на:

```rust
    /// A probabilistic construct that is still missing.
    pub const PROBABILISTIC: &str = "K0505";
    /// An invalid parameter of a distribution or of a strategy, `NaN` in an
    /// observation, `NaN`/`+∞` in a weight, a quantile outside `[0, 1]`.
    pub const BAD_PARAMETER: &str = "K0506";
    /// `Enumerate` met a `sample` of a distribution without a finite support.
    pub const NO_SUPPORT: &str = "K0507";
    /// `Enumerate` exceeded its path budget (`--max-paths`).
    pub const TOO_MANY_PATHS: &str = "K0508";
    /// Nested `infer` went deeper than the limit.
    pub const TOO_DEEP: &str = "K0509";
    /// The query does not apply to this kind of distribution.
    pub const NOT_APPLICABLE: &str = "K0510";
    /// The strategy is not implemented yet (`MH`, `SMC`).
    pub const NO_STRATEGY: &str = "K0511";
    /// Every execution got zero weight, so there is no posterior.
    pub const ZERO_LIKELIHOOD: &str = "K0512";
}
```


- [ ] **Шаг 4: Научить значение быть распределением**

Шесть правок в `value.rs`: распределение — обычное значение машины, но несравнимое (таблица из распределений бессмысленна), а печатается целиком, потому что именно его пользователь и хочет увидеть.

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
use crate::list::List;
```

на:

```rust
use crate::dist::{Dist, print_dist};
use crate::list::List;
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
    /// A model call that has not been run: `infer` takes it from here.
    Model(Rc<ModelValue<'p>>),
}
```

на:

```rust
    /// A model call that has not been run: `infer` takes it from here.
    Model(Rc<ModelValue<'p>>),
    /// A distribution: either built-in or the result of `infer`.
    Dist(Rc<Dist<'p>>),
}
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
            Value::Model(_) => "модель",
        }
```

на:

```rust
            Value::Model(_) => "модель",
            Value::Dist(_) => "распределение",
        }
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
        !matches!(
            self,
            Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) | Value::Model(_)
        )
```

на:

```rust
        !matches!(
            self,
            Value::Closure(_)
                | Value::Builtin(_)
                | Value::CtorFn(..)
                | Value::Model(_)
                | Value::Dist(_)
        )
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
            Value::Model(m) => write!(f, "model @{}", m.global),
```

на:

```rust
            Value::Model(m) => write!(f, "model @{}", m.global),
            Value::Dist(_) => f.write_str("dist"),
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
        Value::Closure(_) | Value::Builtin(_) | Value::CtorFn(..) | Value::Model(_) => 8,
```

на:

```rust
        Value::Closure(_)
        | Value::Builtin(_)
        | Value::CtorFn(..)
        | Value::Model(_)
        | Value::Dist(_) => 8,
```

**Edit:** `crates/kestrel-machine/src/value.rs`

Заменить:

```rust
        Value::Model(_) => out.push_str("<модель>"),
    }
}
```

на:

```rust
        Value::Model(_) => out.push_str("<модель>"),
        // A distribution is what the user wants to look at, so it prints in full
        // (plan-4 spec § 7) rather than as a placeholder.
        Value::Dist(d) => out.push_str(print_dist(d, p).trim_end()),
    }
}
```


- [ ] **Шаг 5: Заменить примитивы машины**

Файл заменяется целиком: двадцать операций, которые раньше отвергались одной проверкой, теперь конструируют распределения и отвечают на запросы, и вместе с ними появляются проверки применимости (K0510) и параметров (K0506).

**File:** `crates/kestrel-machine/src/prim.rs`

```rust
//! Primitive operations (plan-3 spec § 7). The type checker guarantees the
//! number and the types of the arguments, and lowering has already chosen the
//! `Int` or the `Float` variant, so nothing here dispatches on a type.

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::{PrimOp, Program};
use kestrel_syntax::Span;

use crate::dist::{BuildError, Builtin, Dist};
use crate::error::{RuntimeError, codes};
use crate::value::{Value, ValueList, print_value, values_equal};

type Res<'p> = Result<Value<'p>, RuntimeError>;

/// Runs a primitive. `out` receives the output of `print`.
pub fn eval<'p>(
    op: PrimOp,
    args: &[Value<'p>],
    span: Span,
    program: &Program,
    out: &mut dyn Write,
) -> Res<'p> {
    use PrimOp::*;
    let err = |message: &str, code: &'static str| RuntimeError::new(code, message, span);
    let overflow = || err("переполнение Int", codes::ARITHMETIC);
    match op {
        // --- Int arithmetic -------------------------------------------------
        IntAdd => int(int_of(&args[0])
            .checked_add(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntSub => int(int_of(&args[0])
            .checked_sub(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntMul => int(int_of(&args[0])
            .checked_mul(int_of(&args[1]))
            .ok_or_else(overflow)?),
        IntDiv => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err("деление на ноль", codes::ARITHMETIC));
            }
            int(a.checked_div(b).ok_or_else(overflow)?)
        }
        IntRem => {
            let (a, b) = (int_of(&args[0]), int_of(&args[1]));
            if b == 0 {
                return Err(err("остаток от деления на ноль", codes::ARITHMETIC));
            }
            int(a.checked_rem(b).ok_or_else(overflow)?)
        }
        IntNeg => int(int_of(&args[0]).checked_neg().ok_or_else(overflow)?),
        IntLt => bool_(int_of(&args[0]) < int_of(&args[1])),
        IntLe => bool_(int_of(&args[0]) <= int_of(&args[1])),
        IntGt => bool_(int_of(&args[0]) > int_of(&args[1])),
        IntGe => bool_(int_of(&args[0]) >= int_of(&args[1])),

        // --- Float arithmetic ----------------------------------------------
        FloatAdd => float(float_of(&args[0]) + float_of(&args[1])),
        FloatSub => float(float_of(&args[0]) - float_of(&args[1])),
        FloatMul => float(float_of(&args[0]) * float_of(&args[1])),
        FloatDiv => float(float_of(&args[0]) / float_of(&args[1])),
        FloatRem => float(float_of(&args[0]) % float_of(&args[1])),
        FloatNeg => float(-float_of(&args[0])),
        FloatLt => bool_(float_of(&args[0]) < float_of(&args[1])),
        FloatLe => bool_(float_of(&args[0]) <= float_of(&args[1])),
        FloatGt => bool_(float_of(&args[0]) > float_of(&args[1])),
        FloatGe => bool_(float_of(&args[0]) >= float_of(&args[1])),

        // --- any type ------------------------------------------------------
        Eq | Ne => {
            let equal = values_equal(&args[0], &args[1]).ok_or_else(|| {
                err(
                    "значения этого вида нельзя сравнивать",
                    codes::NOT_COMPARABLE,
                )
            })?;
            bool_(if op == Eq { equal } else { !equal })
        }
        Not => bool_(!bool_of(&args[0])),

        // --- numbers -------------------------------------------------------
        ToFloat => float(int_of(&args[0]) as f64),
        Floor => int(float_of(&args[0]).floor() as i64),
        Round => int(float_of(&args[0]).round() as i64),
        IntAbs => int(int_of(&args[0]).checked_abs().ok_or_else(overflow)?),
        FloatAbs => float(float_of(&args[0]).abs()),
        IntMin => int(int_of(&args[0]).min(int_of(&args[1]))),
        IntMax => int(int_of(&args[0]).max(int_of(&args[1]))),
        FloatMin => float(float_of(&args[0]).min(float_of(&args[1]))),
        FloatMax => float(float_of(&args[0]).max(float_of(&args[1]))),
        Exp => float(float_of(&args[0]).exp()),
        Log => float(float_of(&args[0]).ln()),
        Sqrt => float(float_of(&args[0]).sqrt()),
        Pow => float(float_of(&args[0]).powf(float_of(&args[1]))),

        // --- lists ---------------------------------------------------------
        Len => int(list_of(&args[0]).len() as i64),
        Range => {
            let (from, to) = (int_of(&args[0]), int_of(&args[1]));
            Ok(Value::List((from..to).map(Value::Int).collect()))
        }
        IntSum => {
            let mut sum: i64 = 0;
            for v in list_of(&args[0]).iter() {
                sum = sum.checked_add(int_of(v)).ok_or_else(overflow)?;
            }
            int(sum)
        }
        FloatSum => float(list_of(&args[0]).iter().map(float_of).sum()),
        Zip => {
            let items: Vec<Value> = list_of(&args[0])
                .iter()
                .zip(list_of(&args[1]).iter())
                .map(|(a, b)| Value::Tuple(Rc::from([a.clone(), b.clone()])))
                .collect();
            Ok(Value::List(items.into_iter().collect()))
        }
        Head => list_of(&args[0])
            .head()
            .cloned()
            .ok_or_else(|| err("`head` от пустого списка", codes::LIST)),
        Tail => list_of(&args[0])
            .tail()
            .cloned()
            .map(Value::List)
            .ok_or_else(|| err("`tail` от пустого списка", codes::LIST)),
        Reverse => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.reverse();
            Ok(Value::List(items.into_iter().collect()))
        }
        Get => {
            let index = int_of(&args[1]);
            usize::try_from(index)
                .ok()
                .and_then(|i| list_of(&args[0]).get(i).cloned())
                .ok_or_else(|| err(&format!("индекс {index} вне границ списка"), codes::LIST))
        }
        Append => {
            let mut items: Vec<Value> = list_of(&args[0]).iter().cloned().collect();
            items.push(args[1].clone());
            Ok(Value::List(items.into_iter().collect()))
        }
        IsEmpty => bool_(list_of(&args[0]).is_empty()),
        Cons => Ok(Value::List(list_of(&args[1]).push(args[0].clone()))),

        // --- strings and output --------------------------------------------
        Concat => {
            let joined = format!("{}{}", str_of(&args[0]), str_of(&args[1]));
            Ok(Value::str(joined))
        }
        ToString => Ok(Value::str(print_value(&args[0], program))),
        Print => {
            // A closed pipe is not a program error: `kestrel run … | head`.
            let _ = writeln!(out, "{}", print_value(&args[0], program));
            Ok(Value::Unit)
        }

        // --- distributions --------------------------------------------------
        Bernoulli => dist(Builtin::bernoulli(float_of(&args[0])), span),
        Categorical => {
            let items = categorical_items(&args[0]);
            dist(Builtin::categorical(&items), span)
        }
        UniformInt => dist(
            Builtin::uniform_int(int_of(&args[0]), int_of(&args[1])),
            span,
        ),
        Binomial => dist(
            Builtin::binomial(int_of(&args[0]), float_of(&args[1])),
            span,
        ),
        Poisson => dist(Builtin::poisson(float_of(&args[0])), span),
        Normal => dist(
            Builtin::normal(float_of(&args[0]), float_of(&args[1])),
            span,
        ),
        Uniform => dist(
            Builtin::uniform(float_of(&args[0]), float_of(&args[1])),
            span,
        ),
        Beta => dist(Builtin::beta(float_of(&args[0]), float_of(&args[1])), span),
        Gamma => dist(Builtin::gamma(float_of(&args[0]), float_of(&args[1])), span),
        Exponential => dist(Builtin::exponential(float_of(&args[0])), span),

        // --- queries ---------------------------------------------------------
        Prob => float(dist_of(&args[0]).log_prob(&args[1]).exp()),
        LogProb => float(dist_of(&args[0]).log_prob(&args[1])),
        Mean => float(dist_of(&args[0]).mean()),
        Variance => float(dist_of(&args[0]).variance()),
        Quantile => {
            let d = dist_of(&args[0]);
            let q = float_of(&args[1]);
            if q.is_nan() || !(0.0..=1.0).contains(&q) {
                return Err(RuntimeError::new(
                    codes::BAD_PARAMETER,
                    format!("`quantile` ожидает вероятность в [0, 1], а не {q}"),
                    span,
                ));
            }
            match d.quantile(q) {
                Some(x) => float(x),
                None => Err(not_applicable("quantile", d, span)),
            }
        }
        Table => {
            let d = dist_of(&args[0]);
            match d.table() {
                Some(Ok(table)) => Ok(pairs(table)),
                // A table has to compare its values in order to aggregate them.
                Some(Err(message)) => Err(RuntimeError::new(codes::NOT_COMPARABLE, message, span)),
                None => Err(not_applicable("table", d, span)),
            }
        }
        Samples => {
            let d = dist_of(&args[0]);
            match d.samples() {
                Some(points) => Ok(pairs(points)),
                None => Err(not_applicable("samples", d, span)),
            }
        }
        LogEvidence => {
            let d = dist_of(&args[0]);
            match d.log_evidence() {
                Some(z) => float(z),
                None => Err(not_applicable("log_evidence", d, span)),
            }
        }
        Ess => {
            let d = dist_of(&args[0]);
            match d.ess() {
                Some(n) => float(n),
                None => Err(not_applicable("ess", d, span)),
            }
        }
    }
}

/// Wraps a freshly built distribution, turning an invalid parameter into K0506
/// with the span of the constructor call.
fn dist<'p>(built: Result<Builtin<'p>, BuildError>, span: Span) -> Res<'p> {
    match built {
        Ok(b) => Ok(Value::Dist(Rc::new(Dist::Builtin(b)))),
        Err(message) => Err(RuntimeError::new(codes::BAD_PARAMETER, message, span)),
    }
}

/// K0510 names both the query and the kind of distribution it was asked of.
fn not_applicable(query: &str, d: &Dist<'_>, span: Span) -> RuntimeError {
    RuntimeError::new(
        codes::NOT_APPLICABLE,
        format!("`{query}` не определён для {} распределения", d.kind()),
        span,
    )
}

/// `List<(T, Float)>` as the pairs `Categorical` expects.
fn categorical_items<'p>(v: &Value<'p>) -> Vec<(Value<'p>, f64)> {
    list_of(v)
        .iter()
        .map(|item| match item {
            Value::Tuple(fields) => (fields[0].clone(), float_of(&fields[1])),
            _ => unreachable!("the type checker guarantees a list of pairs"),
        })
        .collect()
}

/// Value–number pairs as the `List<(T, Float)>` the language sees.
fn pairs<'p>(points: Vec<(Value<'p>, f64)>) -> Value<'p> {
    Value::List(
        points
            .into_iter()
            .map(|(v, p)| Value::Tuple(Rc::from([v, Value::Float(p)])))
            .collect(),
    )
}

fn dist_of<'a, 'p>(v: &'a Value<'p>) -> &'a Dist<'p> {
    match v {
        Value::Dist(d) => d,
        _ => unreachable!("the type checker guarantees a Dist"),
    }
}

fn int<'p>(n: i64) -> Res<'p> {
    Ok(Value::Int(n))
}

fn float<'p>(x: f64) -> Res<'p> {
    Ok(Value::Float(x))
}

fn bool_<'p>(b: bool) -> Res<'p> {
    Ok(Value::Bool(b))
}

fn int_of(v: &Value<'_>) -> i64 {
    match v {
        Value::Int(n) => *n,
        _ => unreachable!("the type checker guarantees an Int"),
    }
}

fn float_of(v: &Value<'_>) -> f64 {
    match v {
        Value::Float(x) => *x,
        _ => unreachable!("the type checker guarantees a Float"),
    }
}

fn bool_of(v: &Value<'_>) -> bool {
    match v {
        Value::Bool(b) => *b,
        _ => unreachable!("the type checker guarantees a Bool"),
    }
}

fn str_of<'a>(v: &'a Value<'_>) -> &'a str {
    match v {
        Value::Str(s) => s,
        _ => unreachable!("the type checker guarantees a String"),
    }
}

fn list_of<'a, 'p>(v: &'a Value<'p>) -> &'a ValueList<'p> {
    match v {
        Value::List(items) => items,
        _ => unreachable!("the type checker guarantees a List"),
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use kestrel_core::ir::{Atom, EnumInfo, Expr, Program, Tag, VariantInfo};
    use kestrel_syntax::ast::Lit;

    use super::*;

    /// A program with one enum, enough for printing values.
    fn program() -> Program {
        Program {
            enums: vec![EnumInfo {
                name: "Role".into(),
                variants: vec![
                    VariantInfo {
                        name: "Victim".into(),
                        arity: 0,
                    },
                    VariantInfo {
                        name: "Call".into(),
                        arity: 1,
                    },
                ],
            }],
            globals: vec![],
            main: Expr::Ret(Atom::Lit(Lit::Unit)),
        }
    }

    fn call<'p>(op: PrimOp, args: &[Value<'p>]) -> Result<Value<'p>, RuntimeError> {
        let mut sink = Vec::new();
        eval(op, args, Span::default(), &program(), &mut sink)
    }

    fn int_result(op: PrimOp, args: &[Value<'_>]) -> i64 {
        match call(op, args).expect("the primitive succeeds") {
            Value::Int(n) => n,
            other => panic!("expected an Int, got {}", other.kind_name()),
        }
    }

    fn code(op: PrimOp, args: &[Value<'_>]) -> &'static str {
        call(op, args).expect_err("the primitive fails").code
    }

    fn list<'p>(items: impl IntoIterator<Item = Value<'p>>) -> Value<'p> {
        Value::List(items.into_iter().collect())
    }

    #[test]
    fn integer_arithmetic_checks_its_limits() {
        assert_eq!(
            int_result(PrimOp::IntAdd, &[Value::Int(2), Value::Int(3)]),
            5
        );
        assert_eq!(
            int_result(PrimOp::IntDiv, &[Value::Int(7), Value::Int(2)]),
            3
        );
        assert_eq!(
            code(PrimOp::IntDiv, &[Value::Int(1), Value::Int(0)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntRem, &[Value::Int(1), Value::Int(0)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntAdd, &[Value::Int(i64::MAX), Value::Int(1)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntNeg, &[Value::Int(i64::MIN)]),
            codes::ARITHMETIC
        );
        assert_eq!(
            code(PrimOp::IntDiv, &[Value::Int(i64::MIN), Value::Int(-1)]),
            codes::ARITHMETIC
        );
    }

    #[test]
    fn list_primitives_report_their_own_errors() {
        let xs = list([Value::Int(1), Value::Int(2)]);
        assert_eq!(int_result(PrimOp::Len, std::slice::from_ref(&xs)), 2);
        assert_eq!(int_result(PrimOp::Head, std::slice::from_ref(&xs)), 1);
        assert_eq!(int_result(PrimOp::Get, &[xs.clone(), Value::Int(1)]), 2);
        assert_eq!(code(PrimOp::Get, &[xs.clone(), Value::Int(2)]), codes::LIST);
        assert_eq!(code(PrimOp::Get, &[xs, Value::Int(-1)]), codes::LIST);
        assert_eq!(code(PrimOp::Head, &[list([])]), codes::LIST);
        assert_eq!(code(PrimOp::Tail, &[list([])]), codes::LIST);
    }

    #[test]
    fn cons_puts_a_value_in_front() {
        let xs = list([Value::Int(2)]);
        let consed = call(PrimOp::Cons, &[Value::Int(1), xs]).expect("cons succeeds");
        assert_eq!(print_value(&consed, &program()), "[1, 2]");
    }

    #[test]
    fn comparisons_are_structural_and_refuse_functions() {
        let a = Value::Tuple(Rc::from([Value::Int(1), list([Value::Bool(true)])]));
        let b = Value::Tuple(Rc::from([Value::Int(1), list([Value::Bool(true)])]));
        assert!(matches!(
            call(PrimOp::Eq, &[a.clone(), b]),
            Ok(Value::Bool(true))
        ));
        assert!(matches!(
            call(PrimOp::Ne, &[a, Value::Tuple(Rc::from([]))]),
            Ok(Value::Bool(true))
        ));
        let f = Value::Builtin(PrimOp::Len);
        assert_eq!(code(PrimOp::Eq, &[f.clone(), f]), codes::NOT_COMPARABLE);
    }

    #[test]
    fn printing_writes_a_line_to_the_sink() {
        let mut sink = Vec::new();
        let value = Value::Ctor(
            Tag {
                enum_id: 0,
                variant: 1,
            },
            Rc::from([Value::Int(3)]),
        );
        let result = eval(
            PrimOp::Print,
            &[value],
            Span::default(),
            &program(),
            &mut sink,
        );
        assert!(matches!(result, Ok(Value::Unit)));
        assert_eq!(String::from_utf8(sink).expect("UTF-8"), "Call(3)\n");
    }

    /// Constructors now build distributions, and a bad parameter is K0506 with
    /// the span of the call.
    #[test]
    fn constructors_build_distributions_or_report_k0506() {
        // σ = 0.1 puts the density at the mean above one, which is exactly the
        // case that proves `log_prob` may be positive: it is a log density, not a
        // log probability.
        let d = call(PrimOp::Normal, &[Value::Float(0.0), Value::Float(0.1)]).expect("valid");
        match &d {
            Value::Dist(_) => {}
            other => panic!("expected a distribution, got {}", other.kind_name()),
        }
        let at_mean = call(PrimOp::LogProb, &[d.clone(), Value::Float(0.0)]).expect("log_prob");
        match at_mean {
            Value::Float(x) => assert!(x > 0.0, "log density at the mean is positive: {x}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        assert_eq!(
            code(PrimOp::Normal, &[Value::Float(0.0), Value::Float(0.0)]),
            codes::BAD_PARAMETER,
            "σ must be positive"
        );
        assert_eq!(
            code(PrimOp::Poisson, &[Value::Float(f64::NAN)]),
            codes::BAD_PARAMETER
        );
        assert_eq!(
            code(PrimOp::Bernoulli, &[Value::Float(f64::INFINITY)]),
            codes::BAD_PARAMETER
        );
        // `Categorical` takes the list of pairs the language builds.
        let items = list([
            Value::Tuple(Rc::from([Value::Int(1), Value::Float(1.0)])),
            Value::Tuple(Rc::from([Value::Int(2), Value::Float(3.0)])),
        ]);
        let categorical = call(PrimOp::Categorical, &[items]).expect("valid");
        match call(PrimOp::Prob, &[categorical, Value::Int(2)]).expect("prob") {
            Value::Float(p) => assert!((p - 0.75).abs() < 1e-12, "p(2) = {p}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
    }

    /// A query that does not apply to this kind of distribution is K0510, and
    /// the message names both the query and the kind.
    #[test]
    fn inapplicable_queries_report_k0510() {
        let normal = call(PrimOp::Normal, &[Value::Float(0.0), Value::Float(1.0)]).expect("valid");
        for query in [PrimOp::LogEvidence, PrimOp::Ess, PrimOp::Samples] {
            let error = call(query, std::slice::from_ref(&normal)).expect_err("not applicable");
            assert_eq!(error.code, codes::NOT_APPLICABLE, "{}", query.name());
            assert!(
                error.message.contains(query.name()) && error.message.contains("встроенного"),
                "{}",
                error.message
            );
        }
        // `table` needs a finite support, which a normal distribution has not.
        assert_eq!(
            code(PrimOp::Table, std::slice::from_ref(&normal)),
            codes::NOT_APPLICABLE
        );
        // Beta and Gamma quantiles are the two v0.1 leaves out.
        let beta = call(PrimOp::Beta, &[Value::Float(2.0), Value::Float(3.0)]).expect("valid");
        assert_eq!(
            code(PrimOp::Quantile, &[beta, Value::Float(0.5)]),
            codes::NOT_APPLICABLE
        );
        // A probability outside [0, 1] is a bad argument, not an inapplicable one.
        assert_eq!(
            code(PrimOp::Quantile, &[normal, Value::Float(1.5)]),
            codes::BAD_PARAMETER
        );
    }

    /// The queries that do apply return what the language expects.
    #[test]
    fn applicable_queries_answer() {
        let die = call(PrimOp::UniformInt, &[Value::Int(1), Value::Int(6)]).expect("valid");
        match call(PrimOp::Mean, std::slice::from_ref(&die)).expect("mean") {
            Value::Float(x) => assert!((x - 3.5).abs() < 1e-12, "mean = {x}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        match call(PrimOp::Quantile, &[die.clone(), Value::Float(0.5)]).expect("quantile") {
            Value::Float(x) => assert!((x - 3.0).abs() < 1e-12, "median = {x}"),
            other => panic!("expected a Float, got {}", other.kind_name()),
        }
        // `table` of a finite support is a list of value–probability pairs.
        match call(PrimOp::Table, &[die]).expect("table") {
            Value::List(items) => {
                assert_eq!(items.len(), 6);
                let total: f64 = items
                    .iter()
                    .map(|item| match item {
                        Value::Tuple(fields) => match fields[1] {
                            Value::Float(p) => p,
                            _ => panic!("the second field is a probability"),
                        },
                        _ => panic!("pairs"),
                    })
                    .sum();
                assert!((total - 1.0).abs() < 1e-12, "probabilities sum to {total}");
            }
            other => panic!("expected a list, got {}", other.kind_name()),
        }
    }
}
```


- [ ] **Шаг 6: Добавить проверки `NaN`/`±∞` в машину**

`observe` и `factor` — единственные места, где значение попадает в вес помимо распределения, поэтому § 4.9 проверяется здесь.

**Edit:** `crates/kestrel-machine/src/machine.rs`

Заменить:

```rust
                let dist = self.atom(d);
                let value = self.atom(v);
                let (addr, next) = self.addr.choice(*site);
```

на:

```rust
                let dist = self.atom(d);
                let value = self.atom(v);
                // § 4.9: `NaN` in an observation is an error, while `±∞` is just
                // a value outside the support and leaves that to `log_prob`.
                if let Value::Float(x) = &value {
                    if x.is_nan() {
                        return Some(Step::Error(RuntimeError::new(
                            codes::BAD_PARAMETER,
                            "`observe` получил `NaN` вместо наблюдения",
                            c.span,
                        )));
                    }
                }
                let (addr, next) = self.addr.choice(*site);
```

**Edit:** `crates/kestrel-machine/src/machine.rs`

Заменить:

```rust
                    _ => unreachable!("`factor` takes a Float"),
                };
                Some(Step::Factor {
```

на:

```rust
                    _ => unreachable!("`factor` takes a Float"),
                };
                // § 4.9: `NaN` and `+∞` are errors; `-∞` is how a program rejects
                // a trace, and `condition(false)` relies on it.
                if log_w.is_nan() || log_w == f64::INFINITY {
                    return Some(Step::Error(RuntimeError::new(
                        codes::BAD_PARAMETER,
                        format!("`factor` получил недопустимый вес {log_w}"),
                        c.span,
                    )));
                }
                Some(Step::Factor {
```


- [ ] **Шаг 7: Убрать из Core IR признак, который больше ничего не значит**

Машина умеет все вероятностные операции, поэтому `needs_distributions` некому спрашивать.

**Edit:** `crates/kestrel-core/src/prim.rs`

Заменить:

```rust
        }
    }

    /// Whether the operation needs distributions, which arrive in plan 4.
    pub fn needs_distributions(self) -> bool {
        use PrimOp::*;
        matches!(
            self,
            Bernoulli
                | Categorical
                | UniformInt
                | Binomial
                | Poisson
                | Normal
                | Uniform
                | Beta
                | Gamma
                | Exponential
                | Prob
                | LogProb
                | Mean
                | Variance
                | Quantile
                | Table
                | Samples
                | LogEvidence
                | Ess
        )
    }
}
```

на:

```rust
        }
    }
}
```


- [ ] **Шаг 8: Убедиться, что тесты проходят**

Выполнить: `cargo test -p kestrel-machine`
Ожидается: PASS: новые коды приходят там, где их ждут; `sample` и `infer` по-прежнему дают K0505, потому что драйвера ещё нет


- [ ] **Шаг 9: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-core/src/prim.rs crates/kestrel-machine/src/error.rs crates/kestrel-machine/src/machine.rs crates/kestrel-machine/src/prim.rs crates/kestrel-machine/src/value.rs crates/kestrel-machine/tests/errors.rs
git commit -m "feat(machine): distributions as values, queries, K0506-K0512"
```


---

### Задача 4: Крейт вывода `kestrel-infer`

**Files:**
- Create: `crates/kestrel-infer/Cargo.toml`, `crates/kestrel-infer/src/lib.rs`, `crates/kestrel-infer/src/driver.rs`
- Modify: `Cargo.toml`
- Test: `crates/kestrel-infer/tests/common/mod.rs`, `crates/kestrel-infer/tests/strategies.rs`, `crates/kestrel-infer/tests/nested.rs`, `crates/kestrel-infer/tests/printing.rs`

**Interfaces:**
- Consumes: `kestrel_machine::{run, Machine, Step, Resume, Value, Dist, Addr, RuntimeError, codes}`, `kestrel_core::ir::Program`.
- Produces: `pub struct Limits { fuel: u64, max_paths: u64, max_depth: u32 }` с `Default`; `pub fn program_seed(u64) -> [u8; 32]`; `pub fn infer_seed(&[u8; 32], &Addr) -> [u8; 32]`; `pub enum Strategy { Forward(usize), Enumerate, Importance(usize), Mh(usize, usize), Smc(usize) }` с `name()` и `decode_strategy`; `pub fn infer(...) -> Result<Rc<Dist>, RuntimeError>`; `pub fn run_program(&Program, &mut dyn Write, &Limits, u64) -> Result<(), RuntimeError>` — её и вызывает CLI в задаче 5.

- [ ] **Шаг 1: Создать крейт и подключить его к workspace**

Крейт зависит от машины и от ядра, но не от типов: стратегия декодируется из таблицы enum самой программы, по имени варианта.

**Edit:** `Cargo.toml`

Заменить:

```toml
kestrel-machine = { path = "crates/kestrel-machine" }
```

на:

```toml
kestrel-machine = { path = "crates/kestrel-machine" }
kestrel-infer = { path = "crates/kestrel-infer" }
```

**Edit:** `Cargo.toml`

Заменить:

```toml
rand_chacha = "0.10"
```

на:

```toml
rand_chacha = "0.10"
siphasher = "1.0"
```

**File:** `crates/kestrel-infer/Cargo.toml`

```toml
[package]
name = "kestrel-infer"
version.workspace = true
edition.workspace = true
rust-version.workspace = true

[dependencies]
kestrel-core.workspace = true
kestrel-machine.workspace = true
kestrel-syntax.workspace = true
rand_chacha.workspace = true
rand_core.workspace = true
siphasher.workspace = true

[dev-dependencies]
# The tests compile Kestrel programs; the driver itself never looks at types.
kestrel-types.workspace = true
insta.workspace = true
```


- [ ] **Шаг 2: Описать поведение тестами**

Ответы в тестах посчитаны вне кода: апостериорные вероятности, `log Z` и средние заданы числами, которые получены аналитически, а не снятием с реализации.

**File:** `crates/kestrel-infer/tests/common/mod.rs`

```rust
//! Compiles a Kestrel program and runs it through the inference driver.

#![allow(dead_code)]

use kestrel_core::Program;
use kestrel_infer::{Limits, run_program};
use kestrel_machine::RuntimeError;

pub fn compile(src: &str) -> Program {
    let parsed = kestrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let checked = kestrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        checked.diagnostics
    );
    kestrel_core::lower(&checked.hir.expect("no errors, so HIR exists"))
}

/// Output and the error, if the program stopped with one.
pub fn run_with(src: &str, limits: &Limits, seed: u64) -> (String, Option<RuntimeError>) {
    let program = compile(src);
    let mut out = Vec::new();
    let result = run_program(&program, &mut out, limits, seed);
    (
        String::from_utf8(out).expect("output is UTF-8"),
        result.err(),
    )
}

/// The program's output with the default limits; panics if it fails.
pub fn out(src: &str) -> String {
    let (text, error) = run_with(src, &Limits::default(), 0);
    assert!(error.is_none(), "unexpected error: {:#?}", error);
    text
}

/// The program's output with a given seed.
pub fn out_seeded(src: &str, seed: u64) -> String {
    let (text, error) = run_with(src, &Limits::default(), seed);
    assert!(error.is_none(), "unexpected error: {:#?}", error);
    text
}

/// The error the program stops with; panics if it succeeds.
pub fn err(src: &str) -> RuntimeError {
    let (_, error) = run_with(src, &Limits::default(), 0);
    error.expect("the program was expected to fail")
}

/// Every number the program printed, in order.
pub fn numbers(text: &str) -> Vec<f64> {
    text.lines()
        .filter_map(|line| line.trim().parse::<f64>().ok())
        .collect()
}

/// Asserts a relative (or, near zero, absolute) closeness.
pub fn close(got: f64, want: f64, tol: f64, what: &str) {
    let scale = want.abs().max(1.0);
    assert!(
        (got - want).abs() <= tol * scale,
        "{what}: got {got}, want {want}"
    );
}
```

**File:** `crates/kestrel-infer/tests/strategies.rs`

```rust
//! The three strategies of plan 4 against answers derived outside the code
//! (spec § 10).

mod common;

use common::{close, err, numbers, out, run_with};
use kestrel_infer::Limits;
use kestrel_machine::codes;

/// «Жертва или преступник»: a two-point prior and three Poisson observations,
/// whose posterior and evidence are worked out by hand.
///
/// P(Victim | 6,7,9) = 0.5·∏Pois(c|3) / (0.5·∏Pois(c|3) + 0.5·∏Pois(c|8)),
/// which is 0.0013883588819953744; log Z = −6.850283993215383.
const VICTIM: &str = "\
enum Role { Victim, Perpetrator }

model who(calls: List<Int>) -> Role {
    let role = sample(Categorical([(Victim, 0.5), (Perpetrator, 0.5)]))
    let rate = match role {
        Victim => 3.0
        Perpetrator => 8.0
    }
    for c in calls {
        observe(Poisson(rate), c)
    }
    role
}
";

/// Three candidate coin biases with equal priors (1/3 each) and the flips
/// `true, true, false`. Likelihoods p²(1−p): 0.046875, 0.125, 0.140625, summing
/// to 0.3125. So P(p = 0.75) = 0.45, the posterior mean is 0.575, and the
/// evidence is (1/3)·0.3125 = 0.10416666… — the prior weights belong in it.
const COIN: &str = "\
model coin(flips: List<Bool>) -> Float {
    let p = sample(Categorical([(0.25, 1.0), (0.5, 1.0), (0.75, 1.0)]))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
";

#[test]
fn enumerate_is_exact_on_a_two_point_prior() {
    let src = format!(
        "{VICTIM}\
let post = infer(Enumerate, who([6, 7, 9]))
print(post.prob(Victim))
print(post.log_evidence)
print(post.prob(Perpetrator))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.0013883588819953744, 1e-12, "P(Victim | data)");
    close(values[1], -6.850283993215383, 1e-12, "log evidence");
    close(
        values[2],
        1.0 - 0.0013883588819953744,
        1e-12,
        "P(Perpetrator)",
    );
}

#[test]
fn enumerate_is_exact_on_a_grid_of_biases() {
    let src = format!(
        "{COIN}\
let post = infer(Enumerate, coin([true, true, false]))
print(post.prob(0.75))
print(post.mean)
print(post.log_evidence)
print(len(post.table))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.45, 1e-12, "P(p = 0.75)");
    close(values[1], 0.575, 1e-12, "posterior mean");
    close(values[2], (0.3125 / 3.0_f64).ln(), 1e-12, "log evidence");
    close(values[3], 3.0, 0.0, "three values in the table");
}

/// Equal results collapse into one row, and `condition` prunes a branch without
/// leaving a zero-probability entry behind.
#[test]
fn enumerate_aggregates_and_prunes() {
    let src = "\
model parity(n: Int) -> Bool {
    let k = sample(UniformInt(1, 4))
    k % 2 == 0
}
let post = infer(Enumerate, parity(0))
print(post.prob(true))
print(len(post.table))

model picky() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 2)
    k
}
let kept = infer(Enumerate, picky())
print(kept.prob(3))
print(len(kept.table))
print(kept.log_evidence)
";
    let values = numbers(&out(src));
    close(values[0], 0.5, 1e-12, "two of four are even");
    close(values[1], 2.0, 0.0, "true and false only");
    close(values[2], 0.5, 1e-12, "3 and 4 survive equally");
    close(values[3], 2.0, 0.0, "pruned branches leave no rows");
    close(
        values[4],
        0.5_f64.ln(),
        1e-12,
        "half the prior mass survives",
    );
}

/// `Importance` estimates what `Enumerate` computes exactly, and its evidence
/// estimate lands near the exact one.
#[test]
fn importance_agrees_with_enumerate() {
    let src = format!(
        "{COIN}\
let exact = infer(Enumerate, coin([true, true, false]))
let sampled = infer(Importance(20000), coin([true, true, false]))
print(exact.prob(0.75))
print(sampled.prob(0.75))
print(exact.log_evidence)
print(sampled.log_evidence)
print(sampled.ess)
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.45, 1e-12, "exact P(0.75)");
    close(values[2], (0.3125 / 3.0_f64).ln(), 1e-12, "exact log Z");
    let ess = values[4];
    assert!(
        ess > 1000.0 && ess <= 20000.0,
        "effective sample size is {ess}"
    );
    // The tolerance comes from the estimator rather than from taste: four
    // standard errors of a proportion at this effective sample size. A materially
    // noisier implementation fails even though the numbers stay plausible.
    let se = (0.45 * 0.55 / ess).sqrt();
    assert!(
        (values[1] - 0.45).abs() <= 4.0 * se,
        "sampled P(0.75) = {} is more than four standard errors ({se:.4}) from 0.45",
        values[1]
    );
    // The evidence estimate is checked the same way, on the log scale.
    let log_se = (1.0 / ess).sqrt();
    assert!(
        (values[3] - (0.3125 / 3.0_f64).ln()).abs() <= 4.0 * log_se,
        "estimated log Z = {} is too far from the exact value",
        values[3]
    );
}

/// `Forward` ignores the observations, so it reproduces the prior.
#[test]
fn forward_ignores_conditioning() {
    let src = format!(
        "{COIN}\
let prior = infer(Forward(20000), coin([true, true, false]))
print(prior.prob(0.75))
print(prior.mean)
print(prior.ess)
"
    );
    let values = numbers(&out(&src));
    close(values[0], 1.0 / 3.0, 0.02, "prior P(0.75)");
    close(values[1], 0.5, 0.02, "prior mean");
    close(values[2], 20000.0, 1.0, "equal weights, so ESS = n");
    // Forward reports no evidence at all.
    let evidence = err(&format!(
        "{COIN}\
let prior = infer(Forward(10), coin([true]))
print(prior.log_evidence)
"
    ));
    assert_eq!(evidence.code, codes::NOT_APPLICABLE);
    assert!(
        evidence.message.contains("log_evidence") && evidence.message.contains("выборочного"),
        "{}",
        evidence.message
    );
}

#[test]
fn enumerate_needs_a_finite_support() {
    let counted = err("\
model m() -> Int {
    sample(Poisson(2.0))
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(counted.code, codes::NO_SUPPORT);
    assert!(
        counted.message.contains("Enumerate") && counted.message.contains("Poisson"),
        "the message must name the distribution: {}",
        counted.message
    );
    let continuous = err("\
model m() -> Float {
    sample(Normal(0.0, 1.0))
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(continuous.code, codes::NO_SUPPORT);
    assert!(
        continuous.message.contains("Normal"),
        "the message must name the distribution: {}",
        continuous.message
    );
}

/// A support too large to expand fails immediately, before it is built, and so
/// does a model with more paths than the budget allows.
#[test]
fn enumerate_respects_the_path_budget() {
    let huge = err("\
model m() -> Int {
    sample(UniformInt(0, 1000000000000))
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(huge.code, codes::TOO_MANY_PATHS);
    assert!(
        huge.message.contains("1000000000001"),
        "the message names the support size: {}",
        huge.message
    );

    // Two dice have 36 paths, which a budget of ten cannot hold.
    let src = "\
model dice() -> Int {
    let a = sample(UniformInt(1, 6))
    let b = sample(UniformInt(1, 6))
    a + b
}
let d = infer(Enumerate, dice())
print(d.mean)
";
    let limits = Limits {
        max_paths: 10,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("ten paths are not enough");
    assert_eq!(error.code, codes::TOO_MANY_PATHS);
    // With room for all of them the answer is the exact mean of two dice.
    let values = numbers(&out(src));
    close(values[0], 7.0, 1e-12, "mean of two dice");
}

/// A posterior that conditions everything away does not exist, and that is
/// K0512 — not a failure of the program's own arithmetic.
#[test]
fn everything_rejected_is_k0512() {
    let exact = err("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(Enumerate, m())
print(d.mean)
");
    assert_eq!(exact.code, codes::ZERO_LIKELIHOOD);
    // Four values of `k`, four rejections: the number counts branches that
    // actually died, not the branchings the walk opened along the way.
    assert!(
        exact.message.contains("Enumerate") && exact.message.contains("4 отброшено"),
        "the message must name the strategy and count what it rejected: {}",
        exact.message
    );
    let sampled = err("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(Importance(100), m())
print(d.mean)
");
    assert_eq!(sampled.code, codes::ZERO_LIKELIHOOD);
    assert!(
        sampled.message.contains("Importance") && sampled.message.contains("100"),
        "the message must name the strategy and the number of executions: {}",
        sampled.message
    );
    // `Forward` has no weights, so nothing it does can be rejected — the same
    // model simply returns the prior.
    let forward = out("\
model m() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(Forward(50), m())
print(d.mean)
");
    close(numbers(&forward)[0], 2.5, 0.6, "the prior mean of 1..4");
}

#[test]
fn strategy_parameters_are_validated() {
    for (strategy, what) in [
        ("Forward(0)", "n"),
        ("Importance(0)", "n"),
        ("Importance(-5)", "n"),
        ("MH(0, 10)", "n"),
        ("MH(10, -1)", "burn"),
        ("SMC(0)", "n"),
    ] {
        let src = format!(
            "\
model m() -> Int {{
    1
}}
let d = infer({strategy}, m())
print(1)
"
        );
        let error = err(&src);
        assert_eq!(error.code, codes::BAD_PARAMETER, "{strategy}");
        assert!(
            error.message.contains(what),
            "{strategy}: {}",
            error.message
        );
    }
}

#[test]
fn mh_and_smc_are_still_missing() {
    for strategy in ["MH(100, 10)", "SMC(100)"] {
        let src = format!(
            "\
model m() -> Int {{
    1
}}
let d = infer({strategy}, m())
print(1)
"
        );
        let error = err(&src);
        assert_eq!(error.code, codes::NO_STRATEGY, "{strategy}");
        let name = strategy.split('(').next().expect("a name");
        assert!(error.message.contains(name), "{}", error.message);
    }
}

/// The step limit is per execution and spans every stop the model makes, so a
/// model with many observations exhausts a small budget instead of resetting it
/// at each stop (§ 7.6).
#[test]
fn fuel_spans_a_whole_execution() {
    let src = "\
model chatty(data: List<Int>) -> Int {
    let rate = sample(UniformInt(1, 2))
    for d in data {
        observe(Poisson(to_float(rate)), d)
    }
    rate
}
let d = infer(Enumerate, chatty(range(0, 40)))
print(d.mean)
";
    // Forty observations take far more than 200 steps in one execution.
    let limits = Limits {
        fuel: 200,
        ..Limits::default()
    };
    let (_, error) = run_with(src, &limits, 0);
    let error = error.expect("200 steps cannot cover forty observations");
    assert_eq!(error.code, codes::OUT_OF_FUEL);
    // With the default budget the same model finishes.
    let values = numbers(&out(src));
    assert!(
        (1.0..=2.0).contains(&values[0]),
        "the posterior mean of a two-point prior is {}",
        values[0]
    );
}
```

**File:** `crates/kestrel-infer/tests/nested.rs`

```rust
//! Nested inference, seeds and reproducibility (spec § 5, § 7.4, § 7.5).

mod common;

use common::{close, err, numbers, out, out_seeded, run_with};
use kestrel_infer::{Limits, infer_seed, program_seed};
use kestrel_machine::{Addr, codes};
use siphasher::sip::SipHasher13;

/// Two independent judgements, each an exact posterior, combined by an outer
/// model — the case `examples/nested.ksr` is built on.
///
/// With one observation each, P(victim | 4) = 0.7458657565253299 and
/// P(victim | 9) = 0.021301142628965066, so the sum of the two indicators has
/// P(2) = 0.015887792861806985, P(1) = 0.7353913134306811 and mean
/// 0.767166899154295. Both levels use `Enumerate`, so the whole answer is exact
/// (§ 7.5: the targets coincide exactly when every nested `infer` is exact).
const TEAM: &str = "\
model who(c: Int) -> Bool {
    let victim = sample(Bernoulli(0.5))
    let rate = if victim { 3.0 } else { 8.0 }
    observe(Poisson(rate), c)
    victim
}

fn score(b: Bool) -> Int {
    if b { 1 } else { 0 }
}

model team(a: Int, b: Int) -> Int {
    let x = sample(infer(Enumerate, who(a)))
    let y = sample(infer(Enumerate, who(b)))
    score(x) + score(y)
}
";

#[test]
fn nested_enumerate_is_exact() {
    let src = format!(
        "{TEAM}\
let d = infer(Enumerate, team(4, 9))
print(d.prob(2))
print(d.prob(1))
print(d.prob(0))
print(d.mean)
print(len(d.table))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.015887792861806985, 1e-12, "P(both victims)");
    close(values[1], 0.7353913134306811, 1e-12, "P(exactly one)");
    close(values[2], 0.24872089370751196, 1e-12, "P(neither)");
    close(values[3], 0.767166899154295, 1e-12, "mean");
    close(values[4], 3.0, 0.0, "three outcomes");
}

/// A sampling strategy outside an exact inner one lands near the same answer.
#[test]
fn nested_inference_under_a_sampling_strategy() {
    let src = format!(
        "{TEAM}\
let d = infer(Importance(4000), team(4, 9))
print(d.mean)
print(d.prob(1))
"
    );
    let values = numbers(&out(&src));
    close(values[0], 0.767166899154295, 0.05, "mean");
    close(values[1], 0.7353913134306811, 0.05, "P(exactly one)");
}

/// Nesting is bounded: sixteen levels are allowed, the seventeenth is K0509.
#[test]
fn nesting_is_limited_in_depth() {
    let deep = "\
model chain(k: Int) -> Int {
    if k == 0 {
        0
    } else {
        sample(infer(Enumerate, chain(k - 1)))
    }
}
";
    // Well inside the limit.
    let ok = format!("{deep}let d = infer(Enumerate, chain(8))\nprint(d.mean)\n");
    close(numbers(&out(&ok))[0], 0.0, 1e-12, "the chain returns zero");

    let too_deep = format!("{deep}let d = infer(Enumerate, chain(20))\nprint(d.mean)\n");
    let error = err(&too_deep);
    assert_eq!(error.code, codes::TOO_DEEP);
    assert!(error.message.contains("16"), "{}", error.message);

    // The limit is a parameter, so a smaller one bites earlier.
    let limits = Limits {
        max_depth: 3,
        ..Limits::default()
    };
    let (_, error) = run_with(
        &format!("{deep}let d = infer(Enumerate, chain(5))\nprint(d.mean)\n"),
        &limits,
        0,
    );
    assert_eq!(
        error.expect("three levels are not enough").code,
        codes::TOO_DEEP
    );
}

/// One seed, one output — byte for byte (§ 7.4).
#[test]
fn the_same_seed_reproduces_the_run() {
    let src = "\
model noisy() -> Float {
    sample(Normal(0.0, 1.0))
}
let d = infer(Importance(500), noisy())
print(d.mean)
print(d.variance)
";
    let first = out_seeded(src, 0);
    let again = out_seeded(src, 0);
    assert_eq!(first, again, "the same seed must reproduce the output");
    let other = out_seeded(src, 1);
    assert_ne!(first, other, "a different seed must change the output");
    // Still the right distribution: the prior has mean 0 and variance 1.
    let values = numbers(&first);
    close(values[0], 0.0, 0.15, "sample mean");
    close(values[1], 1.0, 0.25, "sample variance");
}

/// Two `infer` calls draw from streams derived from their own addresses, so one
/// of them does not shift when the other appears (§ 7.4).
#[test]
fn infer_calls_are_independent_of_each_other() {
    let model = "\
model noisy() -> Float {
    sample(Normal(0.0, 1.0))
}
";
    let alone = out(&format!(
        "{model}let a = infer(Importance(200), noisy())\nprint(a.mean)\n"
    ));
    let with_neighbour = out(&format!(
        "{model}\
let a = infer(Importance(200), noisy())
print(a.mean)
let b = infer(Importance(200), noisy())
print(b.mean)
"
    ));
    let first_line = with_neighbour.lines().next().expect("at least one line");
    assert_eq!(
        alone.trim(),
        first_line,
        "the first result must not depend on what follows it"
    );
    // And the two are not the same draw: different addresses, different streams.
    let values = numbers(&with_neighbour);
    assert!(
        (values[0] - values[1]).abs() > 1e-9,
        "two infer calls must not share a stream: {values:?}"
    );
}

/// The seed of an `infer` depends on its address and on the context, and on
/// nothing else.
#[test]
fn seeds_come_from_the_address_and_the_context() {
    let context = program_seed(0);
    let root = Addr::root();
    let (first, rest) = root.choice(1);
    let (second, _) = rest.choice(1);
    let (elsewhere, _) = Addr::root().choice(2);

    assert_eq!(
        infer_seed(&context, &first),
        infer_seed(&context, &first),
        "the same address and context give the same seed"
    );
    assert_ne!(
        infer_seed(&context, &first),
        infer_seed(&context, &second),
        "a second visit to the same site is a different address"
    );
    assert_ne!(
        infer_seed(&context, &first),
        infer_seed(&context, &elsewhere),
        "another site is another stream"
    );
    assert_ne!(
        infer_seed(&context, &first),
        infer_seed(&program_seed(1), &first),
        "another program seed is another stream"
    );
    // The derivation fills all 32 bytes rather than leaving most of them zero.
    let seed = infer_seed(&context, &first);
    assert!(
        seed.iter().filter(|b| **b != 0).count() > 24,
        "the seed looks unmixed: {seed:?}"
    );
}

/// The derivation re-built from the recipe § 5 of the spec states — the keys,
/// the order of the hashed fields, the block index and the byte order — rather
/// than from `infer_seed`. A consistently wrong scheme fails here even though it
/// would satisfy every property above; SipHash-1-3 itself is the `siphasher`
/// crate's, tested upstream against the reference vectors.
#[test]
fn the_seed_follows_the_recipe_in_the_spec() {
    use std::hash::Hasher;

    const K0: u64 = 0x6b65_7374_7265_6c34;
    const K1: u64 = 0x696e_6665_725f_7334;

    let context = program_seed(7);
    let (addr, _) = Addr::root().choice(3);

    let mut expected = [0u8; 32];
    for block in 0..4u64 {
        let mut hasher = SipHasher13::new_with_keys(K0 ^ block, K1);
        hasher.write(&context);
        hasher.write(&addr.hash_key().to_le_bytes());
        hasher.write(&[block as u8]);
        let word = hasher.finish().to_le_bytes();
        let at = 8 * block as usize;
        expected[at..at + 8].copy_from_slice(&word);
    }

    assert_eq!(
        infer_seed(&context, &addr),
        expected,
        "the derivation must match the recipe of § 5"
    );
}

/// A pinned vector on top of the recipe: it cannot catch a scheme that is wrong
/// in the same way in both places, but it does catch the derivation changing.
#[test]
fn the_seed_derivation_is_pinned() {
    let (addr, _) = Addr::root().choice(1);
    let seed = infer_seed(&program_seed(0), &addr);
    insta::assert_debug_snapshot!(seed, @r#"
    [
        47,
        22,
        103,
        167,
        241,
        92,
        76,
        228,
        71,
        254,
        92,
        222,
        37,
        44,
        12,
        204,
        177,
        34,
        69,
        1,
        128,
        171,
        138,
        178,
        237,
        238,
        46,
        98,
        5,
        76,
        108,
        141,
    ]
    "#);
}

/// `print` inside a model is observable once per execution, in a deterministic
/// order (§ 5).
#[test]
fn print_inside_a_model_runs_once_per_execution() {
    let enumerated = out("\
model noisy() -> Int {
    let k = sample(UniformInt(1, 3))
    print(k)
    k
}
let d = infer(Enumerate, noisy())
print(d.mean)
");
    let lines: Vec<&str> = enumerated.lines().collect();
    assert_eq!(
        lines[..3],
        ["1", "2", "3"],
        "one line per branch, in support order: {lines:?}"
    );
    close(numbers(&enumerated)[3], 2.0, 1e-12, "mean of 1..3");

    let sampled = out("\
model noisy() -> Int {
    let k = sample(UniformInt(1, 3))
    print(k)
    k
}
let d = infer(Forward(5), noisy())
print(d.mean)
");
    assert_eq!(
        sampled.lines().count(),
        6,
        "five particles print once each, then the mean: {sampled:?}"
    );
}
```

**File:** `crates/kestrel-infer/tests/printing.rs`

```rust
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
```


- [ ] **Шаг 3: Убедиться, что тесты не собираются**

Выполнить: `cargo test -p kestrel-infer`
Ожидается: FAIL: `kestrel_infer::{Limits, Strategy, infer_seed, program_seed, run_program}` ещё не существуют


- [ ] **Шаг 4: Написать публичный слой крейта**

Лимиты, seed-ы и декодирование стратегии — то, что видно снаружи; сам перебор живёт в `driver.rs`.

**File:** `crates/kestrel-infer/src/lib.rs`

```rust
//! Inference (plan-4 spec § 5): the strategies `Forward`, `Enumerate` and
//! `Importance`, and the recursion that makes a nested `infer` an ordinary
//! deterministic operator of its address (§ 7.5 of the main spec).
//!
//! The machine stops on every probabilistic operation and hands control here;
//! it never generates randomness itself. This crate does not depend on
//! `kestrel-types`: a strategy value is decoded from the program's own enum
//! table, by variant name.

mod driver;

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::Program;
use kestrel_machine::value::ModelValue;
use kestrel_machine::{Addr, Dist, RuntimeError, Value, codes};
use kestrel_syntax::Span;
use siphasher::sip::SipHasher13;

/// Limits of one inference run (§ 7.6 of the main spec).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Machine steps for a single execution.
    pub fuel: u64,
    /// Completed `Enumerate` paths, and the largest support it may expand.
    pub max_paths: u64,
    /// How deeply `infer` may nest.
    pub max_depth: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            fuel: 100_000_000,
            max_paths: 1_000_000,
            max_depth: 16,
        }
    }
}

/// The seed of the top-level program, from `--seed` (0 by default).
pub fn program_seed(seed: u64) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    bytes
}

/// The seed of one `infer`: `hash(context seed, address)`, expanded to the 32
/// bytes ChaCha20 needs (§ 7.4).
///
/// The address carries the path, the site and the number of the access, so two
/// `infer` calls always get independent streams, while the same address in
/// different executions — different particles, different chain states, different
/// `Enumerate` paths — gets the same one. That is deliberate: it makes `infer` a
/// deterministic function of its address, which is what § 7.5 builds on.
pub fn infer_seed(context: &[u8; 32], addr: &Addr) -> [u8; 32] {
    // Fixed keys: the derivation must not change between runs or versions.
    const K0: u64 = 0x6b65_7374_7265_6c34;
    const K1: u64 = 0x696e_6665_725f_7334;
    let mut seed = [0u8; 32];
    for (block, chunk) in seed.chunks_mut(8).enumerate() {
        let mut hasher = SipHasher13::new_with_keys(K0 ^ block as u64, K1);
        std::hash::Hasher::write(&mut hasher, context);
        std::hash::Hasher::write(&mut hasher, &addr.hash_key().to_le_bytes());
        std::hash::Hasher::write(&mut hasher, &[block as u8]);
        let word = std::hash::Hasher::finish(&hasher);
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    seed
}

/// A strategy, decoded from the prelude enum `Strategy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    Forward(usize),
    Enumerate,
    Importance(usize),
    /// Plan 5; recognized so the error can name it.
    Mh(usize, usize),
    /// Plan 5.
    Smc(usize),
}

impl Strategy {
    pub fn name(self) -> &'static str {
        match self {
            Strategy::Forward(_) => "Forward",
            Strategy::Enumerate => "Enumerate",
            Strategy::Importance(_) => "Importance",
            Strategy::Mh(..) => "MH",
            Strategy::Smc(_) => "SMC",
        }
    }
}

/// Decodes a `Strategy` value by variant name from the program's enum table:
/// the driver knows nothing about the prelude's numbering.
pub fn decode_strategy(
    program: &Program,
    value: &Value<'_>,
    span: Span,
) -> Result<Strategy, RuntimeError> {
    let (tag, fields) = match value {
        Value::Ctor(tag, fields) => (tag, fields),
        _ => unreachable!("the type checker guarantees a Strategy"),
    };
    let name = program.enums[tag.enum_id as usize].variants[tag.variant as usize]
        .name
        .as_str();
    let count = |index: usize, what: &str| -> Result<usize, RuntimeError> {
        let raw = match &fields[index] {
            Value::Int(n) => *n,
            _ => unreachable!("the type checker guarantees an Int"),
        };
        let bound = if what == "burn" { 0 } else { 1 };
        if raw < bound {
            return Err(RuntimeError::new(
                codes::BAD_PARAMETER,
                format!(
                    "у стратегии `{name}` параметр `{what}` равен {raw}, а должен быть не меньше {bound}"
                ),
                span,
            ));
        }
        usize::try_from(raw).map_err(|_| {
            RuntimeError::new(
                codes::BAD_PARAMETER,
                format!("у стратегии `{name}` параметр `{what}` слишком велик: {raw}"),
                span,
            )
        })
    };
    Ok(match name {
        "Forward" => Strategy::Forward(count(0, "n")?),
        "Enumerate" => Strategy::Enumerate,
        "Importance" => Strategy::Importance(count(0, "n")?),
        "MH" => Strategy::Mh(count(0, "n")?, count(1, "burn")?),
        "SMC" => Strategy::Smc(count(0, "n")?),
        other => unreachable!("unknown strategy `{other}`"),
    })
}

/// Runs inference for one `infer` call and returns its distribution.
///
/// `context` is the seed of the enclosing context, `addr` the address of this
/// `infer`, and `depth` how deeply it is nested.
#[allow(clippy::too_many_arguments)]
pub fn infer<'p>(
    program: &'p Program,
    strategy: &Value<'p>,
    model: &ModelValue<'p>,
    context: &[u8; 32],
    addr: &Addr,
    depth: u32,
    limits: &Limits,
    span: Span,
    out: &mut dyn Write,
) -> Result<Rc<Dist<'p>>, RuntimeError> {
    let strategy = decode_strategy(program, strategy, span)?;
    let seed = infer_seed(context, addr);
    driver::Driver {
        program,
        limits,
        out,
    }
    .dispatch(strategy, model, seed, depth, span)
}

/// Runs a whole program, resolving every `infer` it reaches. This replaces the
/// pure-program loop of `kestrel_machine::run_program`.
pub fn run_program(
    program: &Program,
    out: &mut dyn Write,
    limits: &Limits,
    seed: u64,
) -> Result<(), RuntimeError> {
    driver::Driver {
        program,
        limits,
        out,
    }
    .run_main(&program_seed(seed))
}
```


- [ ] **Шаг 5: Написать драйвер**

Один цикл исполнения на все стратегии: различия — в том, что делается с весом и как выбирается следующее состояние.

**File:** `crates/kestrel-infer/src/driver.rs`

```rust
//! The three strategies of plan 4 (spec § 5) over one shared execution loop.
//!
//! Every strategy runs the same machine and differs only in what it does at a
//! `Sample` and at an `Observe`/`Factor`, exactly as § 7.1 of the main spec
//! tabulates it.

use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::Program;
use kestrel_machine::num::{logmeanexp, logsumexp};
use kestrel_machine::value::ModelValue;
use kestrel_machine::{Dist, Machine, RuntimeError, Step, Value, codes, run};
use kestrel_syntax::Span;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

use crate::{Limits, Strategy, infer_seed};

pub struct Driver<'p, 'l, 'o> {
    pub program: &'p Program,
    pub limits: &'l Limits,
    pub out: &'o mut dyn Write,
}

/// What one execution produced: its result and the log weight it accumulated.
struct Outcome<'p> {
    value: Value<'p>,
    log_w: f64,
}

impl<'p> Driver<'p, '_, '_> {
    /// The program's top-level statements, with every `infer` resolved.
    pub fn run_main(&mut self, seed: &[u8; 32]) -> Result<(), RuntimeError> {
        let mut machine = Machine::new(self.program);
        let mut fuel = self.limits.fuel;
        loop {
            match run(machine, &mut fuel, self.out) {
                Step::Done(_) => return Ok(()),
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Infer {
                    strategy,
                    model,
                    addr,
                    k,
                } => {
                    let model = model_of(&model);
                    let dist = self.nested(&strategy, &model, &addr, seed, 0, k.span())?;
                    machine = k.resume(Value::Dist(dist));
                }
                // The type checker keeps `sample`, `observe` and `factor` inside
                // models, and a model only runs under `infer`.
                other => unreachable!("{} at the top level", step_name(&other)),
            }
        }
    }

    pub fn dispatch(
        &mut self,
        strategy: Strategy,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        match strategy {
            Strategy::Forward(n) => self.sampling(model, seed, depth, span, n, false),
            Strategy::Importance(n) => self.sampling(model, seed, depth, span, n, true),
            Strategy::Enumerate => self.enumerate(model, seed, depth, span),
            Strategy::Mh(..) | Strategy::Smc(_) => Err(RuntimeError::new(
                codes::NO_STRATEGY,
                format!(
                    "стратегия `{}` появится в следующей версии",
                    strategy.name()
                ),
                span,
            )),
        }
    }

    /// `Forward(n)` and `Importance(n)`: n independent executions, sampling at
    /// every `Sample`. They differ only in whether the weight is kept.
    fn sampling(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        span: Span,
        n: usize,
        weighted: bool,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        let mut rng = ChaCha20Rng::from_seed(seed);
        let mut points = Vec::with_capacity(n);
        for _ in 0..n {
            let outcome = self.execute(model, &mut rng, &seed, depth, weighted)?;
            points.push((outcome.value, outcome.log_w));
        }
        let weights: Vec<f64> = points.iter().map(|(_, w)| *w).collect();
        if logsumexp(&weights) == f64::NEG_INFINITY {
            let name = if weighted { "Importance" } else { "Forward" };
            return Err(zero_likelihood(
                span,
                format!("стратегия `{name}` получила вес `-inf` на всех {n} выполнениях"),
            ));
        }
        // `Forward` ignores weights entirely, so it reports no evidence; for
        // `Importance` the evidence is the mean of the raw weights, taken before
        // the points are normalized.
        let log_z = weighted.then(|| logmeanexp(&weights));
        let points = if weighted {
            points
        } else {
            points.into_iter().map(|(v, _)| (v, 0.0)).collect()
        };
        Dist::empirical(points, log_z)
            .map(Rc::new)
            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
    }

    /// One execution: sample at every `Sample`, accumulate the weight when the
    /// strategy keeps it, resolve nested `infer` calls on the way.
    fn execute(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        weighted: bool,
    ) -> Result<Outcome<'p>, RuntimeError> {
        let mut machine = Machine::start_model(self.program, model);
        // The step limit is per execution (§ 7.6), so one budget spans the whole
        // run of this model, not each segment between stops.
        let mut fuel = self.limits.fuel;
        let mut log_w = 0.0;
        loop {
            match run(machine, &mut fuel, self.out) {
                Step::Done(value) => return Ok(Outcome { value, log_w }),
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Sample { dist, k, .. } => {
                    let value = dist_of(&dist).sample(rng);
                    machine = k.resume(value);
                }
                Step::Observe { dist, value, k, .. } => {
                    if weighted {
                        log_w += dist_of(&dist).log_prob(&value);
                    }
                    machine = k.resume(Value::Unit);
                }
                Step::Factor { log_w: w, k } => {
                    if weighted {
                        log_w += w;
                    }
                    machine = k.resume(Value::Unit);
                }
                Step::Infer {
                    strategy,
                    model,
                    addr,
                    k,
                } => {
                    let inner = model_of(&model);
                    let dist = self.nested(&strategy, &inner, &addr, seed, depth, k.span())?;
                    machine = k.resume(Value::Dist(dist));
                }
            }
        }
    }

    /// `Enumerate`: depth-first over the support of every `Sample`, with the
    /// weight carried along each path (§ 5).
    fn enumerate(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        // Each entry is a suspended execution with its accumulated weight and its
        // own remaining fuel, because the limit is per execution.
        let mut stack = vec![(
            Machine::start_model(self.program, model),
            0.0_f64,
            self.limits.fuel,
        )];
        let mut done: Vec<(Value<'p>, f64)> = Vec::new();
        // Branches the walk cut off, for the K0512 message. Counted where a
        // branch dies, so the number matches what was actually rejected.
        let mut pruned = 0usize;
        while let Some((machine, log_w, mut fuel)) = stack.pop() {
            match run(machine, &mut fuel, self.out) {
                Step::Done(value) => {
                    done.push((value, log_w));
                    if done.len() as u64 > self.limits.max_paths {
                        return Err(RuntimeError::new(
                            codes::TOO_MANY_PATHS,
                            format!(
                                "`Enumerate` прошёл больше {} путей: увеличьте `--max-paths` или сузьте модель",
                                self.limits.max_paths
                            ),
                            span,
                        ));
                    }
                }
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Sample { dist, addr, k } => {
                    let d = dist_of(&dist);
                    let Some(len) = d.support_len() else {
                        return Err(RuntimeError::new(
                            codes::NO_SUPPORT,
                            format!(
                                "`Enumerate` встретил `sample` распределения `{}` без конечного носителя по адресу {addr}",
                                d.name()
                            ),
                            k.span(),
                        ));
                    };
                    // Checked before the support is built: a range of 10^12 values
                    // must fail here rather than exhaust memory.
                    let room = self
                        .limits
                        .max_paths
                        .saturating_sub(done.len() as u64 + stack.len() as u64);
                    if len > room as u128 {
                        return Err(RuntimeError::new(
                            codes::TOO_MANY_PATHS,
                            format!(
                                "`Enumerate` не может перебрать носитель из {len} значений: осталось {room} путей из `--max-paths`"
                            ),
                            k.span(),
                        ));
                    }
                    let support = d.support().expect("a finite support was just measured");
                    // Pushed in reverse so the walk visits the support in order,
                    // which makes the output of `print` inside a model predictable.
                    for (value, log_p) in support.into_iter().rev() {
                        if log_p == f64::NEG_INFINITY {
                            pruned += 1;
                            continue;
                        }
                        stack.push((k.clone().resume(value), log_w + log_p, fuel));
                    }
                }
                Step::Observe { dist, value, k, .. } => {
                    let log_p = dist_of(&dist).log_prob(&value);
                    if log_p > f64::NEG_INFINITY {
                        stack.push((k.resume(Value::Unit), log_w + log_p, fuel));
                    } else {
                        pruned += 1;
                    }
                }
                Step::Factor { log_w: w, k } => {
                    if w > f64::NEG_INFINITY {
                        stack.push((k.resume(Value::Unit), log_w + w, fuel));
                    } else {
                        pruned += 1;
                    }
                }
                Step::Infer {
                    strategy,
                    model,
                    addr,
                    k,
                } => {
                    let inner = model_of(&model);
                    let dist = self.nested(&strategy, &inner, &addr, &seed, depth, k.span())?;
                    stack.push((k.resume(Value::Dist(dist)), log_w, fuel));
                }
            }
        }
        if done.is_empty() {
            // Nothing completed, so what the message can honestly report is how
            // many branches the walk cut off: a count of support expansions would
            // exceed the number of executions and mislead.
            return Err(zero_likelihood(
                span,
                format!("стратегия `Enumerate` отсекла все ветви: {pruned} отброшено"),
            ));
        }
        Dist::exact(done)
            .map(Rc::new)
            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
    }

    /// A nested `infer`: its own deterministic seed from this context and the
    /// call's address, one level deeper.
    fn nested(
        &mut self,
        strategy: &Value<'p>,
        model: &ModelValue<'p>,
        addr: &kestrel_machine::Addr,
        context: &[u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        if depth + 1 > self.limits.max_depth {
            return Err(RuntimeError::new(
                codes::TOO_DEEP,
                format!(
                    "вложенный `infer` глубже {} уровней по адресу {addr}",
                    self.limits.max_depth
                ),
                span,
            ));
        }
        let strategy = crate::decode_strategy(self.program, strategy, span)?;
        let seed = infer_seed(context, addr);
        self.dispatch(strategy, model, seed, depth + 1, span)
    }
}

fn dist_of<'a, 'p>(v: &'a Value<'p>) -> &'a Dist<'p> {
    match v {
        Value::Dist(d) => d,
        _ => unreachable!("the type checker guarantees a Dist"),
    }
}

fn model_of<'p>(v: &Value<'p>) -> Rc<ModelValue<'p>> {
    match v {
        Value::Model(m) => m.clone(),
        _ => unreachable!("`infer` takes a Model"),
    }
}

fn out_of_fuel(span: Span) -> RuntimeError {
    RuntimeError::new(
        codes::OUT_OF_FUEL,
        "превышен лимит шагов: увеличьте `--fuel`",
        span,
    )
}

/// K0512: the program is fine, but nothing survived conditioning. § 8 asks the
/// message to name the strategy and how much it tried.
fn zero_likelihood(span: Span, detail: String) -> RuntimeError {
    RuntimeError::new(
        codes::ZERO_LIKELIHOOD,
        format!("апостериорное распределение не определено: {detail}"),
        span,
    )
}

fn step_name(step: &Step<'_>) -> &'static str {
    match step {
        Step::Done(_) => "done",
        Step::Sample { .. } => "sample",
        Step::Observe { .. } => "observe",
        Step::Factor { .. } => "factor",
        Step::Infer { .. } => "infer",
        Step::Error(_) => "error",
        Step::OutOfFuel(_) => "out of fuel",
    }
}
```


- [ ] **Шаг 6: Убедиться, что тесты проходят**

Выполнить: `cargo test -p kestrel-infer`
Ожидается: PASS: точные апостериорные распределения совпадают до 1e-12, `Importance` укладывается в четыре стандартных ошибки при заявленном ESS, вложенный `infer` воспроизводим


- [ ] **Шаг 7: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add Cargo.toml Cargo.lock crates/kestrel-infer
git commit -m "feat(infer): Forward, Enumerate, Importance, nested infer"
```


---

### Задача 5: CLI, golden-программы и примеры

**Files:**
- Create: пять golden-программ в `crates/kestrel-cli/tests/programs/`
- Modify: `crates/kestrel-cli/Cargo.toml`, `crates/kestrel-cli/src/main.rs`, `crates/kestrel-cli/tests/cli.rs`, `crates/kestrel-cli/tests/programs.rs`
- Delete: `crates/kestrel-cli/tests/programs/probabilistic.*`

**Interfaces:**
- Consumes: `kestrel_infer::{Limits, run_program}` (задача 4).
- Produces: `kestrel run FILE.ksr [--fuel N] [--seed S] [--max-paths P]`; golden-программы, которые фиксируют вывод и коды выхода.

- [ ] **Шаг 1: Заменить golden-программу K0505 на программы, которые считают**

Программа `probabilistic.ksr` проверяла, что вероятностная конструкция даёт K0505; теперь она считает, поэтому на её место приходят пять программ: точный апостериор, сэмплирование с фиксированным seed-ом, и три ошибки — K0507, K0512, K0511.

**Delete:**

```bash
git rm crates/kestrel-cli/tests/programs/probabilistic.ksr
git rm crates/kestrel-cli/tests/programs/probabilistic.expected
git rm crates/kestrel-cli/tests/programs/probabilistic.expected-error
```

**File:** `crates/kestrel-cli/tests/programs/inference.ksr`

```text
// Точный вывод: две гипотезы и три пуассоновских наблюдения.
// Ответ проверяется аналитически: P(Victim | 6, 7, 9) ≈ 0.00138835888.
enum Role { Victim, Perpetrator }

model who(calls: List<Int>) -> Role {
    let role = sample(Categorical([(Victim, 0.5), (Perpetrator, 0.5)]))
    let rate = match role {
        Victim => 3.0
        Perpetrator => 8.0
    }
    for c in calls {
        observe(Poisson(rate), c)
    }
    role
}

let post = infer(Enumerate, who([6, 7, 9]))
print(post.prob(Victim))
print(post.log_evidence)
print(post)
```

**File:** `crates/kestrel-cli/tests/programs/inference.expected`

```text
0.0013883588819953827
-6.8502839932154
точное распределение: 2 значений, log Z = -6.8503
  Victim       0.0014
  Perpetrator  0.9986  ████████████████████
```

**File:** `crates/kestrel-cli/tests/programs/sampling.ksr`

```text
// Сэмплирующие стратегии при сеeде по умолчанию: вывод воспроизводим.
model biased(bias: Float) -> Bool {
    sample(Bernoulli(bias))
}

model conditioned(bias: Float) -> Bool {
    let flip = sample(Bernoulli(bias))
    observe(Bernoulli(0.9), flip)
    flip
}

let prior = infer(Forward(2000), biased(0.25))
print(prior.prob(true))
let posterior = infer(Importance(2000), conditioned(0.25))
print(posterior.prob(true))
print(posterior.log_evidence)
```

**File:** `crates/kestrel-cli/tests/programs/sampling.expected`

```text
0.2470000000000001
0.7386675824176073
-1.2337449626596388
```

**File:** `crates/kestrel-cli/tests/programs/no_support.ksr`

```text
// Ошибка выполнения: `Enumerate` не умеет перебирать бесконечный носитель (K0507).
model counts() -> Int {
    sample(Poisson(4.0))
}

print("перебираем")
let d = infer(Enumerate, counts())
print(d.mean)
```

**File:** `crates/kestrel-cli/tests/programs/no_support.expected`

```text
"перебираем"
```

**File:** `crates/kestrel-cli/tests/programs/no_support.expected-error`

```text
K0507
```

**File:** `crates/kestrel-cli/tests/programs/all_rejected.ksr`

```text
// Ошибка выполнения: условие отсекает все траектории (K0512).
model impossible() -> Int {
    let k = sample(UniformInt(1, 6))
    condition(k > 10)
    k
}

let d = infer(Enumerate, impossible())
print(d.mean)
```

Пустой файл — программа ничего не печатает в stdout, весь её вывод идёт в диагностику:

```bash
: > crates/kestrel-cli/tests/programs/all_rejected.expected
```

**File:** `crates/kestrel-cli/tests/programs/all_rejected.expected-error`

```text
K0512
```

**File:** `crates/kestrel-cli/tests/programs/missing_strategy.ksr`

```text
// Ошибка выполнения: MH появится в следующей версии (K0511).
model coin(flips: List<Bool>) -> Float {
    let p = sample(Beta(1.0, 1.0))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}

let d = infer(MH(1000, 100), coin([true, false, true]))
print(d.mean)
```

Пустой файл — программа ничего не печатает в stdout, весь её вывод идёт в диагностику:

```bash
: > crates/kestrel-cli/tests/programs/missing_strategy.expected
```

**File:** `crates/kestrel-cli/tests/programs/missing_strategy.expected-error`

```text
K0511
```


- [ ] **Шаг 2: Обновить тест примеров и добавить тесты флагов**

Три примера из пяти теперь запускаются целиком; `coin` просит `MH`, `surveillance_hmm` — `SMC`, и оба честно получают K0511.

**Edit:** `crates/kestrel-cli/tests/programs.rs`

Заменить:

```rust
/// The showcase in `examples/` belongs to plan 4: every example lowers to Core,
/// and running it stops at a probabilistic construct (K0505).
#[test]
fn every_example_lowers_and_stops_at_a_probabilistic_construct() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read examples")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
        .collect();
    examples.sort();
    assert_eq!(examples.len(), 5, "the showcase has five programs");
    for path in examples {
        let file = path.to_str().expect("utf-8 path");
        let dumped = kestrel(&["dump", file, "--stage", "core"]);
        assert_eq!(
            dumped.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&dumped.stderr)
        );
        let run = kestrel(&["run", file]);
        assert_eq!(run.status.code(), Some(2), "{file}");
        let stderr = String::from_utf8(run.stderr).expect("diagnostics are UTF-8");
        assert!(stderr.contains("K0505"), "{file}: {stderr}");
    }
}
```

на:

```rust
/// The showcase in `examples/`: three of the five run now, and the two that ask
/// for `MH` or `SMC` stop with K0511 until plan 5.
#[test]
fn every_example_runs_or_names_the_missing_strategy() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read examples")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
        .collect();
    examples.sort();
    assert_eq!(examples.len(), 5, "the showcase has five programs");
    // `coin` asks for MH, `surveillance_hmm` for SMC.
    let awaiting_plan_5 = ["coin.ksr", "surveillance_hmm.ksr"];
    for path in examples {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
        let file = path.to_str().expect("utf-8 path");
        let dumped = kestrel(&["dump", file, "--stage", "core"]);
        assert_eq!(
            dumped.status.code(),
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&dumped.stderr)
        );
        let run = kestrel(&["run", file]);
        let stderr = String::from_utf8(run.stderr).expect("diagnostics are UTF-8");
        if awaiting_plan_5.contains(&name.as_str()) {
            assert_eq!(run.status.code(), Some(2), "{name}: {stderr}");
            assert!(stderr.contains("K0511"), "{name}: {stderr}");
        } else {
            assert_eq!(run.status.code(), Some(0), "{name}: {stderr}");
            assert!(
                !String::from_utf8_lossy(&run.stdout).is_empty(),
                "{name} printed nothing"
            );
        }
    }
}
```

**Append:** `crates/kestrel-cli/tests/cli.rs`

```rust

#[test]
fn run_is_reproducible_and_seed_changes_the_answer() {
    let path = source_file(
        "seeded.ksr",
        "model noisy() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nprint(infer(Importance(500), noisy()).mean)\n",
    );
    let file = path.to_str().unwrap();
    let first = kestrel(&["run", file]);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let again = kestrel(&["run", file]);
    assert_eq!(first.stdout, again.stdout, "the default seed is fixed");
    let explicit = kestrel(&["run", file, "--seed", "0"]);
    assert_eq!(first.stdout, explicit.stdout, "--seed 0 is the default");
    let other = kestrel(&["run", file, "--seed", "12345"]);
    assert_eq!(other.status.code(), Some(0));
    assert_ne!(first.stdout, other.stdout, "another seed, another answer");
}

#[test]
fn run_respects_the_path_budget() {
    let path = source_file(
        "paths.ksr",
        "model dice() -> Int {\n    let a = sample(UniformInt(1, 6))\n    let b = sample(UniformInt(1, 6))\n    a + b\n}\nprint(infer(Enumerate, dice()).mean)\n",
    );
    let file = path.to_str().unwrap();
    let tight = kestrel(&["run", file, "--max-paths", "10"]);
    assert_eq!(tight.status.code(), Some(2));
    let stderr = String::from_utf8(tight.stderr).unwrap();
    assert!(stderr.contains("[K0508]"), "{stderr}");
    // The default budget is ample. The mean of two dice is 7; the printed value
    // carries the rounding of summing thirty-six weighted terms, so it is
    // compared as a number rather than as text.
    let ok = kestrel(&["run", file]);
    assert_eq!(ok.status.code(), Some(0));
    let printed = String::from_utf8(ok.stdout).unwrap();
    let mean: f64 = printed.trim().parse().expect("a number");
    assert!((mean - 7.0).abs() < 1e-12, "mean of two dice is {printed}");
}

#[test]
fn run_rejects_bad_values_for_the_new_flags() {
    assert_eq!(
        kestrel(&["run", "x.ksr", "--seed", "позже"]).status.code(),
        Some(64)
    );
    assert_eq!(
        kestrel(&["run", "x.ksr", "--max-paths", "-1"])
            .status
            .code(),
        Some(64)
    );
}

#[test]
fn run_prints_an_inferred_distribution() {
    let path = source_file(
        "posterior.ksr",
        "model coin() -> Bool {\n    let flip = sample(Bernoulli(0.25))\n    observe(Bernoulli(0.9), flip)\n    flip\n}\nprint(infer(Enumerate, coin()))\n",
    );
    let out = kestrel(&["run", path.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    // P(true) = 0.25·0.9 / (0.25·0.9 + 0.75·0.1) = 0.75.
    assert!(
        text.starts_with("точное распределение: 2 значений, log Z = "),
        "{text}"
    );
    assert!(text.contains("true   0.7500"), "{text}");
    assert!(text.contains("false  0.2500"), "{text}");
}
```


- [ ] **Шаг 3: Убедиться, что тесты падают**

Выполнить: `cargo test -p kestrel-cli`
Ожидается: FAIL: `--seed` и `--max-paths` ещё не существуют, а `run` на примерах отвечает K0505


- [ ] **Шаг 4: Подключить крейт вывода и добавить флаги**

**Edit:** `crates/kestrel-cli/Cargo.toml`

Заменить:

```toml
kestrel-machine.workspace = true
clap.workspace = true
```

на:

```toml
kestrel-machine.workspace = true
kestrel-infer.workspace = true
clap.workspace = true
```

**Edit:** `crates/kestrel-cli/src/main.rs`

Заменить:

```rust
use kestrel_machine::run_program;
```

на:

```rust
use kestrel_infer::{Limits, run_program};
```

**Edit:** `crates/kestrel-cli/src/main.rs`

Заменить:

```rust
const DEFAULT_FUEL: u64 = 100_000_000;
```

на:

```rust
const DEFAULT_FUEL: u64 = 100_000_000;

/// Default limit on the paths `Enumerate` may complete (spec § 7.6).
const DEFAULT_MAX_PATHS: u64 = 1_000_000;

/// How deeply `infer` may nest (spec § 7.6).
const MAX_DEPTH: u32 = 16;
```

**Edit:** `crates/kestrel-cli/src/main.rs`

Заменить:

```rust
        /// Предел числа шагов машины.
        #[arg(long, default_value_t = DEFAULT_FUEL)]
        fuel: u64,
```

на:

```rust
        /// Предел числа шагов машины на одно выполнение.
        #[arg(long, default_value_t = DEFAULT_FUEL)]
        fuel: u64,
        /// Seed генератора: один и тот же seed даёт тот же вывод.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Предел числа путей, которые перебирает `Enumerate`.
        #[arg(long, default_value_t = DEFAULT_MAX_PATHS)]
        max_paths: u64,
```

**Edit:** `crates/kestrel-cli/src/main.rs`

Заменить:

```rust
        Command::Run { file, fuel } => with_source(&file, |name, src| {
```

на:

```rust
        Command::Run {
            file,
            fuel,
            seed,
            max_paths,
        } => with_source(&file, |name, src| {
```

**Edit:** `crates/kestrel-cli/src/main.rs`

Заменить:

```rust
            let program = lower(&hir);
            let mut stdout = std::io::stdout().lock();
            match run_program(&program, &mut stdout, fuel) {
```

на:

```rust
            let program = lower(&hir);
            let limits = Limits {
                fuel,
                max_paths,
                max_depth: MAX_DEPTH,
            };
            let mut stdout = std::io::stdout().lock();
            match run_program(&program, &mut stdout, &limits, seed) {
```


- [ ] **Шаг 5: Убедиться, что тесты проходят**

Выполнить: `cargo test`
Ожидается: PASS: весь набор тестов проекта, включая golden-программы и примеры


- [ ] **Шаг 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-cli
git commit -m "feat(cli): --seed and --max-paths, golden programs that infer"
```


## После плана 4

Остаётся плану 5: стратегии `MH` (Metropolis–Hastings по трассам) и `SMC`
(частицы с ресэмплированием) вместо K0511, и статистические тесты, которые
сверяют их с точными ответами `Enumerate` на тех же моделях. Интерфейс машины
(`Step`, `Resume`), структура адреса и формат печати при этом не меняются:
добавляются две ветви `dispatch` и повторное исполнение по сохранённой трассе.
