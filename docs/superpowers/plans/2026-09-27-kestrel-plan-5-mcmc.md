# Kestrel — план 5: MH, SMC и статистические тесты

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Последние две стратегии — `MH(n, burn)` (single-site Metropolis–Hastings по трассам) и `SMC(n)` (фильтр частиц с систематическим ресэмплированием) — плюс статистическая валидация § 10 и пять критериев готовности § 11. После этого плана v0.1 закрыта: работают все пять стратегий, K0511 уходит в резерв, все примеры считают.

**Architecture:** Цикл драйвера получает две оси: откуда исполнение берёт значения (`Source::Fresh` или `Source::Reuse`, переиспользующий трассу везде, кроме одного адреса) и где останавливается (`Done` или ближайший барьер `observe`/`factor`). MH и SMC — два модуля над этим ядром; машина не меняется вовсе, и именно её детерминированность делает переиспользование трассы корректным (§ 6.3, § 7.1 основной спецификации). Дискретные сэмплеры при больших параметрах переходят на отбор с огибающей, выведенной из логарифмической вогнутости pmf, а граница счётчиков опускается с 2⁵³ до 10⁸ — до предела, на котором наша собственная pmf ещё осмысленна.

**Tech Stack:** Rust 1.97 (edition 2024); крейты `kestrel-syntax`, `kestrel-types`, `kestrel-core`, `kestrel-machine`, `kestrel-infer`, `kestrel-cli`; `rand_core`, `rand_chacha`, `siphasher`, `insta`.

**Spec:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md` (дизайн плана 5) и основная `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md` (§ 4.9, § 4.11, § 6.3, § 7.1, § 7.4–7.6, § 8, § 10, § 11).

## Место в дорожной карте

План 5 из 5, последний. Планы 1–4 в `main`: программы считают вероятности тремя стратегиями (`Forward`, `Importance`, `Enumerate`). Этот план добавляет две оставшиеся и закрывает критерии готовности v0.1.

## Global Constraints

- Rust edition 2024; новых крейтов нет — растут `kestrel-machine` (числовое ядро, сэмплеры) и `kestrel-infer` (ядро исполнения, две стратегии).
- Машина не меняется: ни `Step`, ни `Resume`, ни структура адреса. Драйвер по-прежнему единственный источник случайности (§ 6.3).
- Лимит шагов — **на одно выполнение** (§ 7.6): у MH выполнение это одно предложение, у SMC — весь путь частицы, поэтому остаток топлива едет с частицей через барьеры.
- Переиспользование значения в предложении MH **безусловно** для всех адресов, кроме выбранного: на этом стоит вычислимость обратного предложения (§ 7.1, шаг 5). Значение вне нового носителя не «чинится» — предложение отвергается весом.
- Инвариант «выбранный адрес не может исчезнуть» проверяется `debug_assert!`-ом: его нарушение означает недетерминизм машины, то есть дефект реализации, а не ошибку программы.
- `log Z` у SMC накапливается **до** нормализации весов, поэтому ресэмплирование его не меняет.
- Ресэмплирование систематическое: одна равномерная на всю операцию, сравнение по `<=`, чтобы частица с нулевым весом не могла быть выбрана.
- `.ess` у результата MH — ESS **цепи** по автокорреляции, не число точек; поле готового ESS живёт в `Dist::Empirical`, конструктор — `Dist::chain`.
- Границы дискретных счётчиков — `10⁸` (предел осмысленности pmf, § 4.9); выше — K0506. Отбор с огибающей применяется при λ ≥ 30 и `min(np, n(1−p)) ≥ 10`.
- `table`/`samples` отказывают выше 10⁶ элементов с K0508; предел фиксирован и живёт в машине, `--max-paths` в машину не передаётся.
- K0511 удаляется, номер остаётся зарезервированным; K0512 возникает в четырёх случаях и всегда называет стратегию и число.
- **Каждый допуск в тесте выведен или измерен.** Эталон берётся из независимого источника: точный ответ `Enumerate`, аналитика, forward-алгоритм или разброс независимых прогонов, измеренный **снаружи** — но никогда из числа, которое прогон сообщает о себе.
- Тесты разделены: обычный `cargo test` — секунды; статистическая валидация § 10 помечена `#[ignore]` и идёт `cargo test --release -- --ignored`.
- Перед каждым коммитом: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` — чисто. `Cargo.lock` коммитится.
- Snapshot-тесты — только inline (`insta::assert_snapshot!(value, @"...")`).

## Формат шагов

- **File:** — создать файл (или заменить целиком) указанным содержимым.
- **Edit:** — в существующем файле заменить ровно один фрагмент «Заменить» на «на» (фрагмент уникален в файле на момент правки).
- **Delete:** — удалить файлы указанными командами.
- Правки спецификаций едут вместе со своей задачей: документ и код, который он описывает, меняются одним коммитом.
- Там, где стратегия появляется не сразу (диспетчеризация, тест «стратегии ещё нет»), задача 3 оставляет промежуточное состояние, а задача 4 доводит его до конечного. Промежуточные фрагменты в плане выписаны целиком: их нужно воспроизвести буквально, иначе правка задачи 4 не найдёт своего текста.

## Структура файлов после плана 5

```
crates/kestrel-machine/
  src/num.rs      + betainc, распределение Колмогорова, KS-статистика, ESS цепи
  src/dist.rs     + огибающая и отбор, граница 10⁸, квантили по окну и в целых числах,
                    линейная агрегация, поле ess у Empirical, конструктор chain
  src/prim.rs     + предохранитель материализации (K0508)
  src/error.rs    − K0511, K0508 документирован как два предела
  tests/errors.rs + предел таблицы
crates/kestrel-infer/
  src/driver.rs   + Source / Halt / Run / Context / run_once; диспетчеризация MH и SMC
  src/trace.rs    трасса исполнения: адрес → значение и log p, две суммы
  src/mh.rs       инициализация, предложение, принятие, ESS цепи
  src/smc.rs      частицы, шаг до барьера, систематическое ресэмплирование
  tests/common/   + with_inferred: распределение целиком, без печати
  tests/mh.rs     цепь против точных ответов, независимые цепи как эталон
  tests/smc.rs    частицы против точных ответов, вырожденный фильтр
  tests/statistical.rs  валидация § 10 под #[ignore]
crates/kestrel-cli/
  tests/criteria.rs     пять критериев § 11
  tests/programs/       + particles.ksr, − missing_strategy.*
docs/superpowers/specs/  поправки в основную спецификацию и дизайн
README.md        все пять стратегий; обе команды проверок
```

---
### Задача 1: Числовое ядро

**Files:**
- Modify: `crates/kestrel-machine/src/num.rs`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`
- Test: модульные тесты внутри `num.rs`

**Interfaces:**
- Consumes: `crate::num::{lgamma, logsumexp}` — уже есть в `main`.
- Produces: `kestrel_machine::num::{betainc, kolmogorov_q, ks_statistic, ks_p_value, chain_ess}`. `betainc(x, a, b) -> f64` — регуляризованная неполная бета-функция `I_x(a, b)`, то есть CDF `Beta(a, b)` в точке `x` (аргумент первый, как в коде); `kolmogorov_q(lambda) -> f64` — функция выживания распределения Колмогорова; `ks_statistic(sorted: &[f64], cdf: impl Fn(f64) -> f64) -> f64` и `ks_p_value(d: f64, n: usize) -> f64` — статистика и p-значение Колмогорова–Смирнова с поправкой Стефенса; `chain_ess(xs: &[f64]) -> f64` — ESS цепи по начальной положительной последовательности. Задача 3 берёт `chain_ess`, задача 5 — остальные.

- [ ] **Шаг 1: Дописать числовое ядро**

Четыре независимых куска: непрерывная дробь Лентца для `betainc`, две ветви ряда Колмогорова с тета-преобразованием ниже λ = 1, KS-статистика с поправкой Стефенса и ESS цепи по Гейеру. Эталоны — в тестах рядом, и каждый посчитан по формуле, которая стоит там же: числа по памяти на этом этапе уже дважды оказывались неверными.

**Edit:** `crates/kestrel-machine/src/num.rs`

Заменить:

```rust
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
```

на:

````rust
            0.5 * (lo + hi)
        };
    }
    x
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
    let front = (lgamma(a + b) - lgamma(a) - lgamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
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
            let term = (-odd * odd * std::f64::consts::PI * std::f64::consts::PI
                / (8.0 * lambda * lambda))
                .exp();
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
        let term = (-2.0 * j * j * lambda * lambda).exp();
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
/// If the sum runs to the lag limit without turning, the chain mixes so slowly
/// that the result is an upper bound on its ESS, not an estimate.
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
    // Lags beyond a quarter of the chain are estimated from a quarter of the
    // data, and 2000 of them already cost `n · 2000` multiplications.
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
mod tests {
    use super::*;

    /// Reference values from an independent implementation, with the relative
    /// error the plan-4 spec § 4 demands.
````

**Edit:** `crates/kestrel-machine/src/num.rs`

Заменить:

```rust
                round > 0.0 && (round / p).ln().abs() < 0.1,
                "p = {p}: round trip gave {round}"
            );
            previous = x;
        }
    }
}
```

на:

```rust
                round > 0.0 && (round / p).ln().abs() < 0.1,
                "p = {p}: round trip gave {round}"
            );
            previous = x;
        }
    }
    /// Closed forms, so the table can be recomputed without running this code:
    /// `I_x(a,1) = x^a`, `I_x(1,b) = 1 − (1−x)^b`, `I_x(½,½) = (2/π)·arcsin√x`,
    /// and for integer shapes the binomial sum.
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
                (got - want).abs() <= 1e-13 * want.abs(),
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

    /// The series is checked against the KS critical values every table of the
    /// test prints: `Q(1.358) = 0.05`, `Q(1.628) = 0.01`, `Q(1.224) = 0.10`.
    /// Those come from the statistical literature, not from this series.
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
        // Direct sums of the alternating series, computed outside this code.
        for (lambda, want) in [
            (0.5, 0.963_945_243_664_875_1),
            (1.0, 0.269_999_671_677_354_56),
            (1.5, 0.022_217_962_616_525_127),
            (2.0, 0.000_670_925_255_779_695_3),
        ] {
            let got = kolmogorov_q(lambda);
            assert!(
                (got - want).abs() <= 1e-13 * want,
                "Q({lambda}) = {got}, want {want}"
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
        // The two series meet in the middle: values from the theta form, computed
        // outside this code, against the branch that does not compute them.
        for (lambda, want) in [
            (0.2, 0.999_999_999_999_495),
            (0.4, 0.997_192_326_777_298_3),
            (0.6, 0.864_282_779_050_604_4),
            (0.8, 0.544_142_411_574_198_1),
        ] {
            let got = kolmogorov_q(lambda);
            assert!(
                (got - want).abs() <= 1e-13 * want,
                "Q({lambda}) = {got}, want {want}"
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

    /// `D` is the largest gap between the empirical and the true CDF, and it is
    /// taken on both sides of each jump: for the sample below the largest gap is
    /// at `x = 0.9`, where the empirical CDF has just reached 1 and the uniform
    /// CDF is 0.9 — but just before the jump it was 0.8 against 0.9, so `D` is
    /// 0.2 from below at `x = 0.5` (empirical 0.4 before the jump, true 0.5).
    #[test]
    fn ks_statistic_measures_both_sides_of_the_jump() {
        let sample = [0.1, 0.2, 0.5, 0.7, 0.9];
        let d = ks_statistic(&sample, |x| x);
        assert!((d - 0.2).abs() < 1e-15, "D = {d}");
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
    /// The tolerance is the estimator's own spread, measured over twenty seeds
    /// before it was chosen: the worst relative deviation was 7.3 % at ρ = 0,
    /// 5.3 % at ρ = 0.5 and 17.7 % at ρ = 0.9, so 25 % leaves headroom without
    /// accepting an estimator that is wrong by a factor.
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
}
```


- [ ] **Шаг 2: Прогнать тесты модуля**

Выполнить: `cargo test -p kestrel-machine --lib num`
Ожидается: PASS: `betainc` совпадает с эталонами, `kolmogorov_q` — с табличными критическими значениями KS, `chain_ess` — с известным ESS цепи AR(1)


- [ ] **Шаг 3: Снять § 1.2 из основной спецификации**

Раздел был обещанием: «вот что изменит план 5». Дальше каждая задача вносит свою поправку своим коммитом, поэтому обещание уходит целиком, а не сокращается по частям.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
Метки секретности, время, акторы, модули и импорты, REPL, байткод, изменяемые
переменные (`mut`), пользовательские `struct`, пользовательские классы типов,
вероятностные лямбды, явные адреса `sample(d) as "x"`, именованные аргументы.

## 1.2 Что изменит план 5 (ещё не внесено)

Этот документ описывает **состояние кода**, а не планы, поэтому изменения,
согласованные в дизайне плана 5
(`2026-09-25-kestrel-plan-5-mcmc-design.md`), появятся здесь коммитами
реализации — по одному вместе со своей задачей. До тех пор читать текст ниже
следует как есть, помня, что изменится:

| Где | Что изменится |
|---|---|
| § 4.9 | границы `Poisson`/`Binomial`: `2⁵³` заменяется на `10⁸` — не по представимости, а потому что выше наша own pmf теряет точность (§ 6.4 плана 5) |
| § 4.9 | пороги сэмплирования: λ < 30 и `min(np, n(1−p)) < 10` — прежние методы, выше — отбор с огибающей, выведенной из логарифмической вогнутости |
| § 4.11 | сказано, почему `quantile` для `Beta`/`Gamma` остаётся K0510, хотя точная CDF в численном ядре появится |
| § 7.1 | у результата `MH` появится ESS цепи: оценка по автокорреляции, правило для нечисловых цепей, значение 1 для неподвижной цепи |
| § 7.2 | `Empirical` будет нести необязательный готовый ESS плюс конструктор для цепи |
| § 8 | `K0511` станет зарезервированным: нереализованных стратегий не останется |
| § 4.11 | `quantile` у `Poisson`/`Binomial` считается по окну вокруг моды с рекуррентностью, у `UniformInt` — замкнутой формой в целых числах (индекс точен, ответ округлён к ближайшему `Float`): сегодняшний код материализует носитель и на больших параметрах неработоспособен |
| § 4.11, § 8 | `table`/`samples` у встроенного распределения откажут с `K0508` выше фиксированного предела в 10⁶ элементов (предел живёт в машине: `max_paths` — лимит драйвера и в машину не передаётся) |
| § 10 | быстрые контрактные тесты идут в обычном наборе, полная валидация — под `--ignored` в release |

## 2. Решения, принятые в обсуждении
```

на:

```markdown
Метки секретности, время, акторы, модули и импорты, REPL, байткод, изменяемые
переменные (`mut`), пользовательские `struct`, пользовательские классы типов,
вероятностные лямбды, явные адреса `sample(d) as "x"`, именованные аргументы.

## 2. Решения, принятые в обсуждении
```


- [ ] **Шаг 4: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-machine/src/num.rs docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md
git commit -m "feat(machine): betainc, the Kolmogorov distribution, chain ESS"
```


---

### Задача 2: Сэмплеры, границы, квантили и предохранитель

**Files:**
- Modify: `crates/kestrel-machine/src/dist.rs`, `crates/kestrel-machine/src/prim.rs`, `crates/kestrel-machine/src/error.rs`
- Test: `crates/kestrel-machine/tests/errors.rs`, модульные тесты внутри `dist.rs`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

**Interfaces:**
- Consumes: `crate::num::{lgamma, logsumexp}`; из задачи 1 ничего не нужно — сэмплеры считают свою арифметику сами.
- Produces: `Dist::Empirical` получает поле `ess: Option<f64>` и конструктор `Dist::chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Dist<'p>, BuildError>` — их берёт задача 3; `Builtin::sample` начинает работать при больших параметрах; `query_len` и `too_big_to_build` в `prim.rs` дают K0508 на `table`/`samples` выше 10⁶ элементов.

- [ ] **Шаг 1: Сэмплеры, границы и квантили**

Самый большой кусок плана и одна связная единица: огибающая, выведенная из логарифмической вогнутости, отбор по ней, граница `10⁸`, квантили по окну вокруг моды и в целых числах, линейная агрегация точек, поле `ess` у `Empirical` и конструктор `chain`. Разрезать нельзя: промежуточное состояние не собирается.

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

````rust
    loop {
        let u = 2.0 * unit(rng) - 1.0;
        let v = 2.0 * unit(rng) - 1.0;
        let s = u * u + v * v;
        if s > 0.0 && s < 1.0 {
            return u * (-2.0 * s.ln() / s).sqrt();
        }
    }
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
    if q < 1e-12 {
        let log_q = q.ln();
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
            log_f += r.ln();
            k += 1;
        }
    }
    // The walk starts at the mode, never at an edge of the window: forty sigma
    // out the pmf is below `1e-300` and underflows to zero, and a recurrence that
    // starts from zero stays there.
    let at_mode = log_pmf(mode).exp();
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
    /// - `r^d` through `powi`, which squares repeatedly: at most `2·log₂ d`
    ///   multiplications, so `(1+u)^{2log₂ d} − 1 ≈ 2u·log₂ d`, on top of the
    ///   ratio's own error amplified by the exponent, `d·|δ_r| ≤ 4u·d`.
    /// - one multiplication by `f(edge)` and two in the acceptance test: `3u`.
    ///
    /// Total `≤ 5u·d + 2u·log₂ d + 3u` in the worst case (the left tail of a
    /// `Binomial`), and since `4ε·d = 8u·d` and `128ε = 256u ≥ 2u·log₂ d + 3u` for
    /// every `d` an `f64` can hold, the term `4·ε·(d_max + 32)` covers all of it
    /// with room. `d` is bounded too, and by the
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
                (U_MIN.ln() / r.ln()).ceil()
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
            margin: 16.0 * f64::EPSILON * scale * scale.max(2.0).ln()
                + 4.0 * f64::EPSILON * (max_steps(ratio_right).max(max_steps(ratio_left)) + 32.0),
        }
    }

    fn g(&self, k: i64) -> f64 {
        if k >= self.left && k <= self.right {
            self.f_mode
        } else if k > self.right {
            self.f_right * self.ratio_right.powi((k - self.right) as i32)
        } else {
            self.f_left * self.ratio_left.powi((self.left - k) as i32)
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
                let j = (unit_open(rng).ln() / self.ratio_right.ln()) as i64;
                self.right.saturating_add(1).saturating_add(j)
            } else {
                let j = (unit_open(rng).ln() / self.ratio_left.ln()) as i64;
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
````

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
                } else {
                    let offset = below(rng, span as u64);
                    Value::Int(lo.wrapping_add(offset as i64))
                }
            }
            Builtin::Binomial(n, p) => {
                let mode = (((*n as f64 + 1.0) * p).floor() as i64).clamp(0, *n);
                let pmf = |k: i64| self.log_prob(&Value::Int(k)).exp();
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
                    let limit = (-lambda).exp();
                    let mut product = unit_open(rng);
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
                    while product > limit {
                        product *= unit_open(rng);
                        k += 1;
                    }
                    Value::Int(k)
                } else {
                    // Above 30 the walk from the mode costs O(√λ) pmf evaluations
                    // per draw; the envelope costs about 1.28 attempts at any λ.
                    let pmf = |k: i64| self.log_prob(&Value::Int(k)).exp();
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
            Builtin::Normal(mu, sigma) => Value::Float(mu + sigma * std_normal(rng)),
            // Interpolated rather than `a + (b - a) * u`: the width of a valid
            // range such as (-1.7e308, 1.7e308) overflows, while this form does
            // not.
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
                if q <= 1.0 - p {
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
            Builtin::UniformInt(lo, hi) => uniform_int_quantile(q, *lo, *hi),
            Builtin::Binomial(n, p) => {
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
                    |k| self.log_prob(&Value::Int(k)),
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
                count_quantile(
                    q,
                    lambda.floor() as i64,
                    lambda.sqrt(),
                    0,
                    None,
                    |k| self.log_prob(&Value::Int(k)),
                    |k| lambda / (k + 1) as f64,
                )
            }
            Builtin::Normal(mu, sigma) => mu + sigma * norm_inv(q),
            Builtin::Uniform(a, b) => lerp(*a, *b, q),
            Builtin::Exponential(rate) => {
                if q >= 1.0 {
                    f64::INFINITY
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
            "все выполнения получили нулевой вес",
        )?;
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
    pub fn chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Self, BuildError> {
        check_weights(&points)?;
        let total = (points.len() as f64).ln();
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
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
                let sum_sq: f64 = points.iter().map(|(_, w)| (2.0 * w).exp()).sum();
                Some(1.0 / sum_sq)
            }
            _ => None,
        }
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
    }
    Ok(())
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
            _ => merged.push((v, w)),
        }
    }
    Ok(merged)
}

