//! Числа без `NaN` (stage 2 spec § 3, § 4.2).
//!
//! **Ожидания — из таблиц спецификации.** Каждая ячейка — выражение, значение которого
//! печатается, и то, что § 3.1 или § 4.2 требует от него: напечатанное число или код с
//! подстрокой сообщения. `K0514` — вычисление без допустимого числа, и сообщение
//! обязано назвать операцию и аргументы (§ 3.1 п. 2), поэтому подстрока — сама
//! операция в том виде, в каком её написала программа.
//!
//! **Знак нуля значим.** Ячейки сравнивают напечатанный текст, а печать сохраняет
//! `-0.0`, так что `min(-0.0, 0.0) = -0.0` и `min(0.0, -0.0) = 0.0` — разные ячейки.
//!
//! **Свойство § 6:** ни одна ячейка с успешным результатом не печатает `NaN`.

enum Expect {
    /// Программа печатает ровно это (без перевода строки).
    Prints(&'static str),
    /// Программа остановлена с этим кодом, сообщение содержит подстроку.
    Fails(&'static str, &'static str),
}

use Expect::{Fails, Prints};

/// Вычисление не дало допустимого числа (§ 3.5).
const UNDEFINED: &str = "K0514";
/// Переполнение `Int`, в том числе при переводе `Float` → `Int` (§ 3.1 п. 4).
const ARITHMETIC: &str = "K0501";

struct Cell {
    /// Операция или встроенная функция, которой принадлежит ячейка.
    op: &'static str,
    class: &'static str,
    /// Выражение, значение которого печатается.
    expr: &'static str,
    expect: Expect,
}

const fn c(op: &'static str, class: &'static str, expr: &'static str, expect: Expect) -> Cell {
    Cell {
        op,
        class,
        expr,
        expect,
    }
}

/// Бесконечности программа получает делением: литералов для них нет (§ 2).
const PRELUDE: &str = "let inf = 1.0 / 0.0\nlet empty: List<Float> = []\n";

const CELLS: &[Cell] = &[
    // --- арифметика: § 3.1 п. 1, § 4.2, § 6 ------------------------------------------
    c("/", "0 / 0", "0.0 / 0.0", Fails(UNDEFINED, "`0.0 / 0.0`")),
    c("/", "x / 0 — не ошибка", "1.0 / 0.0", Prints("inf")),
    c(
        "/",
        "x / -0 — знак по правилам",
        "1.0 / -0.0",
        Prints("-inf"),
    ),
    c("/", "-x / 0", "-1.0 / 0.0", Prints("-inf")),
    c(
        "-",
        "inf - inf",
        "inf - inf",
        Fails(UNDEFINED, "`inf - inf`"),
    ),
    c("-", "inf - конечное", "inf - 1.0e308", Prints("inf")),
    c(
        "+",
        "inf + -inf",
        "inf + -inf",
        Fails(UNDEFINED, "`inf + -inf`"),
    ),
    c("+", "inf + inf", "inf + inf", Prints("inf")),
    c("*", "0 * inf", "0.0 * inf", Fails(UNDEFINED, "`0.0 * inf`")),
    c("*", "-1 * inf", "-1.0 * inf", Prints("-inf")),
    c("%", "inf % 2", "inf % 2.0", Fails(UNDEFINED, "`inf % 2.0`")),
    c("%", "x % 0", "1.0 % 0.0", Fails(UNDEFINED, "`1.0 % 0.0`")),
    c("%", "обычный", "5.5 % 2.0", Prints("1.5")),
    c("%", "x % inf", "5.5 % inf", Prints("5.5")),
    // --- равенство: § 3.1 п. 5 -------------------------------------------------------
    c("==", "нули равны", "-0.0 == 0.0", Prints("true")),
    c("==", "inf рефлексивна", "inf == inf", Prints("true")),
    c("==", "-inf рефлексивна", "-inf == -inf", Prints("true")),
    c("==", "-0.0 печатается со знаком", "-0.0", Prints("-0.0")),
    // --- floor/round: § 3.1 п. 4 -----------------------------------------------------
    c("floor", "обычный", "floor(2.7)", Prints("2")),
    c(
        "floor",
        "отрицательная половина",
        "floor(-2.5)",
        Prints("-3"),
    ),
    c(
        "floor",
        "ровно -2^63",
        "floor(-9223372036854775808.0)",
        Prints("-9223372036854775808"),
    ),
    c(
        "floor",
        "9223372036854775807.0 — это 2^63",
        "floor(9223372036854775807.0)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "floor",
        "inf",
        "floor(inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "floor",
        "-inf",
        "floor(-inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "floor",
        "NaN не доходит до floor",
        "floor(0.0 / 0.0)",
        Fails(UNDEFINED, "`0.0 / 0.0`"),
    ),
    c("round", "половина вверх от нуля", "round(2.5)", Prints("3")),
    c(
        "round",
        "половина вниз от нуля",
        "round(-2.5)",
        Prints("-3"),
    ),
    c(
        "round",
        "чуть меньше половины",
        "round(0.49999999999999994)",
        Prints("0"),
    ),
    c("round", "-0.4 — к нулю", "round(-0.4)", Prints("0")),
    c(
        "round",
        "наибольшее f64 ниже 2^63",
        "round(9223372036854774784.0)",
        Prints("9223372036854774784"),
    ),
    c(
        "round",
        "2^63",
        "round(9223372036854775808.0)",
        Fails(ARITHMETIC, "`round"),
    ),
    c(
        "round",
        "ровно -2^63",
        "round(-9223372036854775808.0)",
        Prints("-9223372036854775808"),
    ),
    c(
        "round",
        "ближайшее f64 ниже -2^63",
        "round(-9223372036854777856.0)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "round",
        "inf",
        "round(inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    // --- min/max: при равенстве первый аргумент, § 4.2 -------------------------------
    c("min", "-0.0 первым", "min(-0.0, 0.0)", Prints("-0.0")),
    c("min", "0.0 первым", "min(0.0, -0.0)", Prints("0.0")),
    c("max", "-0.0 первым", "max(-0.0, 0.0)", Prints("-0.0")),
    c("max", "0.0 первым", "max(0.0, -0.0)", Prints("0.0")),
    c("min", "с -inf", "min(1.0, -inf)", Prints("-inf")),
    c("min", "с inf", "min(inf, 1.0)", Prints("1.0")),
    c("max", "с inf", "max(1.0, inf)", Prints("inf")),
    c("max", "с -inf", "max(-inf, 1.0)", Prints("1.0")),
    // --- abs, exp, log, sqrt: § 4.2 --------------------------------------------------
    c("abs", "-0.0", "abs(-0.0)", Prints("0.0")),
    c("abs", "-inf", "abs(-inf)", Prints("inf")),
    c("exp", "-inf", "exp(-inf)", Prints("0.0")),
    c("exp", "inf", "exp(inf)", Prints("inf")),
    c("exp", "переполнение", "exp(1000.0)", Prints("inf")),
    c("log", "0", "log(0.0)", Prints("-inf")),
    c("log", "-0.0", "log(-0.0)", Prints("-inf")),
    c("log", "inf", "log(inf)", Prints("inf")),
    c(
        "log",
        "отрицательное",
        "log(-1.0)",
        Fails(UNDEFINED, "`log` от отрицательного числа: -1.0"),
    ),
    c(
        "log",
        "-inf",
        "log(-inf)",
        Fails(UNDEFINED, "`log` от отрицательного числа: -inf"),
    ),
    c("sqrt", "-0.0", "sqrt(-0.0)", Prints("-0.0")),
    c("sqrt", "inf", "sqrt(inf)", Prints("inf")),
    c(
        "sqrt",
        "отрицательное",
        "sqrt(-1.0)",
        Fails(UNDEFINED, "`sqrt` от отрицательного числа: -1.0"),
    ),
    // --- pow: особые случаи libm::pow, кроме единственного NaN, § 4.2 ----------------
    c("pow", "x^0", "pow(5.0, 0.0)", Prints("1.0")),
    c("pow", "x^-0", "pow(5.0, -0.0)", Prints("1.0")),
    c("pow", "inf^0", "pow(inf, 0.0)", Prints("1.0")),
    c("pow", "-inf^-0", "pow(-inf, -0.0)", Prints("1.0")),
    c("pow", "1^inf", "pow(1.0, inf)", Prints("1.0")),
    c("pow", "1^-inf", "pow(1.0, -inf)", Prints("1.0")),
    c("pow", "1^y", "pow(1.0, 0.5)", Prints("1.0")),
    c("pow", "-1^inf", "pow(-1.0, inf)", Prints("1.0")),
    c("pow", "-1^-inf", "pow(-1.0, -inf)", Prints("1.0")),
    c(
        "pow",
        "0^нечётное отрицательное",
        "pow(0.0, -3.0)",
        Prints("inf"),
    ),
    c(
        "pow",
        "-0^нечётное отрицательное",
        "pow(-0.0, -3.0)",
        Prints("-inf"),
    ),
    c(
        "pow",
        "-0^чётное отрицательное",
        "pow(-0.0, -2.0)",
        Prints("inf"),
    ),
    c(
        "pow",
        "-0^нецелое отрицательное",
        "pow(-0.0, -0.5)",
        Prints("inf"),
    ),
    c("pow", "|x| > 1, ^inf", "pow(2.0, inf)", Prints("inf")),
    c("pow", "x < -1, ^inf", "pow(-2.0, inf)", Prints("inf")),
    c("pow", "|x| < 1, ^inf", "pow(0.5, inf)", Prints("0.0")),
    c("pow", "-1 < x < 0, ^inf", "pow(-0.5, inf)", Prints("0.0")),
    c("pow", "-inf^3", "pow(-inf, 3.0)", Prints("-inf")),
    c("pow", "-inf^2", "pow(-inf, 2.0)", Prints("inf")),
    c("pow", "-inf^-3", "pow(-inf, -3.0)", Prints("-0.0")),
    c("pow", "-2^3", "pow(-2.0, 3.0)", Prints("-8.0")),
    c(
        "pow",
        "отрицательное в нецелой степени",
        "pow(-8.0, 1.0 / 3.0)",
        Fails(UNDEFINED, "`pow(-8.0, 0.3333333333333333)`"),
    ),
    c(
        "pow",
        "отрицательное в степени ½",
        "pow(-8.0, 0.5)",
        Fails(UNDEFINED, "`pow(-8.0, 0.5)`"),
    ),
    // --- sum: слева направо, § 4.2 ---------------------------------------------------
    c(
        "sum",
        "inf и -inf",
        "sum([inf, -inf])",
        Fails(UNDEFINED, "`sum`"),
    ),
    c("sum", "inf и конечное", "sum([inf, 1.0])", Prints("inf")),
    c("sum", "обычный", "sum([1.0, 2.5])", Prints("3.5")),
    c("sum", "пустой — 0.0, не -0.0", "sum(empty)", Prints("0.0")),
    // --- статистики и таблицы: § 3.2, § 3.4 ------------------------------------------
    c(
        "mean",
        "Categorical с inf и -inf",
        "Categorical([(inf, 0.5), (-inf, 0.5)]).mean",
        Fails(
            UNDEFINED,
            "`mean` от `Categorical([(-inf, 0.5), (inf, 0.5)])`",
        ),
    ),
    c(
        "variance",
        "Categorical с inf и -inf",
        "Categorical([(inf, 0.5), (-inf, 0.5)]).variance",
        Fails(UNDEFINED, "`variance`"),
    ),
    c(
        "quantile",
        "Categorical с inf и -inf — квантиль есть",
        "Categorical([(inf, 0.5), (-inf, 0.5)]).quantile(0.5)",
        Prints("-inf"),
    ),
    c(
        "print",
        "Categorical с inf и -inf печатается — статистик в нём нет",
        "Categorical([(inf, 0.5), (-inf, 0.5)])",
        Prints("Categorical([(-inf, 0.5), (inf, 0.5)])"),
    ),
    // --- плотность при крайних параметрах: § 3.3 --------------------------------------
    c(
        "log_prob",
        "Beta(MAX, MAX) — inf - inf в формуле",
        "Beta(1.7976931348623157e308, 1.7976931348623157e308).log_prob(0.5)",
        Fails(
            UNDEFINED,
            "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5",
        ),
    ),
    c(
        "prob",
        "Gamma(MAX, MAX) — inf - inf в формуле",
        "Gamma(1.7976931348623157e308, 1.7976931348623157e308).prob(1.0)",
        Fails(
            UNDEFINED,
            "`Gamma(1.7976931348623157e308, 1.7976931348623157e308)` в 1.0",
        ),
    ),
    c(
        "table",
        "-0.0 и 0.0 — одна строка 0.0",
        "Categorical([(-0.0, 0.5), (0.0, 0.5)]).table",
        Prints("[(0.0, 1.0)]"),
    ),
    c(
        "print",
        "-0.0 и 0.0 в обратном порядке",
        "Categorical([(0.0, 0.5), (-0.0, 0.5)])",
        Prints("Categorical([(0.0, 1.0)])"),
    ),
    c(
        "prob",
        "по -0.0",
        "Categorical([(-0.0, 0.5), (0.0, 0.5)]).prob(-0.0)",
        Prints("1.0"),
    ),
    c(
        "log_prob",
        "по 0.0",
        "Categorical([(-0.0, 0.5), (0.0, 0.5)]).log_prob(0.0)",
        Prints("0.0"),
    ),
    c(
        "table",
        "-0.0 в кортеже",
        "Categorical([((-0.0, 1), 0.5), ((0.0, 1), 0.5)]).table",
        Prints("[((0.0, 1), 1.0)]"),
    ),
];

fn program(cell: &Cell) -> String {
    format!("{PRELUDE}print({})\n", cell.expr)
}

fn judge(expect: &Expect, got: &Result<String, (&'static str, String)>) -> Option<String> {
    match (expect, got) {
        (Prints(want), Ok(text)) if text == &format!("{want}\n") => None,
        (Prints(_), Ok(text)) => Some(format!("напечатано {text:?}")),
        (Prints(_), Err((code, message))) => Some(format!("отвергнуто: [{code}] {message}")),
        (Fails(code, _), Ok(text)) => Some(format!("напечатано {text:?}, ожидался {code}")),
        (Fails(code, needle), Err((got_code, message))) => {
            if got_code != code {
                Some(format!("код {got_code}, ожидался {code}: {message}"))
            } else if !message.contains(needle) {
                Some(format!("сообщение не называет {needle:?}: {message}"))
            } else {
                None
            }
        }
    }
}

#[test]
fn every_number_cell() {
    let mut wrong = Vec::new();
    for cell in CELLS {
        let got = crate::support::run(&program(cell));
        if let Some(what) = judge(&cell.expect, &got) {
            wrong.push(format!(
                "{} — {} — `{}`: {what}",
                cell.op, cell.class, cell.expr
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} из {} ячеек расходятся со спецификацией этапа 2:\n{}",
        wrong.len(),
        CELLS.len(),
        wrong.join("\n")
    );
}

/// § 6: ни одна ячейка с успешным результатом не печатает `NaN` — в том числе та, чьё
/// ожидание по ошибке записали бы как `NaN`.
#[test]
fn no_successful_cell_prints_nan() {
    for cell in CELLS {
        if let Prints(want) = cell.expect {
            assert!(!want.contains("NaN"), "{}: ожидание с NaN", cell.expr);
        }
        if let Ok(text) = crate::support::run(&program(cell)) {
            assert!(!text.contains("NaN"), "{}: напечатано {text:?}", cell.expr);
        }
    }
}

/// Пути § 3.2, где `NaN` рождался не в арифметике программы: в сэмплере, в сводке
/// результата `infer` при печати, и нули в таблице результата.
#[test]
fn samplers_summaries_and_inference_tables_have_no_nan() {
    // Модель, чьё выборочное распределение содержит и `inf`, и `-inf` среди больше чем
    // двадцати значений, — печать идёт сводкой, а сводка считает среднее.
    let wide = "model m() -> Float {\n    let x = sample(Normal(0.0, 1.0))\n    \
                if x > 1.5 { 1.0 / 0.0 } else { if x < -1.5 { -1.0 / 0.0 } else { x } }\n}\n\
                let d = infer(Importance(200), m())\n";
    let zeros = "model z() -> Float {\n    if sample(Bernoulli(0.5)) { -0.0 } else { 0.0 }\n}\n";
    let cases: Vec<(&str, String, Expect)> = vec![
        (
            "сэмплер Beta(5e-324, 5e-324)",
            "model m() -> Float {\n    sample(Beta(5e-324, 5e-324))\n}\n\
             print(infer(Forward(1), m()).samples)\n"
                .to_string(),
            Fails(
                UNDEFINED,
                "`Beta(5e-324, 5e-324)`: сэмплирование дало неопределённое значение",
            ),
        ),
        (
            "сэмплер Beta под Importance",
            "model m() -> Float {\n    sample(Beta(5e-324, 5e-324))\n}\n\
             print(infer(Importance(3), m()).mean)\n"
                .to_string(),
            Fails(UNDEFINED, "`Beta(5e-324, 5e-324)`"),
        ),
        (
            "печать сводки с inf и -inf",
            format!("{wide}print(d)\n"),
            Fails(UNDEFINED, "`mean` от выборочного распределения"),
        ),
        (
            "to_string сводки с inf и -inf",
            format!("{wide}let s = to_string(d)\nprint(1)\n"),
            Fails(UNDEFINED, "`mean`"),
        ),
        (
            "mean выборочного с inf и -inf",
            format!("{wide}print(d.mean)\n"),
            Fails(UNDEFINED, "`mean` от выборочного распределения"),
        ),
        (
            "Enumerate сливает нули в строку 0.0",
            format!("{zeros}print(infer(Enumerate, z()))\n"),
            Prints(
                "точное распределение: 1 значений, log Z = 0.0000\n  0.0  1.0000  ████████████████████",
            ),
        ),
        (
            "table результата Importance сливает нули",
            format!("{zeros}print(len(infer(Importance(50), z()).table))\n"),
            Prints("1"),
        ),
        (
            "prob результата Enumerate по -0.0",
            format!("{zeros}print(infer(Enumerate, z()).prob(-0.0))\n"),
            Prints("1.0"),
        ),
    ];
    let mut wrong = Vec::new();
    for (class, src, expect) in &cases {
        let got = crate::support::run(src);
        if let Some(what) = judge(expect, &got) {
            wrong.push(format!("{class}: {what}"));
        }
        if let Ok(text) = &got {
            assert!(!text.contains("NaN"), "{class}: напечатано {text:?}");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Внутренние числа машины и стратегий (§ 3.3): `NaN`, возникший не в значении
/// программы, — `K0514` там, где он возник, а не другой диагноз. `observe` на
/// `Beta(MAX, MAX)` раньше давал вес `NaN`, который `logsumexp` читал как `-inf`, и
/// `Importance(1)` отвечал «нулевое правдоподобие» (`K0512`); `ESS` цепочки `MH` над
/// `inf` был `NaN`.
///
/// Нормировка весов, `log Z`, вероятность принятия `MH` и перевыборка `SMC` из программы
/// `NaN` не получают: веса складываются из плотностей, а плотности `inf` ни одно
/// распределение не возвращает. Их охраны проверены тестами уровня Rust в `num.rs`,
/// `dist.rs`, `mh.rs` и `smc.rs` (§ 3.6).
#[test]
fn internal_numbers_are_undefined_where_they_arise() {
    let observed = |strategy: &str| {
        format!(
            "model m() -> Float {{\n    \
             observe(Beta(1.7976931348623157e308, 1.7976931348623157e308), 0.5)\n    \
             1.0\n}}\n\
             print(infer({strategy}, m()).mean)\n"
        )
    };
    let beta = "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5";
    let mut cases: Vec<(String, String, Expect)> =
        ["Importance(1)", "Enumerate", "SMC(3)", "MH(3, 0)"]
            .iter()
            .map(|s| {
                (
                    format!("observe на Beta(MAX, MAX) под {s}"),
                    observed(s),
                    Fails(UNDEFINED, beta),
                )
            })
            .collect();
    cases.extend([
        (
            "Forward не считает плотность наблюдения и не падает на ней".to_string(),
            observed("Forward(1)"),
            Prints("1.0"),
        ),
        (
            "ESS цепочки MH над константой inf".to_string(),
            "model m() -> Float {\n    1.0 / 0.0\n}\nprint(infer(MH(20, 0), m()).ess)\n"
                .to_string(),
            Fails(UNDEFINED, "ESS цепочки `MH` не определено"),
        ),
        (
            "ESS цепочки MH, где inf встречается не всегда".to_string(),
            "model m() -> Float {\n    if sample(Bernoulli(0.5)) { 1.0 / 0.0 } else { 1.0 }\n}\n\
             print(infer(MH(50, 0), m()).ess)\n"
                .to_string(),
            Fails(UNDEFINED, "ESS цепочки `MH` не определено"),
        ),
    ]);
    let mut wrong = Vec::new();
    for (class, src, expect) in &cases {
        let got = crate::support::run(src);
        if let Some(what) = judge(expect, &got) {
            wrong.push(format!("{class}: {what}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