/// Categorical choice over log weights.
fn pick<'p>(points: &[(Value<'p>, f64)], rng: &mut dyn Rng) -> Value<'p> {
    let u = unit(rng);
    let mut acc = 0.0;
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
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
```

на:

```rust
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
                    d.log_prob(&int(k)).exp()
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

    /// Both tabular constructors reject input that would poison normalization.
```

**Edit:** `crates/kestrel-machine/src/dist.rs`

Заменить:

```rust
            match table.sample(&mut rng) {
                Value::Int(7) => {}
                other => panic!("drew {other:?}, which has no mass"),
            }
        }
    }
}
```

на:

```rust
            match table.sample(&mut rng) {
                Value::Int(7) => {}
                other => panic!("drew {other:?}, which has no mass"),
            }
        }
    }
    /// The envelope's whole claim is that it dominates the pmf everywhere. The
    /// proof is two lines of log-concavity, and this is the check: every `k` in
    /// the range that carries any mass, for parameters across the allowed range.
    #[test]
    fn the_envelope_dominates_the_pmf_everywhere() {
        /// `scale` is the parameter the pmf's big terms are built from: λ for
        /// `Poisson`, `n` for `Binomial`. It sets how accurately the pmf can be
        /// computed at all, and therefore how sharply domination can be checked.
        fn check(
            d: &Builtin<'static>,
            mode: i64,
            sigma: f64,
            scale: f64,
            hi: Option<i64>,
            ratio: impl Fn(i64) -> f64,
        ) {
            let pmf = |k: i64| d.log_prob(&int(k)).exp();
            let envelope = Envelope::new(mode, sigma, scale, 0, hi, pmf, &ratio);
            // Beyond 60 sigma the pmf is below 1e-300 (measured), so the span
            // covers everything that can ever be proposed or accepted.
            let span = (60.0 * sigma) as i64 + 5;
            let (from, to) = match hi {
                Some(h) => ((mode - span).max(0), (mode + span).min(h)),
                None => ((mode - span).max(0), mode + span),
            };
            for k in from..=to {
                let (f, g) = (pmf(k), envelope.g(k));
                // Exactly the property the sampler relies on: the acceptance test
                // divides by `g·(1 + margin)`, so that product must dominate the
                // pmf at every `k` — otherwise the ratio clips at one and that `k`
                // comes out too often. The margin is the envelope's own, not a
                // tolerance invented by the test.
                assert!(
                    f <= g * (1.0 + envelope.margin),
                    "{}: f({k}) = {f} exceeds the envelope {g} with margin {}",
                    d.name(),
                    envelope.margin
                );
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

        for lambda in [30.0, 100.0, 1e3, 1e6, COUNT_LIMIT] {
            let d = Builtin::poisson(lambda).unwrap();
            check(
                &d,
                lambda.floor() as i64,
                lambda.sqrt(),
                lambda,
                None,
                |k| lambda / (k + 1) as f64,
            );
        }
        for (n, p) in [
            (100i64, 0.5),
            (1000, 0.1),
            (1_000_000, 0.5),
            (100_000_000, 0.001),
        ] {
            let d = Builtin::binomial(n, p).unwrap();
            let mean = n as f64 * p;
            let mode = (((n as f64 + 1.0) * p).floor() as i64).clamp(0, n);
            check(
                &d,
                mode,
                (mean * (1.0 - p)).sqrt(),
                n as f64,
                Some(n),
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
                d.log_prob(&int(k)).exp()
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
        fn brute(d: &Builtin<'static>, q: f64, hi: i64) -> f64 {
            if q <= 0.0 {
                return 0.0;
            }
            let mut acc = 0.0;
            for k in 0..=hi {
                acc += d.log_prob(&int(k)).exp();
                if acc >= q {
                    return k as f64;
                }
            }
            hi as f64
        }
        let cases: Vec<(Builtin<'static>, i64)> = vec![
            (Builtin::poisson(3.0).unwrap(), 60),
            (Builtin::poisson(29.9).unwrap(), 200),
            (Builtin::poisson(200.0).unwrap(), 800),
            (Builtin::binomial(20, 0.3).unwrap(), 20),
            (Builtin::binomial(1000, 0.5).unwrap(), 1000),
            (Builtin::binomial(500, 0.01).unwrap(), 500),
        ];
        for (d, hi) in cases {
            for step in 0..=20 {
                let q = f64::from(step) / 20.0;
                let (got, want) = (d.quantile(q).unwrap(), brute(&d, q, hi));
                // `q = 1` is the upper bound of the support, which is infinite for
                // `Poisson`; brute force cannot say that, so it is checked apart.
                if q >= 1.0 {
                    continue;
                }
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

    /// The envelope's piece masses must be the masses of its pieces — summed
    /// directly here, which is possible only because these supports are small.
    /// The shapes chosen are the ones where the support cuts the flat piece or
    /// ends a step past it, which is where an off-by-one would hide.
    #[test]
    fn envelope_masses_match_a_direct_sum() {
        for (n, p) in [(10i64, 0.9), (10, 0.1), (12, 0.5), (40, 0.75)] {
            let d = Builtin::binomial(n, p).unwrap();
            let pmf = |k: i64| d.log_prob(&int(k)).exp();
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
            let mut flat = 0.0;
            let mut right = 0.0;
            let mut left = 0.0;
            for k in 0..=n {
                let g = e.g(k);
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
            // The tails' bookkeeping counts the whole geometric series, including
            // the part beyond the support, so it is never smaller than the sum.
            assert!(
                e.mass_right >= right - 1e-12 && e.mass_left >= left - 1e-12,
                "n = {n}, p = {p}: tails {} and {} against {right} and {left}",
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
            let pmf = |k: i64| d.log_prob(&int(k)).exp();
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
}
```


- [ ] **Шаг 2: Предохранитель материализации**

Предел живёт в машине, а не в драйвере: `--max-paths` — лимит стратегии, и машина о стратегиях не знает. `quantile` под предел не попадает, потому что ничего не строит.

**Edit:** `crates/kestrel-machine/src/prim.rs`

Заменить:

```rust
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
```

на:

```rust
                Some(x) => float(x),
                None => Err(not_applicable("quantile", d, span)),
            }
        }
        Table => {
            let d = dist_of(&args[0]);
            too_big_to_build("table", d, span)?;
            match d.table() {
                Some(Ok(table)) => Ok(pairs(table)),
                // A table has to compare its values in order to aggregate them.
                Some(Err(message)) => Err(RuntimeError::new(codes::NOT_COMPARABLE, message, span)),
                None => Err(not_applicable("table", d, span)),
            }
        }
        Samples => {
            let d = dist_of(&args[0]);
            too_big_to_build("samples", d, span)?;
            match d.samples() {
                Some(points) => Ok(pairs(points)),
                None => Err(not_applicable("samples", d, span)),
            }
        }
        LogEvidence => {
```

**Edit:** `crates/kestrel-machine/src/prim.rs`

Заменить:

```rust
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
```

на:

```rust
/// with the span of the constructor call.
fn dist<'p>(built: Result<Builtin<'p>, BuildError>, span: Span) -> Res<'p> {
    match built {
        Ok(b) => Ok(Value::Dist(Rc::new(Dist::Builtin(b)))),
        Err(message) => Err(RuntimeError::new(codes::BAD_PARAMETER, message, span)),
    }
}

/// The largest table a query will build: `10^6` entries.
///
/// `Binomial(10^8, ½).table` is a hundred million pairs — gigabytes of machine
/// values — and nothing downstream can use them: printing shows twenty rows. The
/// limit is fixed rather than a flag because v0.1 has no use for a larger one; if
/// one appears, it becomes a flag then.
///
/// It is deliberately *not* `--max-paths`. That limit belongs to the inference
/// driver, which lives in a crate that depends on this one, and the machine knows
/// nothing about strategies (§ 6.3 of the main spec). Threading it down here would
/// invert that dependency to guard a query that never needed it — `Enumerate`
/// expands its support in the driver, which checks `support_len()` first.
const MAX_TABLE: u128 = 1_000_000;

/// K0508 for a query whose support is too large to materialize. The code is the
/// same one `Enumerate` uses when it exceeds its path budget: both mean "more than
/// we will build", and the message says which limit was hit.
fn too_big_to_build(query: &str, d: &Dist<'_>, span: Span) -> Result<(), RuntimeError> {
    // `query_len`, not `support_len`: an `Empirical` has no support to expand, but
    // it does have points to copy, and `pairs` copies them all in a single machine
    // step — so neither fuel nor anything else would bound that.
    let size = match d.query_len() {
        Some(size) => size,
        None => return Ok(()),
    };
    if size <= MAX_TABLE {
        return Ok(());
    }
    Err(RuntimeError::new(
        codes::TOO_MANY_PATHS,
        format!(
            "`{query}` строит таблицу на {size} значений, а предел материализации — \
             {MAX_TABLE}: у распределения `{}` слишком широкий носитель",
            d.name()
        ),
        span,
    ))
}

/// K0510 names both the query and the kind of distribution it was asked of.
fn not_applicable(query: &str, d: &Dist<'_>, span: Span) -> RuntimeError {
    RuntimeError::new(
        codes::NOT_APPLICABLE,
```

**Edit:** `crates/kestrel-machine/src/prim.rs`

Заменить:

```rust
                    .sum();
                assert!((total - 1.0).abs() < 1e-12, "probabilities sum to {total}");
            }
            other => panic!("expected a list, got {}", other.kind_name()),
        }
    }
}
```

на:

```rust
                    .sum();
                assert!((total - 1.0).abs() < 1e-12, "probabilities sum to {total}");
            }
            other => panic!("expected a list, got {}", other.kind_name()),
        }
    }
    /// The guard counts what a query would build, not what a support would hold:
    /// an `Empirical` has no support at all, but copying a million of its points
    /// costs exactly as much as inventing them.
    #[test]
    fn the_materialization_guard_covers_tabular_distributions() {
        let program = program();
        let mut sink = Vec::new();
        let span = Span::new(0, 1);
        let big: Vec<(Value<'static>, f64)> =
            (0..1_000_001).map(|i| (Value::Int(i), 0.0)).collect();
        let empirical = Value::Dist(Rc::new(Dist::empirical(big.clone(), None).unwrap()));
        let exact = Value::Dist(Rc::new(Dist::exact(big).unwrap()));
        for (name, d) in [("empirical", &empirical), ("exact", &exact)] {
            for op in [PrimOp::Table, PrimOp::Samples] {
                let error = eval(op, std::slice::from_ref(d), span, &program, &mut sink)
                    .expect_err(&format!("{name}: {op:?} must refuse a million entries"));
                assert_eq!(error.code, codes::TOO_MANY_PATHS, "{name}");
                assert!(
                    error.message.contains("1000001") && error.message.contains("1000000"),
                    "{name}: {}",
                    error.message
                );
            }
            // The queries that read the table without copying it still work.
            // (`ess` is for sampled distributions only, so it is asked of the
            // empirical one alone — that is K0510 by design, not by size.)
            let readers: &[PrimOp] = if name == "empirical" {
                &[PrimOp::Mean, PrimOp::Ess]
            } else {
                &[PrimOp::Mean]
            };
            for op in readers {
                eval(*op, std::slice::from_ref(d), span, &program, &mut sink)
                    .unwrap_or_else(|e| panic!("{name}: {op:?} must still answer: {e:?}"));
            }
        }
        // Just inside the limit both queries build as before.
        let ok: Vec<(Value<'static>, f64)> = (0..1_000_000).map(|i| (Value::Int(i), 0.0)).collect();
        let small = Value::Dist(Rc::new(Dist::empirical(ok, None).unwrap()));
        for op in [PrimOp::Table, PrimOp::Samples] {
            eval(op, std::slice::from_ref(&small), span, &program, &mut sink)
                .unwrap_or_else(|e| panic!("{op:?} at the limit must work: {e:?}"));
        }
    }
}
```


- [ ] **Шаг 3: K0508 означает два предела**

**Edit:** `crates/kestrel-machine/src/error.rs`

Заменить:

```rust
    /// `Enumerate` exceeded its path budget (`--max-paths`).
    pub const TOO_MANY_PATHS: &str = "K0508";
```

на:

```rust
    /// A materialization budget is exceeded. Two of them share this code: the paths
    /// and the support `Enumerate` may expand (`--max-paths`, checked by the driver)
    /// and the size of a table `table`/`samples` may build (a fixed limit, checked
    /// here in the machine). The message names which.
    pub const TOO_MANY_PATHS: &str = "K0508";
```


- [ ] **Шаг 4: Тест на предел таблицы**

**Edit:** `crates/kestrel-machine/tests/errors.rs`

Заменить:

```rust
        Step::Infer { .. } => "infer",
        Step::Error(_) => "error",
        Step::OutOfFuel(_) => "out of fuel",
    }
}

/// A distribution is a value, but not a comparable one: a table of distributions
/// has no meaning, and the program that asks for one gets K0503 at the comparison
/// rather than a silent answer.
#[test]
fn comparing_two_distributions_is_k0503() {
    let error = err("let a = Normal(0.0, 1.0)\nlet b = Normal(0.0, 1.0)\nprint(a == b)\n");
```

на:

```rust
        Step::Infer { .. } => "infer",
        Step::Error(_) => "error",
        Step::OutOfFuel(_) => "out of fuel",
    }
}

/// A query that would build a table of millions of entries refuses instead,
/// with the same code `Enumerate` uses for the same reason. The quantile on
/// the very same distribution still answers, because it builds nothing.
#[test]
fn a_table_too_large_to_build_is_k0508() {
    let wide = err("print(len(Binomial(100000000, 0.5).table))\n");
    assert_eq!(wide.code, codes::TOO_MANY_PATHS);
    assert!(
        wide.message.contains("table") && wide.message.contains("1000000"),
        "{}",
        wide.message
    );
    let sampled = err("print(len(UniformInt(1, 9000000000000000000).samples))\n");
    assert_eq!(sampled.code, codes::TOO_MANY_PATHS);
    // Just inside the limit the table is built as before.
    assert_eq!(
        out("print(len(UniformInt(1, 1000000).table))\n"),
        "1000000\n"
    );
    // And the quantile of a distribution too wide for a table still answers.
    assert_eq!(
        out("print(Binomial(100000000, 0.5).quantile(0.5))\n"),
        "50000000.0\n"
    );
}

/// A distribution is a value, but not a comparable one: a table of distributions
/// has no meaning, and the program that asks for one gets K0503 at the comparison
/// rather than a silent answer.
#[test]
fn comparing_two_distributions_is_k0503() {
    let error = err("let a = Normal(0.0, 1.0)\nlet b = Normal(0.0, 1.0)\nprint(a == b)\n");
```


- [ ] **Шаг 5: Прогнать тесты машины**

Выполнить: `cargo test -p kestrel-machine`
Ожидается: PASS: огибающая доминирует на всей сетке параметров, квантили согласованы с плотностями, `table` выше 10⁶ отвечает K0508, а `quantile` того же распределения — числом


- [ ] **Шаг 6: Внести поправки § 4.9 и § 4.11**

Граница счётчиков, пороги сэмплирования, режимы квантилей, предел материализации и причина, по которой `quantile` у `Beta`/`Gamma` остаётся K0510 при наличии точной CDF.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown

| Конструктор | Тип | Носитель | Параметры — ошибка если |
|---|---|---|---|
| `Bernoulli(p)` | `Float -> Dist<Bool>` | {false, true} | p ∉ [0,1] |
| `Categorical(xs)` | `List<(T, Float)> -> Dist<T>` | значения из xs | вес < 0, сумма = 0, список пуст |
| `UniformInt(lo, hi)` | `(Int, Int) -> Dist<Int>` | lo..=hi | lo > hi |
| `Binomial(n, p)` | `(Int, Float) -> Dist<Int>` | 0..=n | n < 0, n > 2⁵³, p ∉ [0,1] |
| `Poisson(λ)` | `Float -> Dist<Int>` | ℕ (неограничен) | λ ≤ 0, λ > 2⁵³ |
| `Normal(μ, σ)` | `(Float, Float) -> Dist<Float>` | ℝ | σ ≤ 0 |
| `Uniform(a, b)` | `(Float, Float) -> Dist<Float>` | [a, b] | a ≥ b |
| `Beta(α, β)` | `(Float, Float) -> Dist<Float>` | (0, 1) | α ≤ 0, β ≤ 0 |
| `Gamma(k, rate)` | `(Float, Float) -> Dist<Float>` | (0, ∞) | k ≤ 0, rate ≤ 0 |
| `Exponential(rate)` | `Float -> Dist<Float>` | [0, ∞) | rate ≤ 0 |
```

на:

```markdown

| Конструктор | Тип | Носитель | Параметры — ошибка если |
|---|---|---|---|
| `Bernoulli(p)` | `Float -> Dist<Bool>` | {false, true} | p ∉ [0,1] |
| `Categorical(xs)` | `List<(T, Float)> -> Dist<T>` | значения из xs | вес < 0, сумма = 0, список пуст |
| `UniformInt(lo, hi)` | `(Int, Int) -> Dist<Int>` | lo..=hi | lo > hi |
| `Binomial(n, p)` | `(Int, Float) -> Dist<Int>` | 0..=n | n < 0, n > 10⁸, p ∉ [0,1] |
| `Poisson(λ)` | `Float -> Dist<Int>` | ℕ (неограничен) | λ ≤ 0, λ > 10⁸ |
| `Normal(μ, σ)` | `(Float, Float) -> Dist<Float>` | ℝ | σ ≤ 0 |
| `Uniform(a, b)` | `(Float, Float) -> Dist<Float>` | [a, b] | a ≥ b |
| `Beta(α, β)` | `(Float, Float) -> Dist<Float>` | (0, 1) | α ≤ 0, β ≤ 0 |
| `Gamma(k, rate)` | `(Float, Float) -> Dist<Float>` | (0, ∞) | k ≤ 0, rate ≤ 0 |
| `Exponential(rate)` | `Float -> Dist<Float>` | [0, ∞) | rate ≤ 0 |
```

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
| `log_prob(d, v)` | `(Dist<T>, T) -> Float` | |
| `mean(d)`, `variance(d)` | `Dist<Num> -> Float` | для встроенных — аналитически |
| `quantile(d, q)` | `(Dist<Num>, Float) -> Float` | для апостериорных — взвешенный эмпирический квантиль |
| `table(d)` | `Dist<T> -> List<(T, Float)>` | носитель с вероятностями; для `Empirical` — агрегированные одинаковые значения |
| `samples(d)` | `Dist<T> -> List<(T, Float)>` | сырые взвешенные сэмплы `Empirical` (нормированные веса); на `Exact` — то же, что `table` |
| `log_evidence(d)` | `Dist<T> -> Float` | log Z; ошибка для MH, Forward и встроенных распределений |
| `ess(d)` | `Dist<T> -> Float` | эффективный размер выборки для `Empirical` |

`samples` на `Exact` возвращает то же, что `table`. `table` на встроенном
распределении без конечного носителя — `RuntimeError`.

Граница `2⁵³` у счётчиков `Binomial` и `Poisson` — предел представимости, а не
вкус: выше неё `f64` не различает соседние целые, а мода, pmf через `lgamma` и
обход носителя читают параметр как `f64` (и `λ as i64` насыщается выше
`i64::MAX`). Отказ честнее молчаливой подмены распределения.

### 4.12 Стандартная библиотека v0.1 (минимум)

- Числа: `to_float, floor, round, abs, min, max, exp, log, sqrt, pow`, константы
  `inf`, `pi`.
- Списки: `len, range(lo, hi)` (hi не включается), `map, filter, fold, sum, zip,
```

на:

```markdown
| `log_prob(d, v)` | `(Dist<T>, T) -> Float` | |
| `mean(d)`, `variance(d)` | `Dist<Num> -> Float` | для встроенных — аналитически |
| `quantile(d, q)` | `(Dist<Num>, Float) -> Float` | для апостериорных — взвешенный эмпирический квантиль |
| `table(d)` | `Dist<T> -> List<(T, Float)>` | носитель с вероятностями; для `Empirical` — агрегированные одинаковые значения |
| `samples(d)` | `Dist<T> -> List<(T, Float)>` | сырые взвешенные сэмплы `Empirical` (нормированные веса); на `Exact` — то же, что `table` |
| `log_evidence(d)` | `Dist<T> -> Float` | log Z; ошибка для MH, Forward и встроенных распределений |
| `ess(d)` | `Dist<T> -> Float` | эффективный размер выборки для `Empirical`; у результата `MH` — ESS **цепи** (§ 7.1), а не число её точек |

`samples` на `Exact` возвращает то же, что `table`. `table` на встроенном
распределении без конечного носителя — `RuntimeError`.

**Квантиль ничего не материализует.** У `Poisson` и `Binomial` он суммируется по
окну `mode ± 40σ` через рекуррентность `f(k+1) = f(k)·r(k)` от моды (за окном
масса меньше `10⁻³⁰⁰`), а при `q < 10⁻¹²` — в лог-шкале вверх от края окна, потому
что линейная накопленная сумма ниже `10⁻¹²` теряет все значащие цифры. У
`UniformInt(lo, hi)` — замкнутая форма `lo + ⌈q·N⌉ − 1` **в целых числах**: `q`
раскладывается как `m·2^e`, произведение `m·N < 2¹¹⁷` укладывается в `u128`.
Контракт точности: индекс точен, а ответ — ближайший представимый `Float`, то есть
при ширине больше 2⁵³ он может отличаться от индекса на половину ulp.

**Материализующие запросы ограничены.** `table` и `samples` строят список, поэтому
выше `10⁶` элементов отвечают **K0508**: `Binomial(10⁸, ½).table` — сто миллионов
пар, которых никто не прочтёт. Предел фиксирован и живёт в машине; `--max-paths`
сюда не передаётся — это лимит драйвера, а машина о стратегиях не знает (§ 6.3).
`quantile` под этот предел не попадает, потому что ничего не строит.

**`quantile` у `Beta` и `Gamma` остаётся K0510**, хотя точная CDF (`betainc`) в
численном ядре появилась: для квантиля нужна **обратная** функция со своим
контрактом — края `q = 0` и `q = 1`, точность в хвостах, — и он не проектировался.
`betainc` — инструмент проверки (KS-тест `MH`), а не поверхность языка.

Граница `10⁸` у счётчиков `Binomial` и `Poisson` — предел **осмысленности**, а не
представимости. `log_prob` складывает члены порядка `λ·ln λ`, поэтому при λ = 10¹²
его абсолютная погрешность ≈ 5·10⁻³ и вероятности врут на полпроцента. Правило:
относительная погрешность pmf остаётся ниже `10⁻⁶`, из `ε·λ·ln λ ≤ 10⁻⁶` выходит
λ ≲ 2·10⁸, берётся 10⁸ (измеренная погрешность там 2.5·10⁻⁷). Отказ честнее
молчаливой подмены распределения; снять границу может только устойчивая
относительная pmf, и это отдельная работа.

**Сэмплирование** дискретных распределений: `Poisson` при λ < 30 — метод Кнута,
`Binomial` при `min(np, n(1−p)) < 10` — обход от моды; выше — отбор с огибающей,
выведенной из логарифмической вогнутости pmf (плоская вершина шириной `⌈σ⌉` и
геометрические хвосты), стоимостью ≈ 1.28 попытки на выборку при любом параметре.
Доминирование огибающей доказано, её арифметика ограничена выведенным запасом, а
точность самой pmf измерена — три слоя разобраны в § 6.3 дизайна плана 5.

### 4.12 Стандартная библиотека v0.1 (минимум)

- Числа: `to_float, floor, round, abs, min, max, exp, log, sqrt, pow`, константы
  `inf`, `pi`.
- Списки: `len, range(lo, hi)` (hi не включается), `map, filter, fold, sum, zip,
```


- [ ] **Шаг 7: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-machine docs/superpowers/specs
git commit -m "feat(machine): envelope sampling, a measured count limit, quantiles that build nothing"
```


---

### Задача 3: Ядро исполнения, трасса и MH

**Files:**
- Create: `crates/kestrel-infer/src/trace.rs`, `crates/kestrel-infer/src/mh.rs`, `crates/kestrel-infer/tests/mh.rs`
- Modify: `crates/kestrel-infer/src/driver.rs`, `crates/kestrel-infer/src/lib.rs`, `crates/kestrel-infer/tests/common/mod.rs`, `crates/kestrel-infer/tests/strategies.rs`, `crates/kestrel-cli/tests/programs.rs`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`, `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

**Interfaces:**
- Consumes: `Dist::chain` и поле `ess` (задача 2), `num::chain_ess` (задача 1), `Machine`/`Step`/`Resume` без изменений.
- Produces: `driver::{Context, Source, Halt, Run}` и `Driver::run_once(machine, fuel, ctx, run_as, trace) -> Result<Halt, RuntimeError>` — задача 4 строит на них частицы; `trace::{Trace, Choice}`; `Driver::metropolis(model, seed, depth, n, burn, span)`; `tests/common::with_inferred(src, seed, f)` — её берёт задача 5.
- Трасса нужна только MH, поэтому ядро и MH приезжают одной задачей: выделять `trace.rs` в отдельный коммит значило бы оставить половину его функций без вызова, и `clippy -D warnings` этот коммит не пропустит.

- [ ] **Шаг 1: Трасса исполнения**

Адрес → значение и `log p`, порядок посещения для равномерного выбора сайта и `|x|`, две суммы отдельно: `q_fwd`/`q_rev` считаются только по априорным членам.

**File:** `crates/kestrel-infer/src/trace.rs`

```rust
//! The trace of one execution: what every `sample` returned, at what density,
//! and what the observations cost (plan-5 spec § 3.3).
//!
//! `MH` needs this because a proposal re-runs the program from the start and
//! reuses the previous execution's values at every address but one. The machine
//! has no randomness of its own (§ 6.3 of the main spec), so the driver is the
//! only thing that decides what a `sample` returns — which is what makes the
//! reuse invariant of § 7.1 hold as written.

use std::collections::HashMap;

use kestrel_machine::{Addr, Value};

/// One recorded choice.
pub struct Choice<'p> {
    pub value: Value<'p>,
    /// `log p` of that value under the distribution that was at this address.
    pub log_p: f64,
}

#[derive(Default)]
pub struct Trace<'p> {
    /// `Addr` compares by its structural path and hashes by its 128-bit digest,
    /// exactly the split plan 3 declared: the digest is a key, the path is the
    /// truth (a collision costs one comparison and breaks nothing).
    choices: HashMap<Addr, Choice<'p>>,
    /// Addresses in the order they were visited, for the uniform choice of a site
    /// and for `|x|`.
    order: Vec<Addr>,
    /// Addresses whose value was drawn here rather than taken from a trace.
    fresh: Vec<Addr>,
    /// `Σ log p` over the choices — the prior part of `log γ`.
    log_prior: f64,
    /// `Σ` over `observe` and `factor` — the likelihood part.
    log_like: f64,
}

impl<'p> Trace<'p> {
    pub fn new() -> Trace<'p> {
        Trace::default()
    }

    /// `drawn` says whether the value came from the distribution (as opposed to
    /// from a previous trace); `MH`'s forward proposal density is the sum over
    /// exactly those.
    pub fn record(&mut self, addr: Addr, value: Value<'p>, log_p: f64, drawn: bool) {
        self.log_prior += log_p;
        self.order.push(addr.clone());
        if drawn {
            self.fresh.push(addr.clone());
        }
        self.choices.insert(addr, Choice { value, log_p });
    }

    /// An `observe` or a `factor`.
    pub fn weigh(&mut self, log_w: f64) {
        self.log_like += log_w;
    }

    pub fn get(&self, addr: &Addr) -> Option<&Choice<'p>> {
        self.choices.get(addr)
    }

    pub fn contains(&self, addr: &Addr) -> bool {
        self.choices.contains_key(addr)
    }

    /// `|x|`: how many choices the execution made.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub fn order(&self) -> &[Addr] {
        &self.order
    }

    pub fn fresh(&self) -> &[Addr] {
        &self.fresh
    }

    /// `log γ(x)`: the prior of the choices times the likelihood of the
    /// observations. The two halves are kept apart because the acceptance ratio
    /// needs the prior alone for `q_fwd` and `q_rev`.
    pub fn log_gamma(&self) -> f64 {
        self.log_prior + self.log_like
    }

    /// The density of the values `MH` drew in this execution, at the addresses
    /// given. Addresses the trace does not hold contribute nothing, which is what
    /// the `stale` side of the ratio needs when a site vanished.
    pub fn log_density_at(&self, addrs: &[Addr]) -> f64 {
        addrs
            .iter()
            .filter_map(|a| self.choices.get(a))
            .map(|c| c.log_p)
            .sum()
    }
}
```


- [ ] **Шаг 2: Две оси ядра исполнения**

Цикл `execute` из плана 4 обобщается: откуда берутся значения (`Source`) и где прогон останавливается (`Run::barrier`). `Forward` и `Importance` получают `Source::Fresh` и `Halt::Done` — их поведение не меняется.

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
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
```

на:

```rust
use std::io::Write;
use std::rc::Rc;

use kestrel_core::ir::Program;
use kestrel_machine::num::{logmeanexp, logsumexp};
use kestrel_machine::value::ModelValue;
use kestrel_machine::{Addr, Dist, Machine, RuntimeError, Step, Value, codes, run};
use kestrel_syntax::Span;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

use crate::trace::Trace;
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

/// What travels with every execution of a strategy: its generator, the seed of
/// this `infer` (a nested one derives from it) and how deep the nesting is.
pub(crate) struct Context<'r> {
    pub rng: &'r mut ChaCha20Rng,
    pub seed: [u8; 32],
    pub depth: u32,
}

/// Where an execution takes the values for its `sample`s.
pub(crate) enum Source<'a, 'p> {
    /// Drawn from each distribution: `Forward`, `Importance`, every particle of
    /// `SMC`, and the initialization of an `MH` chain.
    Fresh,
    /// An `MH` proposal: the value at `resample` is drawn afresh, every other
    /// address the trace holds is reused unconditionally, and an address the trace
    /// does not hold is drawn.
    Reuse {
        trace: &'a Trace<'p>,
        resample: &'a Addr,
    },
}

/// What one execution is asked to do.
pub(crate) struct Run<'a, 'p> {
    pub source: Source<'a, 'p>,
    /// `Forward` ignores weights; every other strategy accumulates them.
    pub weighted: bool,
    /// `SMC` stops at the first `Observe`/`Factor`; everyone else runs to `Done`.
    pub barrier: bool,
}

/// How an execution ended.
pub(crate) enum Halt<'p> {
    Done {
        value: Value<'p>,
        log_w: f64,
    },
    /// Only when a barrier was asked for: the weight of the segment just ended,
    // Read by `SMC` in the next task; the variant exists now because the core
    // that produces it is this task's subject, and `clippy -D warnings` does not
    // pass a variant nothing reads.
    #[allow(dead_code)]
    /// the machine ready to continue past it, and the fuel that is left — a
    /// particle carries its own budget across barriers, as `Enumerate`'s branches
    /// already do.
    Barrier {
        log_alpha: f64,
        machine: Machine<'p>,
        fuel: u64,
    },
}

impl<'p> Driver<'p, '_, '_> {
    /// The program's top-level statements, with every `infer` resolved.
    pub fn run_main(&mut self, seed: &[u8; 32]) -> Result<(), RuntimeError> {
        let mut machine = Machine::new(self.program);
```

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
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
```

на:

```rust
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        match strategy {
            Strategy::Forward(n) => self.sampling(model, seed, depth, span, n, false),
            Strategy::Importance(n) => self.sampling(model, seed, depth, span, n, true),
            Strategy::Enumerate => self.enumerate(model, seed, depth, span),
            Strategy::Mh(n, burn) => self.metropolis(model, seed, depth, n, burn, span),
            Strategy::Smc(_) => Err(RuntimeError::new(
                codes::NO_STRATEGY,
                format!(
                    "стратегия `{}` появится в следующей версии",
                    strategy.name()
                ),
                span,
```

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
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
```

на:

```rust
            .map(Rc::new)
            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
    }

    /// One execution: sample at every `Sample`, accumulate the weight when the
    /// strategy keeps it, resolve nested `infer` calls on the way.
    /// One execution of a model, and the only place a `sample` gets its value.
    ///
    /// Two knobs beyond plan 4's loop, and they are what `MH` and `SMC` are built
    /// from: where the values come from (`Source`) and where the run stops
    /// (`Run::barrier`). `Forward`, `Importance` and the initialization of a chain
    /// use `Source::Fresh` and run to `Done`, exactly as before.
    pub(crate) fn run_once(
        &mut self,
        mut machine: Machine<'p>,
        mut fuel: u64,
        ctx: &mut Context<'_>,
        run_as: &Run<'_, 'p>,
        mut trace: Option<&mut Trace<'p>>,
    ) -> Result<Halt<'p>, RuntimeError> {
        let mut log_w = 0.0;
        loop {
            match run(machine, &mut fuel, self.out) {
                Step::Done(value) => return Ok(Halt::Done { value, log_w }),
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Sample { dist, addr, k } => {
                    let d = dist_of(&dist);
                    // `drawn` is what tells the proposal density of `MH` apart from
                    // the values it merely carried over.
                    let (value, drawn) = match &run_as.source {
                        Source::Fresh => (d.sample(ctx.rng), true),
                        Source::Reuse {
                            trace: old,
                            resample,
                        } => match old.get(&addr) {
                            // The chosen site is resampled; every other address the
                            // old trace holds is reused unconditionally, which is
                            // what makes the reverse proposal exactly computable
                            // (§ 7.1, step 5).
                            Some(choice) if &addr != *resample => (choice.value.clone(), false),
                            _ => (d.sample(ctx.rng), true),
                        },
                    };
                    if let Some(t) = trace.as_deref_mut() {
                        let log_p = d.log_prob(&value);
                        // Two clones of a reused value — one for the trace, one for
                        // the machine, which needs ownership. Deliberately left: a
                        // `Value` clone is an `Rc` bump for anything compound and a
                        // register copy for a scalar, and the alternative (a trace
                        // of `Rc<Value>`) would put an indirection on every read of
                        // every choice to save an increment on one path.
                        t.record(addr, value.clone(), log_p, drawn);
                    }
                    machine = k.resume(value);
                }
                Step::Observe { dist, value, k, .. } => {
                    // `Forward` ignores observations, so it does not pay for a
                    // density it will never look at.
                    if !run_as.barrier && !run_as.weighted {
                        machine = k.resume(Value::Unit);
                        continue;
                    }
                    let log_p = dist_of(&dist).log_prob(&value);
                    if run_as.barrier {
                        return Ok(Halt::Barrier {
                            log_alpha: log_p,
                            machine: k.resume(Value::Unit),
                            fuel,
                        });
                    }
                    log_w += log_p;
                    if let Some(t) = trace.as_deref_mut() {
                        t.weigh(log_p);
                    }
                    machine = k.resume(Value::Unit);
                }
                Step::Factor { log_w: w, k } => {
                    if run_as.barrier {
                        return Ok(Halt::Barrier {
                            log_alpha: w,
                            machine: k.resume(Value::Unit),
                            fuel,
                        });
                    }
                    if run_as.weighted {
                        log_w += w;
                        if let Some(t) = trace.as_deref_mut() {
                            t.weigh(w);
                        }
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
                    let dist =
                        self.nested(&strategy, &inner, &addr, &ctx.seed, ctx.depth, k.span())?;
                    machine = k.resume(Value::Dist(dist));
                }
            }
        }
    }

    /// A whole execution of a model from its start, with fresh values — what the
    /// sampling strategies of plan 4 do.
    fn execute(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        weighted: bool,
    ) -> Result<Outcome<'p>, RuntimeError> {
        let machine = Machine::start_model(self.program, model);
        // The step limit is per execution (§ 7.6), so one budget spans the whole
        // run of this model, not each segment between stops.
        let run_as = Run {
            source: Source::Fresh,
            weighted,
            barrier: false,
        };
        let mut ctx = Context {
            rng,
            seed: *seed,
            depth,
        };
        match self.run_once(machine, self.limits.fuel, &mut ctx, &run_as, None)? {
            Halt::Done { value, log_w } => Ok(Outcome { value, log_w }),
            Halt::Barrier { .. } => unreachable!("no barrier was asked for"),
        }
    }

    /// `Enumerate`: depth-first over the support of every `Sample`, with the
    /// weight carried along each path (§ 5).
    fn enumerate(
```


- [ ] **Шаг 3: Объявить модули**

Порядок объявлений алфавитный: `smc` встанет между `mh` и `trace` в задаче 4.

**Edit:** `crates/kestrel-infer/src/lib.rs`

Заменить:

```rust
mod driver;
```

на:

```rust
mod driver;
mod mh;
mod trace;
```


- [ ] **Шаг 4: Metropolis–Hastings**

Инициализация до 1000 попыток, предложение с переиспользованием трассы, принятие по § 7.1 и ESS цепи в результате.

**File:** `crates/kestrel-infer/src/mh.rs`

```rust
//! Single-site lightweight Metropolis–Hastings (Wingate, Stuhlmüller, Goodman,
//! 2011), as § 7.1 of the main spec specifies it and § 4 of the plan-5 design
//! fills in.
//!
//! A proposal re-runs the whole program, reusing the previous trace's value at
//! every address but the one it resamples. That is only sound because the machine
//! is deterministic given the values it is handed (§ 6.3) and because a nested
//! `infer` is a function of its address (§ 7.5): the run therefore follows the
//! same path, with the same addresses, until it passes the resampled site.

use std::rc::Rc;

use kestrel_machine::num::chain_ess;
use kestrel_machine::value::{ModelValue, compare_values, values_equal};
use kestrel_machine::{Addr, Dist, RuntimeError, Value, codes};
use kestrel_syntax::Span;
use rand_chacha::ChaCha20Rng;
use rand_core::{Rng, SeedableRng};

use crate::driver::{Context, Driver, Halt, Run, Source};
use crate::trace::Trace;

/// How many times the chain may try to find a starting trace with finite weight
/// before giving up (§ 4.1). Documented rather than configurable: a program whose
/// prior never reaches its observations needs a different program, not a larger
/// number here.
const START_ATTEMPTS: u32 = 1000;

impl<'p> Driver<'p, '_, '_> {
    /// `MH(n, burn)`: `burn + n` proposals, of which the last `n` states are kept.
    pub(crate) fn metropolis(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        n: usize,
        burn: usize,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        let mut rng = ChaCha20Rng::from_seed(seed);
        let (mut state, mut trace) = self.start(model, &mut rng, &seed, depth, span)?;
        let mut points: Vec<(Value<'p>, f64)> = Vec::with_capacity(n);
        for step in 0..burn + n {
            if let Some((value, accepted)) = self.propose(model, &mut rng, &seed, depth, &trace)? {
                state = value;
                trace = accepted;
            }
            if step >= burn {
                points.push((state.clone(), 0.0));
            }
        }
        // Equal weights, and an effective sample size that says what the chain is
        // worth rather than how many points it holds (§ 4.4).
        let ess = chain_ess_of(&points);
        Dist::chain(points, ess)
            .map(Rc::new)
            .map_err(|message| RuntimeError::new(codes::NOT_COMPARABLE, message, span))
    }

    /// The first state: run with fresh values until the weight is finite.
    fn start(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<(Value<'p>, Trace<'p>), RuntimeError> {
        for _ in 0..START_ATTEMPTS {
            let mut trace = Trace::new();
            let machine = kestrel_machine::Machine::start_model(self.program, model);
            let run_as = Run {
                source: Source::Fresh,
                weighted: true,
                barrier: false,
            };
            let mut ctx = Context {
                rng,
                seed: *seed,
                depth,
            };
            let halt = self.run_once(
                machine,
                self.limits.fuel,
                &mut ctx,
                &run_as,
                Some(&mut trace),
            )?;
            let Halt::Done { value, .. } = halt else {
                unreachable!("no barrier was asked for")
            };
            if trace.log_gamma() > f64::NEG_INFINITY {
                return Ok((value, trace));
            }
        }
        Err(RuntimeError::new(
            codes::ZERO_LIKELIHOOD,
            format!(
                "апостериорное распределение не определено: стратегия `MH` не нашла \
                 трассы с конечным весом за {START_ATTEMPTS} попыток"
            ),
            span,
        ))
    }

    /// One proposal. Returns the new state when it is accepted.
    fn propose(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        trace: &Trace<'p>,
    ) -> Result<Option<(Value<'p>, Trace<'p>)>, RuntimeError> {
        // A trace with no choices has nothing to resample: the chain stands still
        // on a deterministic answer, which is the right answer.
        if trace.is_empty() {
            return Ok(None);
        }
        let site = trace.order()[pick(rng, trace.len())].clone();
        let mut proposed = Trace::new();
        let machine = kestrel_machine::Machine::start_model(self.program, model);
        let run_as = Run {
            source: Source::Reuse {
                trace,
                resample: &site,
            },
            weighted: true,
            barrier: false,
        };
        let mut ctx = Context {
            rng,
            seed: *seed,
            depth,
        };
        let halt = self.run_once(
            machine,
            self.limits.fuel,
            &mut ctx,
            &run_as,
            Some(&mut proposed),
        )?;
        let Halt::Done { value, .. } = halt else {
            unreachable!("no barrier was asked for")
        };
        // The invariant of § 7.1 step 4: the resampled address cannot vanish,
        // because the run follows the same path until it reaches that address.
        // Its failure means the machine is not deterministic, which is a bug here
        // and not an error in the user's program.
        debug_assert!(
            proposed.contains(&site),
            "the resampled address disappeared from the proposal: {site}"
        );
        if proposed.log_gamma() == f64::NEG_INFINITY {
            return Ok(None);
        }
        // `fresh` are the addresses the proposal drew; `stale` are the ones the
        // reverse move would have to draw to get back — the resampled site, and
        // whatever the proposal dropped.
        let stale: Vec<Addr> = trace
            .order()
            .iter()
            .filter(|a| **a == site || !proposed.contains(a))
            .cloned()
            .collect();
        let log_q_fwd = -(trace.len() as f64).ln() + proposed.log_density_at(proposed.fresh());
        let log_q_rev = -(proposed.len() as f64).ln() + trace.log_density_at(&stale);
        let log_alpha = proposed.log_gamma() - trace.log_gamma() + log_q_rev - log_q_fwd;
        let accept = log_alpha >= 0.0 || unit(rng).ln() < log_alpha;
        Ok(accept.then_some((value, proposed)))
    }
}

/// The chain's effective sample size (§ 4.4).
///
/// Numeric states are measured directly. For anything else there is no
/// autocorrelation of values to take, so the answer is the worst effective sample
/// size among the values the chain visits often enough to estimate at all — a
/// chain over an enum is judged by how well it pins down the probability of a
/// state, and the worst-pinned state is the honest summary.
fn chain_ess_of(points: &[(Value<'_>, f64)]) -> f64 {
    let n = points.len();
    if n == 0 {
        return 0.0;
    }
    let numeric: Option<Vec<f64>> = points
        .iter()
        .map(|(v, _)| match v {
            Value::Int(k) => Some(*k as f64),
            Value::Float(x) => Some(*x),
            Value::Bool(b) => Some(f64::from(*b)),
            _ => None,
        })
        .collect();
    if let Some(series) = numeric {
        return chain_ess(&series);
    }
    // Frequencies by sorting, not by scanning: the first version compared each
    // state against the values already seen and stopped at 128 of them, so a value
    // that appears late in the chain — possibly the most frequent one — was never
    // counted at all. Sorting the indices by the total order costs `n log n`
    // comparisons and counts every value.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| {
        compare_values(&points[*a].0, &points[*b].0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut frequent: Vec<usize> = Vec::new();
    let mut best = (0usize, 0usize);
    let mut run_start = 0usize;
    // A value needs a hundredth of the chain to be estimable at all, so there can
    // never be more than a hundred of them: no cap is needed, the threshold is one.
    let threshold = ((n as f64) * 0.01).ceil() as usize;
    for i in 1..=n {
        let same = i < n
            && compare_values(&points[order[i]].0, &points[order[run_start]].0)
                == Some(std::cmp::Ordering::Equal);
        if same {
            continue;
        }
        let count = i - run_start;
        if count > best.1 {
            best = (order[run_start], count);
        }
        if count >= threshold {
            frequent.push(order[run_start]);
        }
        run_start = i;
    }
    // Nothing reaches a hundredth: the most frequent value is the only probability
    // this chain could estimate, so it is the one measured.
    if frequent.is_empty() {
        frequent.push(best.0);
    }
    frequent
        .iter()
        .map(|first| {
            let indicators: Vec<f64> = points
                .iter()
                .map(|(v, _)| f64::from(values_equal(&points[*first].0, v) == Some(true)))
                .collect();
            chain_ess(&indicators)
        })
        .fold(f64::INFINITY, f64::min)
}

/// A uniform index below `n`, from the same stream everything else uses.
fn pick(rng: &mut ChaCha20Rng, n: usize) -> usize {
    ((unit(rng) * n as f64) as usize).min(n - 1)
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}
```


- [ ] **Шаг 5: Распределение целиком, без печати**

Статистическим тестам нужны все точки цепи — печатать и разбирать двадцать тысяч значений значило бы мерить форматтер.

**Edit:** `crates/kestrel-infer/tests/common/mod.rs`

Заменить:

```rust
    let scale = want.abs().max(1.0);
    assert!(
        (got - want).abs() <= tol * scale,
        "{what}: got {got}, want {want}"
    );
}
```

на:

```rust
    let scale = want.abs().max(1.0);
    assert!(
        (got - want).abs() <= tol * scale,
        "{what}: got {got}, want {want}"
    );
}

/// Runs a program up to its first `infer`, performs it, and hands the resulting
/// distribution to `f`.
///
/// The statistical tests need every point of a chain or a particle cloud — twenty
/// thousand of them — and printing and re-parsing that would measure the formatter
/// as much as the sampler. A callback rather than a return value because a `Dist`
/// borrows the program it came from.
pub fn with_inferred<T>(
    src: &str,
    seed: u64,
    f: impl FnOnce(&kestrel_machine::Dist<'_>) -> T,
) -> T {
    let program = compile(src);
    let mut sink = Vec::new();
    let mut fuel = Limits::default().fuel;
    let (strategy, model, addr) = match kestrel_machine::run(
        kestrel_machine::Machine::new(&program),
        &mut fuel,
        &mut sink,
    ) {
        kestrel_machine::Step::Infer {
            strategy,
            model: kestrel_machine::Value::Model(model),
            addr,
            ..
        } => (strategy, model, addr),
        _ => panic!("the program must reach `infer`"),
    };
    let limits = Limits::default();
    let dist = kestrel_infer::infer(
        &program,
        &strategy,
        &model,
        &kestrel_infer::program_seed(seed),
        &addr,
        0,
        &limits,
        kestrel_syntax::Span::new(0, 1),
        &mut sink,
    )
    .expect("inference failed");
    f(&dist)
}
```


- [ ] **Шаг 6: Тесты MH**

**File:** `crates/kestrel-infer/tests/mh.rs`

```rust
//! `MH`: the chain against exact answers, its own reported precision, and the
//! cases the algorithm's proof is about (plan-5 design § 4, § 9.1).

mod common;

use common::{err, numbers, out, out_seeded};
use kestrel_machine::codes;

/// The average of a sample and the standard error of that average — the yardstick
/// the accuracy tests use, computed from independent runs rather than from
/// anything a single run reports about itself.
fn mean_and_standard_error(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let variance = xs.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0);
    (mean, (variance / n).sqrt())
}

/// A discrete prior with ten observations: `Enumerate` gives the posterior
/// exactly, so the chain has something to be judged against.
const COIN: &str = "\
model coin(flips: List<Bool>) -> Float {
    let p = sample(Categorical([(0.25, 1.0), (0.5, 1.0), (0.75, 1.0)]))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
let data = [true, true, false, true, true, false, true, true, true, false]
";

/// Independent chains, and a yardstick that does not come from the chain.
///
/// The first version of this test took its tolerance from the ESS the same run
/// reported, on the argument that an overstated ESS only makes the test stricter.
/// The outside review broke that: an **understated** ESS makes it looser, so a
/// wrong chain could pass by reporting little precision. The tolerance now comes
/// from the spread of twelve independent chains, which no single run can inflate,
/// and the reported ESS is checked against that spread instead of trusted.
#[test]
fn independent_chains_agree_with_the_exact_posterior() {
    let exact = numbers(&out(&format!(
        "{COIN}let d = infer(Enumerate, coin(data))
print(d.mean)
print(d.prob(0.75))
print(d.variance)
"
    )));
    let (exact_mean, exact_p, exact_var) = (exact[0], exact[1], exact[2]);

    let src = format!(
        "{COIN}let c = infer(MH(4000, 400), coin(data))
print(c.mean)
print(c.prob(0.75))
print(c.ess)
"
    );
    let chains: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    let column = |i: usize| chains.iter().map(|r| r[i]).collect::<Vec<f64>>();

    for (i, want, what) in [(0, exact_mean, "mean"), (1, exact_p, "P(0.75)")] {
        let xs = column(i);
        let (m, se) = mean_and_standard_error(&xs);
        assert!(
            (m - want).abs() <= 4.0 * se,
            "{what}: twelve chains average {m}, exact is {want}, four standard \
             errors of that average is {}",
            4.0 * se
        );
    }

    // The reported ESS has to agree with the precision the chains actually show.
    // A chain mean has variance `posterior variance / ESS`, so the spread across
    // chains implies an ESS; with twelve chains that implied value is itself noisy
    // to about forty per cent, and the check is a factor of three — enough to catch
    // a report that is wrong by an order of magnitude, which is the failure that
    // would let a bad chain hide behind a loose tolerance.
    let means = column(0);
    let (_, se_of_average) = mean_and_standard_error(&means);
    let per_chain_sd = se_of_average * (means.len() as f64).sqrt();
    let implied = exact_var / (per_chain_sd * per_chain_sd);
    let reported = mean_and_standard_error(&column(2)).0;
    assert!(
        reported / implied < 3.0 && implied / reported < 3.0,
        "the chains report ESS = {reported}, their own spread implies {implied}"
    );
}

/// The case the invariant of § 7.1 is about: branches that make a different number
/// of choices, so a proposal can add or drop addresses and the `stale` term of the
/// acceptance ratio starts to matter.
///
/// Verified to have teeth by mutation: dropping `trace.log_density_at(&stale)`
/// from the acceptance ratio makes this test fail — twelve chains average a mean of
/// 1.298 where the exact answer is 1.5, against a four-standard-error tolerance of
/// 0.030.
///
/// The mutation also fails the coin test above (0.616 against 0.667) and the reuse
/// test below, which corrects a guess made when this comment was first written:
/// `stale` always holds the resampled address, so its density is needed even when
/// the trace never changes shape. The `stale` term is not only about structure.
#[test]
fn a_trace_whose_structure_changes_still_converges() {
    const BRANCHY: &str = "model branchy() -> Int {
    let long = sample(Bernoulli(0.5))
    let k = if long {
        let a = sample(Bernoulli(0.5))
        let b = sample(Bernoulli(0.5))
        let c = sample(Bernoulli(0.5))
        (if a { 1 } else { 0 }) + (if b { 1 } else { 0 }) + (if c { 1 } else { 0 })
    } else {
        0
    }
    observe(Bernoulli(0.9), k > 0)
    k
}
";
    let exact = numbers(&out(&format!(
        "{BRANCHY}let d = infer(Enumerate, branchy())
print(d.mean)
print(d.prob(0))
"
    )));
    let src = format!(
        "{BRANCHY}let c = infer(MH(4000, 400), branchy())
print(c.mean)
print(c.prob(0))
"
    );
    let chains: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    for (i, what) in [(0, "mean"), (1, "P(0)")] {
        let xs: Vec<f64> = chains.iter().map(|r| r[i]).collect();
        let (m, se) = mean_and_standard_error(&xs);
        assert!(
            (m - exact[i]).abs() <= 4.0 * se,
            "{what}: twelve chains average {m}, exact is {}, 4 SE = {}",
            exact[i],
            4.0 * se
        );
    }
}

/// Reuse is unconditional (§ 7.1 step 2): a value carried over from the previous
/// trace keeps its place even when the distribution at that address has changed so
/// much that the old value now has zero density. The proposal is then rejected by
/// its weight, which is what keeps the reverse move computable — a sampler that
/// "repaired" such a value by drawing a new one would break detailed balance.
///
/// The tolerance is the spread of twelve independent chains, like the tests above,
/// and the test is mutation-verified: making the reuse conditional — drawing afresh
/// when the old value falls outside the new support, which is the tempting wrong
/// implementation — fails it, and fails nothing else. Twelve chains then average
/// 1.2777 against an exact 1.5134, at a tolerance of 0.0223.
#[test]
fn a_reused_value_outside_its_new_support_is_rejected_not_repaired() {
    // The bound of the second choice is drawn by the first, so resampling the
    // first can leave the second outside its own support.
    const NESTED: &str = "\
model nested_range() -> Int {
    let hi = sample(UniformInt(1, 6))
    let k = sample(UniformInt(1, hi))
    observe(Bernoulli(0.9), k <= 2)
    k
}
";
    let exact = numbers(&out(&format!(
        "{NESTED}let d = infer(Enumerate, nested_range())
print(d.mean)
"
    )))[0];
    let src = format!(
        "{NESTED}let c = infer(MH(4000, 400), nested_range())
print(c.mean)
"
    );
    let means: Vec<f64> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed))[0])
        .collect();
    let (m, se) = mean_and_standard_error(&means);
    assert!(
        (m - exact).abs() <= 4.0 * se,
        "twelve chains average {m}, exact is {exact}, four standard errors is {}",
        4.0 * se
    );
}

/// A model that makes no choices has nothing to propose. The chain stands still,
/// which is the right answer, and its effective sample size is one — the honest
/// count of independent points in a run that never moved.
#[test]
fn a_model_without_choices_stands_still() {
    let text = out("\
model fixed() -> Int {
    observe(Bernoulli(0.5), true)
    7
}
let d = infer(MH(500, 10), fixed())
print(d.mean)
print(d.ess)
");
    let v = numbers(&text);
    // A weighted mean of five hundred identical sevens is seven, up to the last
    // bit of the summation — the value is exact, its arithmetic is not.
    assert!(
        (v[0] - 7.0).abs() < 1e-12,
        "the only value the model can return: {}",
        v[0]
    );
    assert_eq!(v[1], 1.0, "a chain that never moved is worth one point");
}

/// The chain has to move and to stay: a chain that accepted everything would not
/// be sampling the posterior, and one that accepted nothing would not be a chain.
/// The acceptance rate itself is not a query, so this is its visible consequence.
#[test]
fn the_chain_both_moves_and_stays() {
    let src = format!(
        "{COIN}\
let chain = infer(MH(2000, 100), coin(data))
let xs = chain.samples
print(len(xs))
print(len(chain.table))
"
    );
    let v = numbers(&out(&src));
    assert_eq!(v[0], 2000.0, "every state is kept");
    // The posterior has three values; a chain that never moved would show one, a
    // chain that moved every step would still show three — so this checks the
    // weaker half, and the agreement test above checks the rest.
    assert!(v[1] > 1.0, "the chain never left its starting value");
}

/// Conditioning everything away leaves no posterior, and the message says which
/// strategy tried how hard.
#[test]
fn a_chain_that_cannot_start_is_k0512() {
    let error = err("\
model impossible() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(MH(100, 10), impossible())
print(d.mean)
");
    assert_eq!(error.code, codes::ZERO_LIKELIHOOD);
    assert!(
        error.message.contains("MH") && error.message.contains("1000"),
        "{}",
        error.message
    );
}

/// A chain carries no evidence: its states are equally weighted by construction,
/// so there is nothing to normalize against.
#[test]
fn a_chain_has_no_log_evidence() {
    let src = format!(
        "{COIN}\
let chain = infer(MH(200, 10), coin(data))
print(chain.log_evidence)
"
    );
    let error = err(&src);
    assert_eq!(error.code, codes::NOT_APPLICABLE);
    assert!(error.message.contains("log_evidence"), "{}", error.message);
}

/// The same seed reproduces the chain exactly; another seed gives a different one
/// that lands in the same place.
#[test]
fn chains_are_reproducible_and_seed_dependent() {
    let src = format!(
        "{COIN}\
let chain = infer(MH(3000, 200), coin(data))
print(chain.mean)
print(chain.prob(0.75))
"
    );
    let first = out_seeded(&src, 7);
    assert_eq!(first, out_seeded(&src, 7), "the same seed must replay");
    let other = out_seeded(&src, 8);
    assert_ne!(first, other, "another seed must give another chain");
    let (a, b) = (numbers(&first), numbers(&other));
    // Different chains, same posterior: their means cannot be far apart.
    assert!(
        (a[0] - b[0]).abs() < 0.05,
        "two chains of the same posterior: {} against {}",
        a[0],
        b[0]
    );
}
```


- [ ] **Шаг 7: Промежуточное состояние: не хватает только SMC**

Три места утверждают, что `MH` отвечает K0511: тест стратегий, тест примеров и golden-программа `missing_strategy.ksr`. `MH` теперь работает, поэтому все три сужаются до `SMC` — **буквально этим текстом**: задача 4 ищет его, чтобы заменить на конечный. Одноэлементный цикл `clippy` не пропускает, поэтому тест стратегий переписан без цикла.

**Edit:** `crates/kestrel-infer/tests/strategies.rs`

Заменить:

```rust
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
```

на:

```rust
/// `MH` приехал вместе с ядром исполнения; `SMC` — последняя стратегия, которой
/// ещё нет.
#[test]
fn smc_is_still_missing() {
    let src = "\
model m() -> Int {
    1
}
let d = infer(SMC(100), m())
print(1)
";
    let error = err(src);
    assert_eq!(error.code, codes::NO_STRATEGY);
    assert!(error.message.contains("SMC"), "{}", error.message);
}
```

**Edit:** `crates/kestrel-cli/tests/programs.rs`

Заменить:

```rust
/// The showcase in `examples/`: three of the five run now, and the two that ask
/// for `MH` or `SMC` stop with K0511 until plan 5.
#[test]
fn every_example_runs_or_names_the_missing_strategy() {
```

на:

```rust
/// The showcase in `examples/`: four of the five run now, and the one that asks
/// for `SMC` stops with K0511 until the next task.
#[test]
fn every_example_runs_or_names_the_missing_strategy() {
```

**Edit:** `crates/kestrel-cli/tests/programs.rs`

Заменить:

```rust
    // `coin` asks for MH, `surveillance_hmm` for SMC.
    let awaiting_plan_5 = ["coin.ksr", "surveillance_hmm.ksr"];
```

на:

```rust
    // `surveillance_hmm` asks for SMC, which lands in the next task.
    let awaiting_plan_5 = ["surveillance_hmm.ksr"];
```

**Edit:** `crates/kestrel-cli/tests/programs/missing_strategy.ksr`

Заменить:

```text
// Ошибка выполнения: MH появится в следующей версии (K0511).
```

на:

```text
// Ошибка выполнения: SMC появится в следующей версии (K0511).
```

**Edit:** `crates/kestrel-cli/tests/programs/missing_strategy.ksr`

Заменить:

```text
let d = infer(MH(1000, 100), coin([true, false, true]))
```

на:

```text
let d = infer(SMC(1000), coin([true, false, true]))
```


- [ ] **Шаг 8: Прогнать тесты вывода**

Выполнить: `cargo test -p kestrel-infer -p kestrel-cli`
Ожидается: PASS: цепь совпадает с точным ответом `Enumerate` на той же модели, модель без выборов даёт неподвижную цепь с ESS = 1, `coin.ksr` считает, `surveillance_hmm.ksr` по-прежнему просит SMC


- [ ] **Шаг 9: Внести поправки § 7.1 и § 7.2**

ESS цепи у результата MH (включая предел по лагам и то, что достигнутый предел делает оценку верхней границей) и форма `Empirical` с готовым ESS.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
   Адрес, общий для `x` и `x'` (кроме `a`), в обоих направлениях берётся из
   предыдущего состояния. Поэтому обратный ход из `x'` порождает `x` ровно при
   пересэмплировании `a` и свежих выборах `stale`, и `q_rev` выше — точная
   вероятность обратного предложения. Условие детального баланса выполняется для
   `γ`.
6. После `burn` шагов сохраняется каждое состояние цепи, итого `n` точек.

**SMC** — bootstrap particle filter, допускает **разное число наблюдений** у
частиц:

- Состояние: N частиц `(Resume или Done-значение, W_i)`, где `W_i` —
  **нормированные** веса, Σ W_i = 1. Начальные `W_i = 1/N`, `log Z = 0`.
```

на:

```markdown
   Адрес, общий для `x` и `x'` (кроме `a`), в обоих направлениях берётся из
   предыдущего состояния. Поэтому обратный ход из `x'` порождает `x` ровно при
   пересэмплировании `a` и свежих выборах `stale`, и `q_rev` выше — точная
   вероятность обратного предложения. Условие детального баланса выполняется для
   `γ`.
6. После `burn` шагов сохраняется каждое состояние цепи, итого `n` точек.
7. **`ess` результата — ESS цепи, а не `n`.** Точки цепи зависимы, поэтому
   `1/Σw²` при равных весах сообщил бы `n` независимых наблюдений там, где их
   бывает в сотню раз меньше. Оценка — начальная положительная последовательность
   (Geyer): `ESS = n / (1 + 2 Σ ρ_t)`, суммирование парами `(ρ_{2m} + ρ_{2m+1})`
   до первой неположительной пары, результат зажат в `[1, n]`. Суммирование
   дополнительно ограничено `min(n/4, 2000)` лагами: лаг, оценённый по четверти
   цепи, сам по себе шум, а `n` лагов стоили бы `O(n²)`. Если предел достигнут, а
   пары всё ещё положительны, оценка — **верхняя граница** ESS, и цепь смешивается
   хуже, чем говорит число. Для числовой цепи
   берутся сами значения; для нечисловой — минимум по значениям с эмпирической
   вероятностью ≥ 0.01 от ESS их индикаторов (то есть худшая из вероятностей,
   которые эта цепь вообще способна оценить); у неподвижной цепи ESS = 1.

**SMC** — bootstrap particle filter, допускает **разное число наблюдений** у
частиц:

- Состояние: N частиц `(Resume или Done-значение, W_i)`, где `W_i` —
  **нормированные** веса, Σ W_i = 1. Начальные `W_i = 1/N`, `log Z = 0`.
```

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

````markdown
// kestrel-machine::dist — закрытое перечисление, а не трейт: набор распределений
// в v0.1 фиксирован, поэтому компилятор проверяет полноту обработки, а значение
// проще копировать, сравнивать и печатать.
enum Dist<'p> {
    Builtin(Builtin),                                        // Bernoulli, Normal, …
    Exact { table: Vec<(Value<'p>, f64)>, log_z: f64 },       // отсортирована, log p
    Empirical { points: Vec<(Value<'p>, f64)>, log_z: Option<f64> },  // log w
}

impl Dist<'_> {
    fn sample(&self, rng: &mut dyn RngCore) -> Value;   // вызывает только kestrel-infer
    fn log_prob(&self, v: &Value) -> f64;               // вне носителя → -inf
    fn support(&self) -> Option<Vec<(Value, f64)>>;     // Some — конечный носитель
    fn mean(&self) -> f64;                              // только для Dist<Num>
    fn variance(&self) -> f64;
    fn log_evidence(&self) -> Option<f64>;              // None — нет у этого вида
    fn ess(&self) -> Option<f64>;
}
```

- `sample`, `log_prob`, `mean`, `variance` **не возвращают ошибок**: параметры
  проверены при конструировании (§ 4.9), тип значения гарантирован проверкой
  типов, `NaN` в наблюдении машина отсекает до вызова `log_prob`.
- `mean`/`variance` вызываются только для `Dist<Int>`/`Dist<Float>`, это гарантирует
````

на:

````markdown
// kestrel-machine::dist — закрытое перечисление, а не трейт: набор распределений
// в v0.1 фиксирован, поэтому компилятор проверяет полноту обработки, а значение
// проще копировать, сравнивать и печатать.
enum Dist<'p> {
    Builtin(Builtin),                                        // Bernoulli, Normal, …
    Exact { table: Vec<(Value<'p>, f64)>, log_z: f64 },       // отсортирована, log p
    Empirical {                                              // log w
        points: Vec<(Value<'p>, f64)>,
        log_z: Option<f64>,
        ess: Option<f64>,   // готовый ESS: заполняет MH, остальные — None
    },
}

impl Dist<'_> {
    fn sample(&self, rng: &mut dyn RngCore) -> Value;   // вызывает только kestrel-infer
    fn log_prob(&self, v: &Value) -> f64;               // вне носителя → -inf
    fn support(&self) -> Option<Vec<(Value, f64)>>;     // Some — конечный носитель
    fn mean(&self) -> f64;                              // только для Dist<Num>
    fn variance(&self) -> f64;
    fn log_evidence(&self) -> Option<f64>;              // None — нет у этого вида
    fn ess(&self) -> Option<f64>;   // готовый, если есть; иначе 1/Σw²
}

// Результат цепи строится отдельным конструктором: веса равны, свидетельства нет,
// ESS посчитан по автокорреляции.
fn chain(points: Vec<(Value<'p>, f64)>, ess: f64) -> Result<Dist<'p>, BuildError>;
```

- `sample`, `log_prob`, `mean`, `variance` **не возвращают ошибок**: параметры
  проверены при конструировании (§ 4.9), тип значения гарантирован проверкой
  типов, `NaN` в наблюдении машина отсекает до вызова `log_prob`.
- `mean`/`variance` вызываются только для `Dist<Int>`/`Dist<Float>`, это гарантирует
````

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

````markdown

Оценка — по автокорреляции, правило начальной положительной последовательности
(Geyer): `γ_t = (1/n) Σ_{i≤n−t} (x_i − x̄)(x_{i+t} − x̄)`, `ρ_t = γ_t / γ_0`,
```
ESS = n / (1 + 2 Σ_{t=1}^{T} ρ_t),
```
где суммирование идёт парами `(ρ_{2m} + ρ_{2m+1})`, пока пара положительна.
Результат зажимается в `[1, n]`.

- **Числовая цепь** — по самим значениям.
- **Нечисловая цепь** (перечисления, списки, кортежи): автокорреляции значений
  нет, поэтому берётся **минимум по значениям с эмпирической вероятностью
  ≥ 0.01** от ESS их индикаторных последовательностей — эффективный размер
  выборки для худшей из вероятностей, которые вообще можно оценить по этой цепи.
````

на:

````markdown

Оценка — по автокорреляции, правило начальной положительной последовательности
(Geyer): `γ_t = (1/n) Σ_{i≤n−t} (x_i − x̄)(x_{i+t} − x̄)`, `ρ_t = γ_t / γ_0`,
```
ESS = n / (1 + 2 Σ_{t=1}^{T} ρ_t),
```
где суммирование идёт парами `(ρ_{2m} + ρ_{2m+1})`, пока пара положительна, но не
дольше `min(n/4, 2000)` лагов: лаг, оценённый по четверти цепи, сам по себе шум, а
`n` лагов стоили бы `O(n²)`. Достигнутый предел означает, что оценка — верхняя
граница ESS. Результат зажимается в `[1, n]`.

- **Числовая цепь** — по самим значениям.
- **Нечисловая цепь** (перечисления, списки, кортежи): автокорреляции значений
  нет, поэтому берётся **минимум по значениям с эмпирической вероятностью
  ≥ 0.01** от ESS их индикаторных последовательностей — эффективный размер
  выборки для худшей из вероятностей, которые вообще можно оценить по этой цепи.
````


- [ ] **Шаг 10: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates/kestrel-infer crates/kestrel-cli docs/superpowers/specs
git commit -m "feat(infer): the execution core, the trace, and MH"
```


---

### Задача 4: SMC и снятие K0511

**Files:**
- Create: `crates/kestrel-infer/src/smc.rs`, `crates/kestrel-infer/tests/smc.rs`, `crates/kestrel-cli/tests/programs/particles.ksr`, `crates/kestrel-cli/tests/programs/particles.expected`
- Modify: `crates/kestrel-infer/src/driver.rs`, `crates/kestrel-infer/src/lib.rs`, `crates/kestrel-infer/tests/strategies.rs`, `crates/kestrel-cli/tests/programs.rs`, `crates/kestrel-machine/src/error.rs`
- Delete: `crates/kestrel-cli/tests/programs/missing_strategy.ksr` и два его ожидаемых файла
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`, `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

**Interfaces:**
- Consumes: `run_once` с `Run::barrier` и `Halt::Barrier` (задача 3), `Dist::empirical` с `log_z`.
- Produces: `Driver::sequential(model, seed, depth, n, span)`; после этой задачи `codes::NO_STRATEGY` не существует, а `Strategy` покрыта целиком.

- [ ] **Шаг 1: Частицы, барьеры и ресэмплирование**

`log Z` накапливается до нормализации весов, поэтому ресэмплирование его не меняет. Одна равномерная на всю операцию входит в отдельную функцию: свойство «частица веса `w` получает `⌊n·w⌋` или `⌈n·w⌉` копий» проверяется по смещению исчерпывающе, а не по нескольким seed.

**File:** `crates/kestrel-infer/src/smc.rs`

```rust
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
```


- [ ] **Шаг 2: Объявить модуль**

**Edit:** `crates/kestrel-infer/src/lib.rs`

Заменить:

```rust
mod driver;
mod mh;
mod trace;
```

на:

```rust
mod driver;
mod mh;
mod smc;
mod trace;
```


- [ ] **Шаг 3: Диспетчеризация последней стратегии и снятие заглушки**

`Halt::Barrier` теперь читает `smc.rs`, поэтому `#[allow(dead_code)]`, который задача 3 поставила ради `clippy -D warnings`, уходит вместе со своим обещанием.

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
pub(crate) enum Halt<'p> {
    Done {
        value: Value<'p>,
        log_w: f64,
    },
    /// Only when a barrier was asked for: the weight of the segment just ended,
    // Read by `SMC` in the next task; the variant exists now because the core
    // that produces it is this task's subject, and `clippy -D warnings` does not
    // pass a variant nothing reads.
    #[allow(dead_code)]
    /// the machine ready to continue past it, and the fuel that is left — a
    /// particle carries its own budget across barriers, as `Enumerate`'s branches
    /// already do.
    Barrier {
        log_alpha: f64,
        machine: Machine<'p>,
```

на:

```rust
pub(crate) enum Halt<'p> {
    Done {
        value: Value<'p>,
        log_w: f64,
    },
    /// Only when a barrier was asked for: the weight of the segment just ended,
    /// the machine ready to continue past it, and the fuel that is left — a
    /// particle carries its own budget across barriers, as `Enumerate`'s branches
    /// already do.
    Barrier {
        log_alpha: f64,
        machine: Machine<'p>,
```

**Edit:** `crates/kestrel-infer/src/driver.rs`

Заменить:

```rust
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        match strategy {
            Strategy::Forward(n) => self.sampling(model, seed, depth, span, n, false),
            Strategy::Importance(n) => self.sampling(model, seed, depth, span, n, true),
            Strategy::Enumerate => self.enumerate(model, seed, depth, span),
            Strategy::Mh(n, burn) => self.metropolis(model, seed, depth, n, burn, span),
            Strategy::Smc(_) => Err(RuntimeError::new(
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
```

на:

```rust
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        match strategy {
            Strategy::Forward(n) => self.sampling(model, seed, depth, span, n, false),
            Strategy::Importance(n) => self.sampling(model, seed, depth, span, n, true),
            Strategy::Enumerate => self.enumerate(model, seed, depth, span),
            Strategy::Mh(n, burn) => self.metropolis(model, seed, depth, n, burn, span),
            Strategy::Smc(n) => self.sequential(model, seed, depth, n, span),
        }
    }

    /// `Forward(n)` and `Importance(n)`: n independent executions, sampling at
    /// every `Sample`. They differ only in whether the weight is kept.
    fn sampling(
```


- [ ] **Шаг 4: K0511 уходит в резерв**

Номер не переиспользуется: коды уже записаны в тестах, сообщениях и спецификациях.

**Edit:** `crates/kestrel-machine/src/error.rs`

Заменить:

```rust
    pub const TOO_DEEP: &str = "K0509";
    /// The query does not apply to this kind of distribution.
    pub const NOT_APPLICABLE: &str = "K0510";
    /// The strategy is not implemented yet (`MH`, `SMC`).
    pub const NO_STRATEGY: &str = "K0511";
    /// Every execution got zero weight, so there is no posterior.
    pub const ZERO_LIKELIHOOD: &str = "K0512";
}
```

на:

```rust
    pub const TOO_DEEP: &str = "K0509";
    /// The query does not apply to this kind of distribution.
    pub const NOT_APPLICABLE: &str = "K0510";
    // K0511 is retired, not renumbered: it meant "this strategy is not implemented
    // yet", and with `MH` and `SMC` in place nothing can raise it. The number stays
    // reserved so the codes already written down — in tests, in messages, in the
    // specs — keep meaning what they meant.
    /// Every execution got zero weight, so there is no posterior.
    pub const ZERO_LIKELIHOOD: &str = "K0512";
}
```


- [ ] **Шаг 5: Тесты SMC**

**File:** `crates/kestrel-infer/tests/smc.rs`

```rust
//! `SMC`: particles against exact answers, the evidence it reports, and the cases
//! the filter's argument is about (plan-5 design § 5, § 9.1).

mod common;

use common::{err, numbers, out, out_seeded};
use kestrel_machine::codes;

/// The average of a sample and the standard error of that average: the yardstick
/// comes from independent runs, never from a number a single run reports about
/// itself.
fn mean_and_standard_error(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let variance = xs.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (n - 1.0);
    (mean, (variance / n).sqrt())
}

/// The surveillance HMM of `examples/`: three states, seven days. `Enumerate`
/// walks all 3⁷ trajectories, so the posterior and the evidence are known exactly.
const HMM: &str = "\
enum Threat { Calm, Planning, Imminent }

fn step(s: Threat) -> List<(Threat, Float)> {
    match s {
        Calm => [(Calm, 0.8), (Planning, 0.2)]
        Planning => [(Calm, 0.1), (Planning, 0.7), (Imminent, 0.2)]
        Imminent => [(Planning, 0.3), (Imminent, 0.7)]
    }
}

fn rate(s: Threat) -> Float {
    match s {
        Calm => 1.0
        Planning => 4.0
        Imminent => 9.0
    }
}

model track(state: Threat, days: List<Int>) -> Threat {
    observe(Poisson(rate(state)), head(days))
    let rest = tail(days)
    if is_empty(rest) {
        state
    } else {
        track(sample(Categorical(step(state))), rest)
    }
}

model watch(days: List<Int>) -> Threat {
    track(sample(Categorical([(Calm, 0.9), (Planning, 0.1)])), days)
}
let calls = [1, 0, 2, 5, 4, 8, 11]
";

#[test]
fn particles_agree_with_the_exact_posterior_and_evidence() {
    let exact = numbers(&out(&format!(
        "{HMM}\
let d = infer(Enumerate, watch(calls))
print(d.prob(Imminent))
print(d.log_evidence)
"
    )));
    let (exact_p, exact_log_z) = (exact[0], exact[1]);

    let src = format!(
        "{HMM}\
let d = infer(SMC(500), watch(calls))
print(d.prob(Imminent))
print(d.log_evidence)
"
    );
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();

    let ps: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    let (p, p_se) = mean_and_standard_error(&ps);
    assert!(
        (p - exact_p).abs() <= 4.0 * p_se,
        "P(Imminent): twelve runs average {p}, exact is {exact_p}, 4 SE = {}",
        4.0 * p_se
    );

    // `log Ẑ` is biased downward by Jensen's inequality, so the comparison is made
    // on the scale of `Z`, where the estimator is unbiased. That is the same shape
    // the heavy test of § 10 uses, at a size that fits the fast suite.
    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - exact_log_z).exp()).collect();
    let (mean_ratio, ratio_se) = mean_and_standard_error(&ratios);
    assert!(
        (mean_ratio - 1.0).abs() <= 4.0 * ratio_se,
        "Z: twelve runs average a ratio of {mean_ratio} to the exact evidence, \
         four standard errors is {}",
        4.0 * ratio_se
    );
}

/// A model that makes no choices gives every particle the same path, so the
/// estimate of the evidence is not an estimate at all: it must equal the exact
/// value bit for bit. This is what checks that the increments are accumulated and
/// that resampling — which cannot help here — does not disturb them.
#[test]
fn evidence_is_exact_when_there_is_nothing_to_sample() {
    let text = out("\
model certain() -> Int {
    observe(Bernoulli(0.25), true)
    observe(Poisson(2.0), 3)
    7
}
let one = infer(SMC(1), certain())
let many = infer(SMC(97), certain())
print(one.log_evidence)
print(many.log_evidence)
print(many.mean)
");
    let v = numbers(&text);
    // ln(0.25) + ln(Poisson(2).pmf(3)) = ln 0.25 + (3·ln 2 − 2 − ln 6)
    let want = 0.25_f64.ln() + (3.0 * 2.0_f64.ln() - 2.0 - 6.0_f64.ln());
    // "Exact" here means "up to the arithmetic that computes it". The machine
    // reaches the same number by a different route — `lgamma(4)` instead of `ln 6`,
    // then a `logsumexp` over identical weights — so the two differ by a few
    // roundings of terms of size |want| ≈ 3.5: sixteen epsilon covers that, and is
    // four orders tighter than the estimate a particle filter could ever give.
    let tolerance = 16.0 * f64::EPSILON * want.abs();
    assert!(
        (v[0] - want).abs() <= tolerance,
        "one particle: {} against {want}, tolerance {tolerance}",
        v[0]
    );
    assert!(
        (v[1] - want).abs() <= tolerance,
        "ninety-seven particles: {} against {want}, tolerance {tolerance}",
        v[1]
    );
    assert!(
        (v[2] - 7.0).abs() <= 16.0 * f64::EPSILON * 7.0,
        "the only value: {}",
        v[2]
    );
}

/// Particles may meet a different number of barriers — here the number of
/// observations is itself drawn — and the filter is still correct, because the
/// target of a step is a particle's own prefix. `Enumerate` says what the answer is.
#[test]
fn particles_may_meet_different_numbers_of_observations() {
    const RACE: &str = "\
model race() -> Int {
    let n = sample(UniformInt(1, 3))
    for i in range(0, n) {
        observe(Bernoulli(0.8), true)
    }
    n
}
";
    let exact = numbers(&out(&format!(
        "{RACE}\
let d = infer(Enumerate, race())
print(d.mean)
print(d.log_evidence)
"
    )));
    let src = format!(
        "{RACE}\
let d = infer(SMC(500), race())
print(d.mean)
print(d.log_evidence)
"
    );
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();
    let means: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    let (m, se) = mean_and_standard_error(&means);
    assert!(
        (m - exact[0]).abs() <= 4.0 * se,
        "mean: twelve runs average {m}, exact is {}, 4 SE = {}",
        exact[0],
        4.0 * se
    );
    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - exact[1]).exp()).collect();
    let (mean_ratio, ratio_se) = mean_and_standard_error(&ratios);
    assert!(
        (mean_ratio - 1.0).abs() <= 4.0 * ratio_se,
        "Z: ratio {mean_ratio}, 4 SE = {}",
        4.0 * ratio_se
    );
}

/// With nothing to condition on, the filter is a prior simulation and its evidence
/// is one — which in logs means exactly zero, not nearly.
#[test]
fn a_model_without_observations_has_evidence_one() {
    let text = out("\
model prior() -> Int {
    sample(UniformInt(1, 6))
}
let d = infer(SMC(400), prior())
print(d.log_evidence)
print(d.mean)
print(d.ess)
");
    let v = numbers(&text);
    assert_eq!(v[0], 0.0, "no observation can change the evidence");
    // The mean of a die, within four standard errors of 400 equal-weight draws.
    let se = (35.0_f64 / 12.0 / 400.0).sqrt();
    assert!(
        (v[1] - 3.5).abs() <= 4.0 * se,
        "mean {} against 3.5, 4 SE = {}",
        v[1],
        4.0 * se
    );
    assert!(
        (v[2] - 400.0).abs() < 1e-9,
        "equal weights, so ESS is the particle count: {}",
        v[2]
    );
}

/// Conditioning everything away leaves nothing to normalize, and the message says
/// which strategy died on which step.
#[test]
fn particles_that_all_die_are_k0512() {
    let error = err("\
model impossible() -> Int {
    let k = sample(UniformInt(1, 4))
    condition(k > 10)
    k
}
let d = infer(SMC(50), impossible())
print(d.mean)
");
    assert_eq!(error.code, codes::ZERO_LIKELIHOOD);
    assert!(
        error.message.contains("SMC") && error.message.contains("50"),
        "{}",
        error.message
    );
}

/// The same seed reproduces the run; another seed moves the answer but not far.
#[test]
fn runs_are_reproducible_and_seed_dependent() {
    let src = format!(
        "{HMM}\
let d = infer(SMC(300), watch(calls))
print(d.prob(Imminent))
print(d.log_evidence)
"
    );
    let first = out_seeded(&src, 3);
    assert_eq!(first, out_seeded(&src, 3), "the same seed must replay");
    let other = out_seeded(&src, 4);
    assert_ne!(first, other, "another seed must give another run");
    let (a, b) = (numbers(&first), numbers(&other));
    assert!(
        (a[0] - b[0]).abs() < 0.05,
        "two runs of the same posterior: {} against {}",
        a[0],
        b[0]
    );
}

/// Resampling is not decoration: without it the weights collapse onto one
/// particle, and the answer becomes that particle's trajectory. This model makes
/// that happen — fifteen sharp observations of a two-state chain, whose 2¹⁵
/// trajectories `Enumerate` still walks exactly — so the test fails if resampling
/// is removed, if it forgets to reset the weights, or if it disturbs the evidence.
///
/// Mutation-verified, because the tests above were not enough: removing resampling
/// entirely and leaving the weights unreset both passed them, and both fail here.
#[test]
fn a_degenerate_filter_needs_its_resampling() {
    const SHARP: &str = "\
enum Coin { Heads, Tails }

model chain(state: Coin, seen: List<Bool>) -> Coin {
    observe(Bernoulli(match state { Heads => 0.97, Tails => 0.03 }), head(seen))
    let rest = tail(seen)
    if is_empty(rest) {
        state
    } else {
        chain(sample(Categorical(match state {
            Heads => [(Heads, 0.7), (Tails, 0.3)]
            Tails => [(Heads, 0.3), (Tails, 0.7)]
        })), rest)
    }
}
model run_chain(seen: List<Bool>) -> Coin {
    chain(sample(Categorical([(Heads, 0.5), (Tails, 0.5)])), seen)
}
let seen = [true, true, false, true, true, true, false, false, true, true, false, true, true, false, true]
";
    let exact = numbers(&out(&format!(
        "{SHARP}\
let d = infer(Enumerate, run_chain(seen))
print(d.prob(Heads))
print(d.log_evidence)
"
    )));
    let src = format!(
        "{SHARP}\
let d = infer(SMC(400), run_chain(seen))
print(d.prob(Heads))
print(d.log_evidence)
print(d.ess)
"
    );
    let runs: Vec<Vec<f64>> = (0..12u64)
        .map(|seed| numbers(&out_seeded(&src, seed)))
        .collect();

    let ps: Vec<f64> = runs.iter().map(|r| r[0]).collect();
    let (p, se) = mean_and_standard_error(&ps);
    assert!(
        (p - exact[0]).abs() <= 4.0 * se,
        "P(Heads): twelve runs average {p}, exact is {}, 4 SE = {}",
        exact[0],
        4.0 * se
    );

    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - exact[1]).exp()).collect();
    let (mean_ratio, ratio_se) = mean_and_standard_error(&ratios);
    assert!(
        (mean_ratio - 1.0).abs() <= 4.0 * ratio_se,
        "Z: ratio {mean_ratio}, 4 SE = {}",
        4.0 * ratio_se
    );

    // The surviving diversity is the observable trace of resampling: a filter that
    // never resampled would end these fifteen sharp steps with an ESS of a few
    // particles out of four hundred.
    let worst = runs.iter().map(|r| r[2]).fold(f64::INFINITY, f64::min);
    assert!(
        worst > 40.0,
        "the weakest of twelve runs kept ESS = {worst} out of 400 particles"
    );
}
```


- [ ] **Шаг 6: Тесты, которые больше не ждут стратегию**

**Edit:** `crates/kestrel-infer/tests/strategies.rs`

Заменить:

```rust
            "{strategy}: {}",
            error.message
        );
    }
}

/// `MH` приехал вместе с ядром исполнения; `SMC` — последняя стратегия, которой
/// ещё нет.
#[test]
fn smc_is_still_missing() {
    let src = "\
model m() -> Int {
    1
}
let d = infer(SMC(100), m())
print(1)
";
    let error = err(src);
    assert_eq!(error.code, codes::NO_STRATEGY);
    assert!(error.message.contains("SMC"), "{}", error.message);
}

/// The step limit is per execution and spans every stop the model makes, so a
/// model with many observations exhausts a small budget instead of resetting it
/// at each stop (§ 7.6).
#[test]
```

на:

```rust
            "{strategy}: {}",
            error.message
        );
    }
}

/// Every strategy the prelude names now runs. The code that meant "not
/// implemented" is retired with them, so what this checks is the opposite of what
/// it used to: no strategy refuses.
#[test]
fn every_strategy_runs() {
    for strategy in [
        "Forward(50)",
        "Enumerate",
        "Importance(50)",
        "MH(50, 5)",
        "SMC(50)",
    ] {
        let src = format!(
            "\
model m() -> Int {{
    let k = sample(UniformInt(1, 3))
    observe(Bernoulli(0.9), k > 1)
    k
}}
let d = infer({strategy}, m())
print(d.mean)
"
        );
        let mean = numbers(&out(&src))[0];
        assert!(
            (1.0..=3.0).contains(&mean),
            "{strategy}: mean {mean} is outside the support"
        );
    }
}

/// The step limit is per execution and spans every stop the model makes, so a
/// model with many observations exhausts a small budget instead of resetting it
/// at each stop (§ 7.6).
#[test]
```

**Edit:** `crates/kestrel-cli/tests/programs.rs`

Заменить:

```rust
        let core = String::from_utf8(dumped.stdout).expect("Core is UTF-8");
        assert!(core.starts_with("(fn map/2"), "{core}");
        assert!(core.contains("(main"), "{core}");
    }
}

/// The showcase in `examples/`: four of the five run now, and the one that asks
/// for `SMC` stops with K0511 until the next task.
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
    // `surveillance_hmm` asks for SMC, which lands in the next task.
    let awaiting_plan_5 = ["surveillance_hmm.ksr"];
    for path in examples {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
```

на:

```rust
        let core = String::from_utf8(dumped.stdout).expect("Core is UTF-8");
        assert!(core.starts_with("(fn map/2"), "{core}");
        assert!(core.contains("(main"), "{core}");
    }
}

/// The showcase in `examples/`: all five run and print an answer.
#[test]
fn every_example_runs() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut examples: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read examples")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "ksr"))
        .collect();
    examples.sort();
    assert_eq!(examples.len(), 5, "the showcase has five programs");
    // Every example runs now: the last strategy landed with this plan.
    for path in examples {
        let name = path
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .to_string();
```

**Edit:** `crates/kestrel-cli/tests/programs.rs`

Заменить:

```rust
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

на:

```rust
            Some(0),
            "{name}: {}",
            String::from_utf8_lossy(&dumped.stderr)
        );
        let run = kestrel(&["run", file]);
        let stderr = String::from_utf8(run.stderr).expect("diagnostics are UTF-8");
        assert_eq!(run.status.code(), Some(0), "{name}: {stderr}");
        assert!(
            !String::from_utf8_lossy(&run.stdout).is_empty(),
            "{name} printed nothing"
        );
    }
}
```


- [ ] **Шаг 7: Golden-программа с частицами вместо программы без стратегии**

**File:** `crates/kestrel-cli/tests/programs/particles.ksr`

```text
// SMC на скрытой цепи: результат печатается целиком, с log Z и ESS.
enum Weather { Dry, Rain }

model days(state: Weather, seen: List<Bool>) -> Weather {
    observe(Bernoulli(match state { Dry => 0.1, Rain => 0.8 }), head(seen))
    let rest = tail(seen)
    if is_empty(rest) {
        state
    } else {
        days(sample(Categorical(match state {
            Dry => [(Dry, 0.9), (Rain, 0.1)]
            Rain => [(Dry, 0.4), (Rain, 0.6)]
        })), rest)
    }
}

let d = infer(SMC(500), days(Dry, [true, true, false, true]))
print(d.prob(Rain))
print(d.log_evidence)
```

**File:** `crates/kestrel-cli/tests/programs/particles.expected`

```text
0.6120000000000001
-6.055226836258233
```

**Delete:**

```bash
git rm crates/kestrel-cli/tests/programs/missing_strategy.ksr
git rm crates/kestrel-cli/tests/programs/missing_strategy.expected
git rm crates/kestrel-cli/tests/programs/missing_strategy.expected-error
```


- [ ] **Шаг 8: Прогнать весь набор**

Выполнить: `cargo test`
Ожидается: PASS: все пять стратегий работают, вырожденный фильтр без ресэмплирования падает, `log Z` на модели без выборов точен до последнего бита, K0511 больше не встречается


- [ ] **Шаг 9: Внести поправку § 8**

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
`kestrel run` этот код не возникает). С планом 4 добавляются `K0506`–`K0512`:
некорректный параметр распределения или стратегии (включая `NaN`/`±∞`) и `NaN`
в `observe`/`factor` (§ 4.9), `Enumerate` на распределении без конечного
носителя, превышение лимита путей, превышение глубины вложенного `infer`,
неприменимый запрос к распределению, нереализованная стратегия и «все выполнения
имеют нулевое правдоподобие».

`observe` значения вне носителя — **не ошибка**: вес становится `-∞`, и
трасса/частица отбрасывается. Если **все** трассы/частицы получили вес `-∞`, `infer`
возвращает `RuntimeError` «апостериорное распределение не определено: все
выполнения имеют нулевое правдоподобие».
```

на:

```markdown
`kestrel run` этот код не возникает). С планом 4 добавляются `K0506`–`K0512`:
некорректный параметр распределения или стратегии (включая `NaN`/`±∞`) и `NaN`
в `observe`/`factor` (§ 4.9), `Enumerate` на распределении без конечного
носителя, превышение лимита путей, превышение глубины вложенного `infer`,
неприменимый запрос к распределению, нереализованная стратегия и «все выполнения
имеют нулевое правдоподобие».

С планом 5 **`K0511` уходит в резерв**: он означал «эта стратегия ещё не
реализована», а нереализованных не осталось. Номер не переиспользуется — коды уже
записаны в тестах, сообщениях и спецификациях. `K0508` при этом расширяет смысл до
«превышен бюджет материализации» и покрывает два разных предела: пути и носитель
`Enumerate` (лимит `--max-paths`, проверяет драйвер) и размер таблицы у
`table`/`samples` (фиксированные 10⁶, проверяет машина); сообщение называет, какой
именно превышен. `K0512` возникает в четырёх случаях — `Enumerate`, `Importance`,
инициализация `MH`, шаг `SMC` — и всегда называет стратегию и число.

`observe` значения вне носителя — **не ошибка**: вес становится `-∞`, и
трасса/частица отбрасывается. Если **все** трассы/частицы получили вес `-∞`, `infer`
возвращает `RuntimeError` «апостериорное распределение не определено: все
выполнения имеют нулевое правдоподобие».
```

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

```markdown
  ресэмплирование его не трогает.
- `log Ẑ` на модели с одним выбором и одним наблюдением, где распределение оценки
  известно аналитически (среднее `N` независимых правдоподобий): граница в 4 SE
  здесь — точная арифметика, а не догадка.
- Срабатывание ресэмплирования при `ESS < N/2` наблюдаемо, и `log Z` на этом шаге
  не меняется.
- HMM `surveillance_hmm.ksr` против `Enumerate` на той же программе: 3⁷ = 2187
  траекторий укладываются в лимит путей, поэтому точный ответ доступен дважды.

**Сэмплеры.** Доминирование огибающей исчерпывающим перебором по осмысленному
диапазону для сетки параметров (§ 6.3), суммарная масса огибающей в `[1, 2]`,
частоты против точной pmf, моменты, константность стоимости, граница 10⁸ как
```

на:

```markdown
  ресэмплирование его не трогает.
- `log Ẑ` на модели с одним выбором и одним наблюдением, где распределение оценки
  известно аналитически (среднее `N` независимых правдоподобий): граница в 4 SE
  здесь — точная арифметика, а не догадка.
- Срабатывание ресэмплирования при `ESS < N/2` наблюдаемо, и `log Z` на этом шаге
  не меняется.
- **Сама схема ресэмплирования.** Одна равномерная на всю операцию входит в
  отдельную функцию (`systematic_indices`), поэтому свойство проверяется **по
  смещению, а не по seed-ам, и исчерпывающе**: индекс точки — ступенчатая функция
  смещения, ступени стоят в `u = n·C_j − i`, и тест проходит все эти точки, обоих
  соседей каждой в `f64`, по точке внутри каждого промежутка и оба конца диапазона.
  Границы накапливаются той же арифметикой, что и сам обход, иначе ступень уехала
  бы на ulp от проверенной точки. Утверждение — `⌊n·w⌋ ≤ копий ≤ ⌈n·w⌉` без зазора,
  то есть ноль копий у нулевого веса и ровно `n·w` при целом `n·w`. Это определение
  систематической схемы; мультиномиальная и стратифицированная с тем же средним его
  нарушают, как и строгое сравнение вместо нестрогого, а ни один статистический тест
  их не отличает: мультиномиальная стоит 1.45× разброса, что восьми прогонам не под
  силу.
- HMM `surveillance_hmm.ksr` против `Enumerate` на той же программе: 3⁷ = 2187
  траекторий укладываются в лимит путей, поэтому точный ответ доступен дважды.

**Сэмплеры.** Доминирование огибающей исчерпывающим перебором по осмысленному
диапазону для сетки параметров (§ 6.3), суммарная масса огибающей в `[1, 2]`,
частоты против точной pmf, моменты, константность стоимости, граница 10⁸ как
```


- [ ] **Шаг 10: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates docs/superpowers/specs
git commit -m "feat(infer): SMC, and the retirement of K0511"
```


---

### Задача 5: Статистическая валидация, критерии и README

**Files:**
- Create: `crates/kestrel-infer/tests/statistical.rs`, `crates/kestrel-cli/tests/criteria.rs`
- Modify: `README.md`
- Modify: `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`, `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

**Interfaces:**
- Consumes: `num::{ks_statistic, ks_p_value, betainc, chain_ess}` (задача 1), `tests/common::with_inferred` (задача 3), все пять стратегий.
- Produces: ничего для кода — это последняя задача плана.

- [ ] **Шаг 1: Статистическая валидация § 10**

Четыре теста под `#[ignore]`: KS для MH против точной CDF `Beta(8, 4)` по одному состоянию из 400 независимых цепей, сопряжённые модели для всех сэмплирующих стратегий, несмещённость `Ẑ` у SMC на 50 seed с проверкой собственной чувствительности и HMM против forward-алгоритма. Каждый допуск посчитан из формулы, стоящей рядом.

**File:** `crates/kestrel-infer/tests/statistical.rs`

````rust
//! The statistical validation of § 10 of the main spec: the checks that look at a
//! whole distribution, or at an estimator's bias, rather than at one number.
//!
//! These are **ignored by default** and run in release:
//!
//! ```text
//! cargo test --release -- --ignored
//! ```
//!
//! They cost about five seconds in release today and will grow with the models
//! they check; the point of keeping them apart is that a suite which grows into
//! minutes stops being run. The fast contract tests in `mh.rs`, `smc.rs` and
//! `strategies.rs` are what the ordinary `cargo test` covers; these are the gate
//! before a merge. Every one of them is
//! deterministic — the seeds are fixed — so a failure is a defect, never weather.

mod common;

use common::{numbers, out_seeded, with_inferred};
use kestrel_machine::num::{betainc, ks_p_value, ks_statistic};
use kestrel_machine::value::Value;

/// `coin.ksr` of the showcase: a uniform prior on a coin's bias, ten flips with
/// seven heads. The posterior is `Beta(8, 4)` exactly.
const COIN: &str = "\
model coin(flips: List<Bool>) -> Float {
    let p = sample(Beta(1.0, 1.0))
    for f in flips {
        observe(Bernoulli(p), f)
    }
    p
}
let data = [true, true, false, true, true, false, true, true, true, false]
";

/// The strongest check this project can make of `MH`: not its mean, but its whole
/// distribution, against the exact posterior `Beta(8, 4)`.
///
/// § 10 asks for a Kolmogorov–Smirnov test with `p > 0.001`. The statistic is
/// computed against the exact CDF through `betainc`, and the p-value through the
/// Kolmogorov distribution — neither of which the sampler has any part in.
///
/// **The sample is one state from each of many independent chains**, not a thinned
/// single chain. The first version thinned by the chain's own reported ESS, and the
/// outside review caught the flaw: an ESS that is too *low* only wastes states, but
/// an ESS that is too *high* under-thins, leaves the sample correlated, and makes
/// the p-value meaningless — and this project's own estimator can overstate when it
/// hits its lag cap. Independent chains need no such estimate: their last states are
/// independent by construction, whatever the autocorrelation inside each chain.
///
/// The cost is `CHAINS · (BURN + 1)` proposals, which is why this test is one of the
/// ignored ones — 1.1 s in release.
///
/// Mutation-verified: making the chain accept every proposal, which turns it into a
/// sampler of the prior, gives `D = 0.391` and a p-value of `3·10⁻⁵⁴`.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn mh_matches_the_beta_posterior_by_kolmogorov_smirnov() {
    const CHAINS: u64 = 400;
    const BURN: usize = 600;

    let src = format!("{COIN}let d = infer(MH(1, {BURN}), coin(data))\nprint(d.mean)\n");
    let mut sample: Vec<f64> = (0..CHAINS)
        .map(|seed| {
            with_inferred(&src, seed, |dist| {
                let points = dist.samples().expect("a chain has its points");
                assert_eq!(points.len(), 1, "one state per chain");
                match points[0].0 {
                    Value::Float(x) => x,
                    ref other => panic!("the coin model returns a Float, got {other:?}"),
                }
            })
        })
        .collect();
    sample.sort_by(f64::total_cmp);

    let d = ks_statistic(&sample, |x| betainc(x, 8.0, 4.0));
    let p_value = ks_p_value(d, sample.len());
    assert!(
        p_value > 0.001,
        "D = {d} over {CHAINS} independent chains gives p = {p_value}"
    );
    // Reported so that a drift towards failure is visible before it fails.
    println!("KS over {CHAINS} independent chains: D = {d}, p = {p_value}");
}

/// `Ẑ` is unbiased, so the mean of many runs must be the truth — but `log Ẑ` is
/// biased downward by Jensen's inequality, so the comparison happens on the scale
/// of `Z`, exactly as § 10 prescribes.
///
/// The recipe is § 10's: fifty runs with seeds `0..49`, `r_k = exp(log Ẑ_k − log Z)`,
/// and `|mean(r) − 1| < 4·SE`. The number of particles was tuned on a **separate**
/// pilot set of seeds (`1000..1049`) until the standard error was small enough for
/// the test to notice a ten-per-cent bias, then fixed here.
///
/// The two assertions below fail for opposite reasons, and only one of them invites
/// a change of constants. If the **sensitivity** check fails, the test is too weak
/// to be trusted and the pilot must be rerun for a larger particle count. If the
/// **bias** check fails, the estimator is wrong, and raising the particle count
/// would only erase the evidence.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn smc_evidence_is_unbiased_on_the_scale_of_z() {
    // The two-state chain of `smc.rs`, long enough that resampling matters and
    // short enough that `Enumerate` still gives the exact evidence.
    const SHARP: &str = "\
enum Coin { Heads, Tails }

model chain(state: Coin, seen: List<Bool>) -> Coin {
    observe(Bernoulli(match state { Heads => 0.97, Tails => 0.03 }), head(seen))
    let rest = tail(seen)
    if is_empty(rest) {
        state
    } else {
        chain(sample(Categorical(match state {
            Heads => [(Heads, 0.7), (Tails, 0.3)]
            Tails => [(Heads, 0.3), (Tails, 0.7)]
        })), rest)
    }
}

model run_chain(seen: List<Bool>) -> Coin {
    chain(sample(Categorical([(Heads, 0.5), (Tails, 0.5)])), seen)
}
let seen = [true, true, false, true, true, true, false, false, true, true, false, true, true, false, true]
";
    // Tuned on the pilot set (seeds 1000..1049, disjoint from the 0..49 below) and
    // then fixed. The pilot measured, at `SE ≤ 0.8·δ/5.645 = 0.01417`:
    //
    //     N =   100: sd = 0.4770, SE = 0.06745
    //     N =   300: sd = 0.2725, SE = 0.03854
    //     N =  1000: sd = 0.1150, SE = 0.01627
    //     N =  3000: sd = 0.0748, SE = 0.01058   <- the smallest that qualifies
    //     N = 10000: sd = 0.0454, SE = 0.00641
    //
    // Not to be retuned when this test fails: a failure is a signal about the
    // estimator, and moving the yardstick would erase it.
    const PARTICLES: usize = 3000;
    const RUNS: u64 = 50;
    const SENSITIVITY: f64 = 0.1;

    let exact = numbers(&out_seeded(
        &format!("{SHARP}let d = infer(Enumerate, run_chain(seen))\nprint(d.log_evidence)\n"),
        0,
    ))[0];
    let src =
        format!("{SHARP}let d = infer(SMC({PARTICLES}), run_chain(seen))\nprint(d.log_evidence)\n");

    let ratios: Vec<f64> = (0..RUNS)
        .map(|seed| (numbers(&out_seeded(&src, seed))[0] - exact).exp())
        .collect();
    let n = ratios.len() as f64;
    let mean = ratios.iter().sum::<f64>() / n;
    let sd = (ratios.iter().map(|r| (r - mean) * (r - mean)).sum::<f64>() / (n - 1.0)).sqrt();
    let se = sd / n.sqrt();

    // § 10's sensitivity condition: with `SE ≤ δ/5.645` a bias of `δ` is caught
    // with probability 0.95. If this fails the test is not sensitive enough to be
    // trusted, which is a failure of the test rather than of the estimator — and
    // it must be said out loud rather than passed over.
    assert!(
        se <= SENSITIVITY / 5.645,
        "the test cannot detect a {SENSITIVITY} bias: SE = {se} over {RUNS} runs \
         (sd = {sd}). This is the sensitivity assertion, and it is the one place \
         where raising the particle count is the right answer: rerun the pilot on \
         seeds 1000..1049, take the smallest count that qualifies, and fix it here. \
         The bias assertion below must never be answered that way"
    );
    assert!(
        (mean - 1.0).abs() < 4.0 * se,
        "Ẑ is biased: fifty runs average a ratio of {mean} to the exact evidence, \
         four standard errors is {}",
        4.0 * se
    );
}

/// The HMM of the showcase against a forward algorithm written here, in Rust,
/// from the model's own numbers — an implementation that shares nothing with the
/// machine, the driver or the distributions.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn the_hidden_markov_model_matches_a_forward_algorithm() {
    // The model of `examples/surveillance_hmm.ksr`, transcribed as arrays.
    let transition = [
        [0.8, 0.2, 0.0], // Calm
        [0.1, 0.7, 0.2], // Planning
        [0.0, 0.3, 0.7], // Imminent
    ];
    let rates = [1.0, 4.0, 9.0];
    let prior = [0.9, 0.1, 0.0];
    let calls = [1u32, 0, 2, 5, 4, 8, 11];

    // Forward algorithm: α_t(s) = P(observations up to t, state t = s).
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let mut alpha: Vec<f64> = (0..3)
        .map(|s| prior[s] * poisson(rates[s], calls[0]))
        .collect();
    for day in &calls[1..] {
        let mut next = vec![0.0; 3];
        for (s, slot) in next.iter_mut().enumerate() {
            *slot = (0..3)
                .map(|prev| alpha[prev] * transition[prev][s])
                .sum::<f64>()
                * poisson(rates[s], *day);
        }
        alpha = next;
    }
    let evidence: f64 = alpha.iter().sum();
    let posterior_imminent = alpha[2] / evidence;

    // The same numbers, from the language.
    let src = "\
enum Threat { Calm, Planning, Imminent }

fn step(s: Threat) -> List<(Threat, Float)> {
    match s {
        Calm => [(Calm, 0.8), (Planning, 0.2)]
        Planning => [(Calm, 0.1), (Planning, 0.7), (Imminent, 0.2)]
        Imminent => [(Planning, 0.3), (Imminent, 0.7)]
    }
}

fn rate(s: Threat) -> Float {
    match s {
        Calm => 1.0
        Planning => 4.0
        Imminent => 9.0
    }
}

model track(state: Threat, days: List<Int>) -> Threat {
    observe(Poisson(rate(state)), head(days))
    let rest = tail(days)
    if is_empty(rest) {
        state
    } else {
        track(sample(Categorical(step(state))), rest)
    }
}

model watch(days: List<Int>) -> Threat {
    track(sample(Categorical([(Calm, 0.9), (Planning, 0.1)])), days)
}
let calls = [1, 0, 2, 5, 4, 8, 11]
";
    let exact = numbers(&out_seeded(
        &format!(
            "{src}let d = infer(Enumerate, watch(calls))\nprint(d.prob(Imminent))\nprint(d.log_evidence)\n"
        ),
        0,
    ));
    assert!(
        (exact[0] - posterior_imminent).abs() < 1e-12,
        "Enumerate says P(Imminent) = {}, the forward algorithm says {posterior_imminent}",
        exact[0]
    );
    assert!(
        (exact[1] - evidence.ln()).abs() < 1e-12,
        "Enumerate says log Z = {}, the forward algorithm says {}",
        exact[1],
        evidence.ln()
    );

    // And the filter, over fifty runs, on the scale where its estimator is
    // unbiased.
    let smc = format!(
        "{src}let d = infer(SMC(1000), watch(calls))\nprint(d.prob(Imminent))\nprint(d.log_evidence)\n"
    );
    let runs: Vec<Vec<f64>> = (0..50u64)
        .map(|seed| numbers(&out_seeded(&smc, seed)))
        .collect();
    let n = runs.len() as f64;
    let average = |i: usize| runs.iter().map(|r| r[i]).sum::<f64>() / n;
    let spread = |i: usize, m: f64| {
        (runs.iter().map(|r| (r[i] - m) * (r[i] - m)).sum::<f64>() / (n - 1.0)).sqrt() / n.sqrt()
    };
    let p = average(0);
    assert!(
        (p - posterior_imminent).abs() < 4.0 * spread(0, p),
        "SMC says P(Imminent) = {p}, the forward algorithm says {posterior_imminent}"
    );
    let ratios: Vec<f64> = runs.iter().map(|r| (r[1] - evidence.ln()).exp()).collect();
    let mean_ratio = ratios.iter().sum::<f64>() / n;
    let se = (ratios
        .iter()
        .map(|r| (r - mean_ratio) * (r - mean_ratio))
        .sum::<f64>()
        / (n - 1.0))
        .sqrt()
        / n.sqrt();
    assert!(
        (mean_ratio - 1.0).abs() < 4.0 * se,
        "SMC's evidence averages a ratio of {mean_ratio} to the forward algorithm's"
    );
}

/// The conjugate check of § 10 for the three sampling strategies: a Beta–Bernoulli
/// posterior whose mean is `8/12` exactly, and whose variance is known, so the
/// tolerance is `4·σ/√ESS` with both numbers coming from the mathematics rather
/// than from the run.
#[test]
#[ignore = "statistical validation; run with --release -- --ignored"]
fn every_sampling_strategy_matches_a_conjugate_posterior() {
    // Beta(8, 4): mean α/(α+β), variance αβ/((α+β)²(α+β+1)).
    let (alpha, beta) = (8.0_f64, 4.0_f64);
    let mean = alpha / (alpha + beta);
    let variance = alpha * beta / ((alpha + beta) * (alpha + beta) * (alpha + beta + 1.0));

    for strategy in ["Importance(20000)", "MH(20000, 2000)", "SMC(20000)"] {
        let src =
            format!("{COIN}let d = infer({strategy}, coin(data))\nprint(d.mean)\nprint(d.ess)\n");
        for seed in 0..5u64 {
            let v = numbers(&out_seeded(&src, seed));
            let (got, ess) = (v[0], v[1]);
            let tolerance = 4.0 * (variance / ess).sqrt();
            assert!(
                (got - mean).abs() <= tolerance,
                "{strategy}, seed {seed}: mean {got} against {mean}, \
                 four standard errors at the reported ESS {ess} is {tolerance}"
            );
        }
    }
}
````


- [ ] **Шаг 2: Пять критериев § 11**

По одному тесту на критерий, каждый — через бинарник, как его запускает человек. У критериев 3 и 5 ответ случаен, поэтому допуск двойной: среднее восьми прогонов против аналитического эталона и их разброс против измеренного снаружи. Ни одно из чисел не оценивается по тем прогонам, которые судят.

**File:** `crates/kestrel-cli/tests/criteria.rs`

```rust
//! The five criteria of § 11 of the main spec, one test each.
//!
//! Each criterion names an example and what it must show. The checks here run the
//! example as a user would — through the binary, from the file in `examples/` —
//! and assert the claim. Where a criterion asks for statistical agreement rather
//! than a number, the rigorous check lives in
//! `crates/kestrel-infer/tests/statistical.rs` and is named in the comment; what
//! is checked here is that the example still produces the quantity that test
//! judges.

use std::path::{Path, PathBuf};
use std::process::Command;

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn run(name: &str) -> Vec<String> {
    run_seeded(name, 0)
}

fn run_seeded(name: &str, seed: u64) -> Vec<String> {
    let binary = Path::new(env!("CARGO_BIN_EXE_kestrel"));
    let output = Command::new(binary)
        .args([
            "run",
            example(name).to_str().expect("utf-8 path"),
            "--seed",
            &seed.to_string(),
        ])
        .output()
        .expect("the binary runs");
    assert!(
        output.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("output is UTF-8")
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The probability a printed table gives a labelled value: its rows are
/// `  <значение>  <вероятность>  <полоса>`.
fn row(lines: &[String], label: &str) -> f64 {
    let line = lines
        .iter()
        .find(|l| l.trim_start().starts_with(label))
        .unwrap_or_else(|| panic!("no row for {label} in {lines:#?}"));
    number(
        line.split_whitespace()
            .nth(1)
            .unwrap_or_else(|| panic!("no probability in {line}")),
    )
}

fn number(line: &str) -> f64 {
    line.trim()
        .parse()
        .unwrap_or_else(|_| panic!("not a number: {line}"))
}

/// The sample standard deviation of a handful of runs, on seven degrees of
/// freedom for eight of them.
fn spread(values: &[f64]) -> f64 {
    let n = values.len() as f64;
    let mean = values.iter().sum::<f64>() / n;
    (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
}

/// Two runs of eight cannot have the same average and different noise without
/// showing it here: the sample spread must stay within twice the spread measured
/// offline. On seven degrees of freedom `s > 2σ` means `χ² > 28`, which happens
/// with probability 2.2·10⁻⁴ when the implementation is the one that was
/// measured; an implementation three times as noisy fails this 87% of the time.
/// The average alone cannot catch that case, which is why this assertion exists
/// beside it. The measured spread is itself an estimate on forty-nine degrees of
/// freedom — about a tenth of itself — and the factor of two leaves room for that.
///
/// What this catches, measured: running the hidden chain with a quarter of the
/// particles raises the spread of eight runs to 0.0035 against a bound of 0.0025,
/// and of `log Z` to 0.169 against 0.126 — both fail. What it does not catch: a
/// mild inflation, such as multinomial instead of systematic resampling, which
/// measured 1.45× the spread — far too little for eight runs to resolve. That
/// defect is caught where it is cheap to catch exactly, by the copy counts of
/// `smc::tests::every_offset_gives_each_particle_its_weight_in_copies`.
fn assert_spread_within(what: &str, values: &[f64], measured_sd: f64) {
    let got = spread(values);
    assert!(
        got <= 2.0 * measured_sd,
        "{what}: eight runs spread by {got}, twice the measured spread is {}",
        2.0 * measured_sd
    );
}

/// § 11.1 — `victim_or_perp.ksr`: `Enumerate` against the analytic answer.
///
/// Two suspects, a Poisson rate each, three observed call counts. The posterior
/// probability that the quiet one is the victim is computed here from the same
/// numbers, independently of the language.
#[test]
fn criterion_1_exact_inference_matches_analysis() {
    let printed = number(&run("victim_or_perp.ksr")[0]);
    // P(victim) ∝ 0.5 · Π Poisson(3)(c), P(perp) ∝ 0.5 · Π Poisson(8)(c), over the
    // counts the example observes.
    let counts = [6u32, 7, 9];
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let victim: f64 = 0.5 * counts.iter().map(|c| poisson(3.0, *c)).product::<f64>();
    let perp: f64 = 0.5 * counts.iter().map(|c| poisson(8.0, *c)).product::<f64>();
    let want = victim / (victim + perp);
    assert!(
        (printed - want).abs() < 1e-12,
        "the example prints {printed}, the analysis says {want}"
    );
}

/// § 11.2 — `coin.ksr`: `MH` and `Importance` against the Beta–Bernoulli
/// posterior, whose mean is exactly 8/12.
///
/// The statistical check is
/// `statistical.rs::every_sampling_strategy_matches_a_conjugate_posterior`, which
/// judges both strategies at four standard errors of their reported ESS, and
/// `mh_matches_the_beta_posterior_by_kolmogorov_smirnov`, which compares the whole
/// distribution. This asserts the example still prints two estimates of that mean.
#[test]
fn criterion_2_the_coin_reaches_its_conjugate_posterior() {
    let lines = run("coin.ksr");
    let (by_mh, by_importance) = (number(&lines[0]), number(&lines[1]));
    let want = 8.0 / 12.0;
    for (what, got) in [("MH", by_mh), ("Importance", by_importance)] {
        assert!(
            (got - want).abs() < 0.05,
            "{what} prints {got}, the posterior mean is {want}"
        );
    }
}

/// § 11.3 — `surveillance_hmm.ksr`: `SMC` gives the posterior of the last state
/// and the evidence, both matching a forward algorithm.
///
/// The reference is computed here, from the model's own numbers, by the same
/// recursion `statistical.rs` uses — so this criterion is checked, not merely
/// demonstrated. Eight runs are averaged; the tolerance comes from a spread
/// measured offline, not from those eight.
#[test]
fn criterion_3_the_hidden_chain_matches_a_forward_algorithm() {
    let transition = [[0.8, 0.2, 0.0], [0.1, 0.7, 0.2], [0.0, 0.3, 0.7]];
    let rates = [1.0, 4.0, 9.0];
    let prior = [0.9, 0.1, 0.0];
    let calls = [1u32, 0, 2, 5, 4, 8, 11];
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let mut alpha: Vec<f64> = (0..3)
        .map(|s| prior[s] * poisson(rates[s], calls[0]))
        .collect();
    for day in &calls[1..] {
        let mut next = vec![0.0; 3];
        for (s, slot) in next.iter_mut().enumerate() {
            *slot = (0..3)
                .map(|prev| alpha[prev] * transition[prev][s])
                .sum::<f64>()
                * poisson(rates[s], *day);
        }
        alpha = next;
    }
    let evidence: f64 = alpha.iter().sum();
    let want_imminent = alpha[2] / evidence;

    // Fixed tolerances, from a spread measured once over fifty seeds:
    // sd(P(Imminent)) = 0.00125 and sd(log Z) = 0.0629. Five standard errors of a
    // mean of eight runs — not estimated inside the test, for the same reason as in
    // criterion 5. The spread of the eight runs is then held against twice the
    // measured spread, so an implementation that is right on average but noisier
    // than the measured one does not pass unnoticed.
    const RUNS: usize = 8;
    const SD_IMMINENT: f64 = 0.00125;
    const SD_LOG_Z: f64 = 0.0629;
    let five_se = |sd: f64| 5.0 * sd / (RUNS as f64).sqrt();
    let runs: Vec<Vec<String>> = (0..RUNS as u64)
        .map(|seed| run_seeded("surveillance_hmm.ksr", seed))
        .collect();

    let imminent: Vec<f64> = runs.iter().map(|lines| row(lines, "Imminent")).collect();
    let average = imminent.iter().sum::<f64>() / RUNS as f64;
    assert!(
        (average - want_imminent).abs() <= five_se(SD_IMMINENT),
        "P(Imminent): eight runs average {average}, the forward algorithm says {want_imminent}"
    );
    assert_spread_within("P(Imminent)", &imminent, SD_IMMINENT);

    let log_z: Vec<f64> = runs
        .iter()
        .map(|lines| number(lines.last().expect("evidence")))
        .collect();
    let average = log_z.iter().sum::<f64>() / RUNS as f64;
    assert!(
        (average - evidence.ln()).abs() <= five_se(SD_LOG_Z),
        "log Z: eight runs average {average}, the forward algorithm says {}",
        evidence.ln()
    );
    assert_spread_within("log Z", &log_z, SD_LOG_Z);
}

/// § 11.4 — `if_then_else.ksr`: the probability that a plan succeeds, by forward
/// simulation — and that probability is analytic.
///
/// A plan succeeds with probability `base · 0.85^G` where `G ~ Poisson(3)`, and
/// `E[0.85^G] = exp(3·(0.85 − 1)) = exp(−0.45)`. So the answer for each plan is
/// `base · exp(−0.45)`, and the tolerance is four standard errors of 10 000
/// forward draws.
#[test]
fn criterion_4_forward_simulation_matches_the_analytic_probability() {
    let lines = run("if_then_else.ksr");
    let bases = [("Stairs", 0.6), ("Elevator", 0.4), ("Roof", 0.25)];
    assert_eq!(lines.len(), bases.len(), "one line per plan: {lines:#?}");
    for (line, (plan, base)) in lines.iter().zip(bases) {
        assert!(line.contains(plan), "expected {plan} in {line}");
        let got = number(
            line.rsplit_once(", ")
                .expect("a pair of plan and probability")
                .1
                .trim_end_matches(')'),
        );
        let want = base * (-0.45_f64).exp();
        let se = (want * (1.0 - want) / 10_000.0).sqrt();
        assert!(
            (got - want).abs() <= 4.0 * se,
            "{plan}: {got} against the analytic {want}, four standard errors is {}",
            4.0 * se
        );
    }
}

/// § 11.5 — `nested.ksr`: a model samples from a posterior computed inside it.
///
/// The inner posteriors are analytic — `P(victim | c) ∝ ½·Poisson(3)(c)` against
/// `½·Poisson(8)(c)` — and the outer answer counts victims among two independent
/// draws, so the whole distribution is known: `P(0) = (1−a)(1−b)`,
/// `P(1) = a(1−b) + b(1−a)`, `P(2) = ab`. That is what makes this a criterion
/// rather than a demonstration: if the nested inference were skipped or shared its
/// randomness between levels, these three numbers would move.
#[test]
fn criterion_5_nested_inference_matches_its_analytic_answer() {
    let poisson = |lambda: f64, k: u32| -> f64 {
        let k = f64::from(k);
        (k * lambda.ln() - lambda - (1..=k as u64).map(|i| (i as f64).ln()).sum::<f64>()).exp()
    };
    let victim_given = |c: u32| {
        let v = 0.5 * poisson(3.0, c);
        let p = 0.5 * poisson(8.0, c);
        v / (v + p)
    };
    let (a, b) = (victim_given(4), victim_given(9));
    let want = [(1.0 - a) * (1.0 - b), a * (1.0 - b) + b * (1.0 - a), a * b];

    // Fixed tolerances, from a spread measured once over fifty seeds: sd = 0.0060,
    // 0.0063 and 0.0017 for P(0), P(1) and P(2). Five standard errors of a mean of
    // eight runs — not estimated inside the test, because eight runs cannot
    // estimate their own spread well, and an implementation with a wide spread
    // would otherwise widen the very tolerance meant to catch it. The spread itself
    // is then checked against the same fixed numbers, since a mean can be right
    // while the noise around it is not.
    const RUNS: usize = 8;
    let sd = [0.0060, 0.0063, 0.0017];
    let runs: Vec<Vec<String>> = (0..RUNS as u64)
        .map(|seed| run_seeded("nested.ksr", seed))
        .collect();
    for (k, want) in want.iter().enumerate() {
        let values: Vec<f64> = runs
            .iter()
            .map(|lines| row(lines, &k.to_string()))
            .collect();
        let got: f64 = values.iter().sum::<f64>() / RUNS as f64;
        let tolerance = 5.0 * sd[k] / (RUNS as f64).sqrt();
        assert!(
            (got - want).abs() <= tolerance,
            "P({k}): eight runs average {got}, the analysis says {want}, \
             the tolerance is {tolerance}"
        );
        assert_spread_within(&format!("P({k})"), &values, sd[k]);
    }
}
```


- [ ] **Шаг 3: Прогнать обе команды**

Выполнить: `cargo test`
Ожидается: PASS: обычный набор, включая пять критериев

Выполнить: `cargo test --release -- --ignored`
Ожидается: PASS: 4 теста — валидация § 10 идёт около пяти секунд


- [ ] **Шаг 4: README: пять стратегий и обе команды**

**Edit:** `README.md`

Заменить:

````markdown
Язык назван в честь пустельги; задачи и примеры вдохновлены Машиной из сериала
«Person of Interest» — отсюда наблюдение, оценка угрозы и «жертва или
преступник» в примерах.

## Состояние

**v0.1 в работе.** Из пяти запланированных этапов выполнены четыре: программы
считают вероятности.

| Этап | Что даёт | Статус |
|---|---|---|
| 1 | синтаксис, разбор, диагностика | в `main` |
| 2 | типы (Хиндли–Милнер), эффекты `fn`/`model`, полнота образцов | в `main` |
| 3 | Core IR, CEK-машина, `kestrel run` | в `main` |
| 4 | распределения, запросы к ним, `Forward`, `Enumerate`, `Importance`, вложенный вывод | в `main` |
| 5 | `MH`, `SMC`, статистические тесты | план |

Сегодня работают десять встроенных распределений, девять запросов к результату
вывода (`prob`, `log_prob`, `mean`, `variance`, `quantile`, `table`, `samples`,
`log_evidence`, `ess`), печать распределения по § 7 и три стратегии —
`Forward(n)`, `Enumerate` (точный перебор) и `Importance(n)`, в том числе
**вложенный `infer`**: модель вправе строить и запрашивать распределение внутри
себя. `MH(n, burn)` и `SMC(n)` распознаются и честно отвечают **K0511** до
этапа 5; повторный запуск с тем же `--seed` даёт тот же ответ.

## Быстрый старт

Нужен Rust 1.85 или новее (edition 2024).

```bash
````

на:

````markdown
Язык назван в честь пустельги; задачи и примеры вдохновлены Машиной из сериала
«Person of Interest» — отсюда наблюдение, оценка угрозы и «жертва или
преступник» в примерах.

## Состояние

**v0.1 готова.** Все пять запланированных этапов выполнены.

| Этап | Что даёт | Статус |
|---|---|---|
| 1 | синтаксис, разбор, диагностика | в `main` |
| 2 | типы (Хиндли–Милнер), эффекты `fn`/`model`, полнота образцов | в `main` |
| 3 | Core IR, CEK-машина, `kestrel run` | в `main` |
| 4 | распределения, запросы к ним, `Forward`, `Enumerate`, `Importance`, вложенный вывод | в `main` |
| 5 | `MH`, `SMC`, статистические тесты | в `main` |

Работают десять встроенных распределений, девять запросов к результату вывода
(`prob`, `log_prob`, `mean`, `variance`, `quantile`, `table`, `samples`,
`log_evidence`, `ess`), печать распределения по § 7 и **все пять стратегий**:
`Forward(n)`, `Enumerate` (точный перебор), `Importance(n)`, `MH(n, burn)`
(single-site Metropolis–Hastings по трассам) и `SMC(n)` (фильтр частиц с
систематическим ресэмплированием). Работает и **вложенный `infer`**: модель
вправе строить и запрашивать распределение внутри себя. Повторный запуск с тем же
`--seed` даёт тот же ответ.

У результата `MH` запрос `.ess` возвращает эффективный размер выборки **цепи**,
оценённый по автокорреляции, а не число её точек: цепь из 20 000 состояний обычно
стоит нескольких тысяч независимых, и запрос говорит об этом прямо.

## Проверки

```bash
cargo test                        # обычный набор: контракты, ошибки, примеры — секунды
cargo test --release -- --ignored # статистическая валидация § 10 — тоже секунды
```

Второй набор — не украшение, а условие слияния: KS-тест `MH` против точного
`Beta(8, 4)`, несмещённость `Ẑ` у `SMC` на пятидесяти seed-ах с числом частиц,
подобранным на отдельном пилотном наборе, скрытая марковская цепь против
независимо написанного forward-алгоритма и сопряжённые модели для всех трёх
сэмплирующих стратегий. Все они детерминированы: seed-ы зафиксированы, поэтому
падение означает дефект, а не невезение.

## Быстрый старт

Нужен Rust 1.85 или новее (edition 2024).

```bash
````

**Edit:** `README.md`

Заменить:

````markdown
}

let data = [true, true, false, true, true, false, true, true, true, false]
print(infer(MH(20000, 2000), coin(data)).mean)
```

Стратегии: `Forward(n)`, `Enumerate`, `Importance(n)` работают; `MH(n, burn)` и
`SMC(n)` дают K0511 до этапа 5, поэтому пример выше пока отвечает именно так —
замените стратегию на `Importance(20000)`, и он посчитает.

Готовые примеры лежат в [`examples/`](examples): монетка (Beta–Bernoulli),
скрытая марковская цепь, выбор плана, «жертва или преступник», вложенный вывод.
Три из пяти запускаются сегодня; монетка просит `MH`, а марковская цепь — `SMC`,
и обе отвечают K0511 до этапа 5.

## Для каких задач

Kestrel рассчитан на модели, которые **проще описать программой, чем формулой
или графом**: с ветвлениями, рекурсией, дискретными структурами и переменным
числом случайных величин.
````

на:

````markdown
}

let data = [true, true, false, true, true, false, true, true, true, false]
print(infer(MH(20000, 2000), coin(data)).mean)
```

Стратегии: `Forward(n)` — прямая симуляция априорного, `Enumerate` — точный
перебор дискретного носителя, `Importance(n)` — взвешенная выборка с оценкой
`log Z`, `MH(n, burn)` — цепь Маркова по трассам, `SMC(n)` — фильтр частиц для
последовательных моделей, тоже с `log Z`.

Готовые примеры лежат в [`examples/`](examples): монетка (Beta–Bernoulli),
скрытая марковская цепь, выбор плана, «жертва или преступник», вложенный вывод.
Все пять считают.

## Для каких задач

Kestrel рассчитан на модели, которые **проще описать программой, чем формулой
или графом**: с ветвлениями, рекурсией, дискретными структурами и переменным
числом случайных величин.
````


- [ ] **Шаг 5: Внести поправку § 10**

Разделение набора и дисциплина допусков в трёх формах, которыми пользуется код.

**Edit:** `docs/superpowers/specs/2026-09-21-kestrel-core-v0.1-design.md`

Заменить:

```markdown
| Типы | корректные программы; набор обязательных отказов (типы, эффекты, полнота match) | снимки сообщений об ошибках |
| Core | перевод и раскрытие сахара | снимки `dump --stage core` |
| Машина | детерминированные программы; `Resume`, продолженный дважды, даёт независимые результаты; хвостовая рекурсия глубиной 10⁶ | unit-тесты |
| Распределения | `log_prob` против эталонных значений (посчитанных заранее, зашитых в тест), нормировка дискретных носителей | unit-тесты, допуск 1e-12 |
| Вывод | см. ниже | статистические тесты с фиксированным seed |
| Примеры | `examples/*.ksr` против `*.expected` | golden-тесты |

**Статистические тесты вывода** (детерминированы за счёт фиксированного seed):
- `Enumerate` против аналитического ответа, допуск 1e-12.
- `Importance`, `MH`, `SMC` на сопряжённых моделях (Beta–Bernoulli,
  Normal–Normal с известной дисперсией): |оценка среднего − истина| < 4·σ/√ESS.
- `log_evidence` у `Importance` и `SMC` против точного `log Z` (сопряжённая модель —
```

на:

````markdown
| Типы | корректные программы; набор обязательных отказов (типы, эффекты, полнота match) | снимки сообщений об ошибках |
| Core | перевод и раскрытие сахара | снимки `dump --stage core` |
| Машина | детерминированные программы; `Resume`, продолженный дважды, даёт независимые результаты; хвостовая рекурсия глубиной 10⁶ | unit-тесты |
| Распределения | `log_prob` против эталонных значений (посчитанных заранее, зашитых в тест), нормировка дискретных носителей | unit-тесты, допуск 1e-12 |
| Вывод | см. ниже | статистические тесты с фиксированным seed |
| Примеры | `examples/*.ksr` против `*.expected` | golden-тесты |

**Набор разделён на два.** Обычный `cargo test` — контрактные тесты: каждая
стратегия против точного ответа `Enumerate` или аналитики, ошибки, печать,
примеры. Он идёт секунды.

Допуск всегда берётся из источника, **независимого от прогонов, которые он судит**,
и никогда из числа, которое прогон сообщает о себе. Форма зависит от того, что
известно заранее:

- где известен ESS оценки — четыре стандартные ошибки при **заявленном** ESS;
- где ответ случаен, а эталон аналитический (критерии § 11.3 и § 11.5) — разброс
  измеряется **один раз и снаружи**, по пятидесяти seed, и в тест попадает
  константой; проверяются обе половины: среднее восьми прогонов в пределах
  `5·sd/√8` от эталона и их выборочный разброс не больше `2·sd`. Второе нужно
  потому, что реализация может быть верна в среднем и шумна по существу;
- где распределение оценки известно аналитически — граница считается из него.

Допуск, оценённый по тем же прогонам, которые он проверяет, дефект, раздувающий
разброс, раздул бы вместе с собой.
Полная статистическая валидация ниже помечена `#[ignore]` и запускается отдельно:

```bash
cargo test --release -- --ignored
```

Она является условием слияния и сегодня идёт около пяти секунд. Разделение сделано
не ради этой цифры, а ради обычного набора: набор, который идёт минуты, перестают
запускать, а проверка, которую не запускают, — не проверка. Обе команды записаны в
README.

**Статистические тесты вывода** (детерминированы за счёт фиксированного seed):
- `Enumerate` против аналитического ответа, допуск 1e-12.
- `Importance`, `MH`, `SMC` на сопряжённых моделях (Beta–Bernoulli,
  Normal–Normal с известной дисперсией): |оценка среднего − истина| < 4·σ/√ESS.
- `log_evidence` у `Importance` и `SMC` против точного `log Z` (сопряжённая модель —
````

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

```markdown
формула от весов. `.log_evidence` работает у `SMC` и `Importance`, даёт K0510 у
`MH`, `Forward` и встроенных. Остальные строки § 4.11 без изменений.

## 9. Тестирование

Решение: быстрые контрактные тесты идут в обычном наборе, полная валидация § 10 —
под `#[ignore]` и в release. Сегодня набор идёт 3.6 с; план 5 удерживает его в
пределах десятка секунд.

### 9.1 В обычном наборе

Допуски — четыре стандартные ошибки при **заявленном** ESS, не круглые числа.

**MH.**
- Апостериорное распределение на маленькой дискретной модели против точного
  ответа `Enumerate` (та же программа, две стратегии).
- Модель с **меняющейся структурой трассы**: ветка, в которой число выборов
  другое. Это тот случай, ради которого доказан инвариант § 7.1 п. 4.
```

на:

```markdown
формула от весов. `.log_evidence` работает у `SMC` и `Importance`, даёт K0510 у
`MH`, `Forward` и встроенных. Остальные строки § 4.11 без изменений.

## 9. Тестирование

Решение: быстрые контрактные тесты идут в обычном наборе, полная валидация § 10 —
под `#[ignore]` и в release. До плана 5 обычный набор шёл 3.6 с; на проверенном
дереве он идёт 8.4 с — в обещанных пределах десятка секунд, — а валидация 5.2 с в
release. Разделение сделано не ради сегодняшних цифр: тяжёлая половина будет расти,
и расти она должна отдельно от той, которую запускают на каждое изменение.

### 9.1 В обычном наборе

Допуски — не круглые числа, и форма зависит от того, что известно заранее (§ 10
основной спецификации): где оценка сообщает свой ESS — четыре стандартные ошибки
при **заявленном** ESS; где распределение оценки известно аналитически — граница из
него; где эталон аналитический, а ответ случаен (критерии § 11.3 и § 11.5) — разброс
измеряется снаружи, и проверяются и среднее, и разброс (§ 10 ниже).

**MH.**
- Апостериорное распределение на маленькой дискретной модели против точного
  ответа `Enumerate` (та же программа, две стратегии).
- Модель с **меняющейся структурой трассы**: ветка, в которой число выборов
  другое. Это тот случай, ради которого доказан инвариант § 7.1 п. 4.
```

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

```markdown

**Численное.** `betainc` и `Q(λ)` против эталонных таблиц (§ 7); ESS цепи против
аналитики AR(1) (§ 7.3).

### 9.2 Под `#[ignore]`, в release

- **KS-тест MH** на полной длине цепи против точной CDF апостериора
  `coin.ksr` — `Beta(8, 4)` через `betainc`. Критерий § 10: `p > 0.001`.
- **Несмещённость `Ẑ` у SMC** по рецепту § 10: `K = 50` запусков с seed `0..49`,
  `r_k = exp(log Ẑ_k − log Z)`, `SE = sd(r)/√K`, проверка `|mean(r) − 1| < 4·SE`;
  плюс проверка чувствительности `sd(r) ≤ 0.125` (мощность ≥ 95 % при `δ = 0.1`).
  Число частиц подбирается **на отдельном пилотном наборе** seed `1000..1049` по
  сетке `{100, 300, 1000, 3000, 10000}` до `SE ≤ 0.8·δ/5.645` и затем фиксируется
  в коде; проверка идёт только на `0..49`, и провал не лечится перенастройкой.
```

на:

```markdown

**Численное.** `betainc` и `Q(λ)` против эталонных таблиц (§ 7); ESS цепи против
аналитики AR(1) (§ 7.3).

### 9.2 Под `#[ignore]`, в release

- **KS-тест MH** против точной CDF апостериора `coin.ksr` — `Beta(8, 4)` через
  `betainc`, критерий § 10: `p > 0.001`. Выборка — **по одному состоянию из каждой
  из 400 независимых цепей**, а не прореженная одна цепь: KS предполагает
  независимость, а прореживание по оценке ESS её не гарантирует — завышенная
  оценка недопрореживает и делает p-значение недействительным (замечание внешнего
  ревью). Независимые цепи дают независимость по построению.
- **Несмещённость `Ẑ` у SMC** по рецепту § 10: `K = 50` запусков с seed `0..49`,
  `r_k = exp(log Ẑ_k − log Z)`, `SE = sd(r)/√K`, проверка `|mean(r) − 1| < 4·SE`;
  плюс проверка чувствительности `sd(r) ≤ 0.125` (мощность ≥ 95 % при `δ = 0.1`).
  Число частиц подбирается **на отдельном пилотном наборе** seed `1000..1049` по
  сетке `{100, 300, 1000, 3000, 10000}` до `SE ≤ 0.8·δ/5.645` и затем фиксируется
  в коде; проверка идёт только на `0..49`, и провал не лечится перенастройкой.
```

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

```markdown
Все пять критериев § 11 становятся тестами, по одному на критерий:

| # | Критерий | Чем проверяется |
|---|---|---|
| 1 | `victim_or_perp.ksr` — `Enumerate` против аналитики | уже есть (план 4) |
| 2 | `coin.ksr` — `MH` и `Importance` против апостериора `Beta(8, 4)`, среднее `2/3` | 4 SE при заявленном ESS; KS в тяжёлом наборе |
| 3 | `surveillance_hmm.ksr` — `SMC`: последнее состояние и `log_evidence` | против `Enumerate` (быстрый) и forward-алгоритма (тяжёлый) |
| 4 | `if_then_else.ksr` — `Forward` | уже есть (план 4) |
| 5 | `nested.ksr` — вложенный `infer` | уже есть (план 4) |

## 11. Поправки к основной спецификации

Внешнее ревью этого дизайна поймало то же, что финальное ревью плана 4: сказать
«вносятся тем же коммитом» и не внести — значит оставить авторитетный документ
противоречащим коду. Поэтому здесь два списка, и разница между ними существенна.
```

на:

```markdown
Все пять критериев § 11 становятся тестами, по одному на критерий:

| # | Критерий | Чем проверяется |
|---|---|---|
| 1 | `victim_or_perp.ksr` — `Enumerate` против аналитики | уже есть (план 4) |
| 2 | `coin.ksr` — `MH` и `Importance` против апостериора `Beta(8, 4)`, среднее `2/3` | 4 SE при заявленном ESS; KS в тяжёлом наборе |
| 3 | `surveillance_hmm.ksr` — `SMC`: последнее состояние и `log_evidence` | forward-алгоритм считается в самом тесте; восемь seed, допуск ниже |
| 4 | `if_then_else.ksr` — `Forward` | `base · exp(−0.45)` аналитически, 4 SE от 10 000 прогонов модели |
| 5 | `nested.ksr` — вложенный `infer` | три вероятности известны аналитически; восемь seed, допуск ниже |

**Допуск в критериях 3 и 5 — два фиксированных числа, а не одно.** Эталон
аналитический, но ответ случаен, поэтому у каждого критерия измеренный **один раз
и снаружи** разброс по пятидесяти seed: `sd(P(Imminent)) = 0.00125`,
`sd(log Z) = 0.0629`, у вложенного примера `0.0060`, `0.0063`, `0.0017`. Из него
получаются две проверки на восьми прогонах:

- **среднее** — в пределах `5·sd/√8` от эталона;
- **разброс** — выборочное `s` не больше `2·sd`. На семи степенях свободы это
  вероятность `2.2·10⁻⁴` для той реализации, которую измеряли, и провал в 87 %
  случаев для реализации втрое более шумной.

Проверка среднего одна пропустила бы реализацию, верную в среднем и шумную по
существу; проверка разброса одна — систематический сдвиг. Ни одно из чисел не
оценивается по тем восьми прогонам, которые судят: иначе дефект, раздувающий
разброс, раздувал бы и допуск, поставленный его ловить.

## 11. Поправки к основной спецификации

Внешнее ревью этого дизайна поймало то же, что финальное ревью плана 4: сказать
«вносятся тем же коммитом» и не внести — значит оставить авторитетный документ
противоречащим коду. Поэтому здесь два списка, и разница между ними существенна.
```

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

```markdown
**Уже внесено — вместе с этим дизайном.** В основную спецификацию добавлен § 1.2:
таблица «что изменит план 5», чтобы читатель, открывший § 4.9 или § 7.2 сегодня,
знал, что там будет. В дизайн плана 4 добавлен § 0: две его части (K0511 и
граница `2⁵³`) отменены планом 5. Ни одно утверждение о текущем коде при этом не
изменено — код ещё не написан.

**Вносится коммитами реализации,** каждое — вместе со своей задачей, и § 1.2
основной спецификации сокращается по мере их внесения:

| # | Где | Что | С какой задачей |
|---|---|---|---|
| 1 | § 4.9 | граница `Poisson`/`Binomial`: `2⁵³` → `10⁸`, с причиной (§ 6.4) | задача сэмплеров |
| 2 | § 4.9 | пороги сэмплирования и метод отбора | задача сэмплеров |
| 3 | § 7.2 | `Empirical` несёт необязательный готовый ESS; конструктор `Dist::chain` | задача MH |
```

на:

```markdown
**Уже внесено — вместе с этим дизайном.** В основную спецификацию добавлен § 1.2:
таблица «что изменит план 5», чтобы читатель, открывший § 4.9 или § 7.2 сегодня,
знал, что там будет. В дизайн плана 4 добавлен § 0: две его части (K0511 и
граница `2⁵³`) отменены планом 5. Ни одно утверждение о текущем коде при этом не
изменено — код ещё не написан.

**Внесено в проверенном дереве.** Все девять поправок ниже применены к основной
спецификации, и § 1.2 («что изменит план 5») из неё удалён — он был обещанием, а
обещания больше нет, есть текст. План реализации генерируется из этого дерева,
поэтому правки документов входят в него наравне с кодом, задача к задаче:

| # | Где | Что | С какой задачей |
|---|---|---|---|
| 1 | § 4.9 | граница `Poisson`/`Binomial`: `2⁵³` → `10⁸`, с причиной (§ 6.4) | задача сэмплеров |
| 2 | § 4.9 | пороги сэмплирования и метод отбора | задача сэмплеров |
| 3 | § 7.2 | `Empirical` несёт необязательный готовый ESS; конструктор `Dist::chain` | задача MH |
```

**Edit:** `docs/superpowers/specs/2026-09-25-kestrel-plan-5-mcmc-design.md`

Заменить:

```markdown
- **Стоимость запросов при больших параметрах** (§ 6.5) — исправлены три места,
  но проверять надо именно стоимость, а не только ответ: тесты измеряют число
  вычислений pmf у квантиля и утверждают, что оно растёт как `σ`, а не как λ.
- **Оценка ESS цепи** — статистика, а не истина: на короткой цепи она сама шумит.
  Поэтому тесты, где она задаёт допуск, идут при длине, на которой оценщик уже
  проверен против AR(1).
- **Стоимость тяжёлых тестов.** 50 запусков SMC с подобранным N могут идти
  минуты. Пилотный подбор фиксирует N в коде, поэтому время предсказуемо, а
  команда запуска отделена от обычного набора.
- **KS на дискретных данных был бы консервативен** — поэтому KS применяется
  только к непрерывной модели (`coin.ksr`), а дискретные модели сверяются с
  `Enumerate` точно.
- **Единый код K0512 на три разных случая** — риск невнятной диагностики. Снят
  форматом § 8: стратегия и число называются всегда, и число означает то, что
  сделала именно эта стратегия.
```

на:

```markdown
- **Стоимость запросов при больших параметрах** (§ 6.5) — исправлены три места,
  но проверять надо именно стоимость, а не только ответ: тесты измеряют число
  вычислений pmf у квантиля и утверждают, что оно растёт как `σ`, а не как λ.
- **Оценка ESS цепи** — статистика, а не истина: на короткой цепи она сама шумит.
  Поэтому тесты, где она задаёт допуск, идут при длине, на которой оценщик уже
  проверен против AR(1).
- **Стоимость тяжёлых тестов.** 50 запусков SMC с подобранным N — самая дорогая
  проверка набора; пилотный подбор фиксирует N в коде, поэтому время предсказуемо,
  а команда запуска отделена от обычного набора. На проверенном дереве вся
  валидация идёт 5.2 с в release: разделение оправдано не сегодняшней ценой, а
  тем, что при росте она не потянет за собой обычный набор.
- **KS на дискретных данных был бы консервативен** — поэтому KS применяется
  только к непрерывной модели (`coin.ksr`), а дискретные модели сверяются с
  `Enumerate` точно.
- **Единый код K0512 на три разных случая** — риск невнятной диагностики. Снят
  форматом § 8: стратегия и число называются всегда, и число означает то, что
  сделала именно эта стратегия.
```


- [ ] **Шаг 6: Проверки и коммит**

Перед коммитом все три проверки должны быть чистыми.

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
git add crates README.md docs/superpowers/specs
git commit -m "feat: the statistical validation of section 10, and the five criteria as tests"
```


## После плана 5

v0.1 закрыта. Что осталось за её пределами и записано в § 13 дизайна: обратные
функции `Beta`/`Gamma` (`quantile`) со своим контрактом точности; устойчивая
относительная pmf для `Poisson`/`Binomial`, которая сняла бы границу 10⁸;
формальная оценка погрешности `lgamma`, без которой доминирование огибающей
остаётся «с точностью до pmf»; и отложенное из планов 1–2 (сортировка диагностик
по спанам, подсказка K0106, прелюдия через `LazyLock` и прочее).
