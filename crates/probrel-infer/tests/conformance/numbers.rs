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
//!
//! **Полнота (§ 6).** `every_numeric_builtin_has_cells` требует ячейки для каждой
//! числовой функции prelude — и перечисленной в `NUMERIC`, и любой новой функции с
//! `Float` или ограничением `Num` в сигнатуре, которую в `NUMERIC` забыли внести.

use probrel_types::prelude::{BuiltinKind, builtins};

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
        "mean",
        "Categorical: inf с нулевым весом не участвует",
        "Categorical([(inf, 0.0), (1.0, 1.0)]).mean",
        Prints("1.0"),
    ),
    c(
        "variance",
        "Categorical: -inf с нулевым весом не участвует",
        "Categorical([(-inf, 0.0), (1.0, 1.0)]).variance",
        Prints("0.0"),
    ),
    c(
        "mean",
        "Categorical: inf с положительным весом решает среднее",
        "Categorical([(inf, 0.25), (1.0, 0.75)]).mean",
        Prints("inf"),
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
    // --- to_float: § 4 ---------------------------------------------------------------
    c("to_float", "0", "to_float(0)", Prints("0.0")),
    c(
        "to_float",
        "i64::MAX округляется до 2^63",
        "to_float(9223372036854775807)",
        Prints("9.223372036854776e18"),
    ),
    c(
        "to_float",
        "i64::MIN",
        "to_float(-9223372036854775807 - 1)",
        Prints("-9.223372036854776e18"),
    ),
    // --- ceil/trunc: § 4.1, § 3.1 п. 4 -----------------------------------------------
    c("ceil", "обычный", "ceil(2.1)", Prints("3")),
    c("ceil", "отрицательная половина", "ceil(-2.5)", Prints("-2")),
    c("ceil", "-0.5 — к нулю", "ceil(-0.5)", Prints("0")),
    c("ceil", "0", "ceil(0.0)", Prints("0")),
    c("ceil", "-0.0", "ceil(-0.0)", Prints("0")),
    c(
        "ceil",
        "ровно -2^63",
        "ceil(-9223372036854775808.0)",
        Prints("-9223372036854775808"),
    ),
    c(
        "ceil",
        "наибольшее f64 ниже 2^63",
        "ceil(9223372036854774784.0)",
        Prints("9223372036854774784"),
    ),
    c(
        "ceil",
        "9223372036854775807.0 — это 2^63",
        "ceil(9223372036854775807.0)",
        Fails(ARITHMETIC, "`ceil(9.223372036854776e18)`"),
    ),
    c(
        "ceil",
        "inf",
        "ceil(inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "ceil",
        "-inf",
        "ceil(-inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c("trunc", "к нулю сверху", "trunc(2.7)", Prints("2")),
    c("trunc", "к нулю снизу", "trunc(-2.7)", Prints("-2")),
    c("trunc", "0", "trunc(0.0)", Prints("0")),
    c("trunc", "-0.0", "trunc(-0.0)", Prints("0")),
    c(
        "trunc",
        "ровно -2^63",
        "trunc(-9223372036854775808.0)",
        Prints("-9223372036854775808"),
    ),
    c(
        "trunc",
        "ближайшее f64 ниже -2^63",
        "trunc(-9223372036854777856.0)",
        Fails(ARITHMETIC, "`trunc(-9.223372036854778e18)`"),
    ),
    c(
        "trunc",
        "9223372036854775807.0 — это 2^63",
        "trunc(9223372036854775807.0)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "trunc",
        "inf",
        "trunc(inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    c(
        "trunc",
        "-inf",
        "trunc(-inf)",
        Fails(ARITHMETIC, "переполнение Int"),
    ),
    // --- clamp: § 4.1, lo > hi — K0514 и для Int, и для Float (§ 3.5) -----------------
    c("clamp", "Int выше hi", "clamp(5, 0, 3)", Prints("3")),
    c("clamp", "Int ниже lo", "clamp(-1, 0, 3)", Prints("0")),
    c("clamp", "Int внутри", "clamp(2, 0, 3)", Prints("2")),
    c("clamp", "Int lo = hi", "clamp(7, 3, 3)", Prints("3")),
    c(
        "clamp",
        "Int на границах Int",
        "clamp(9223372036854775807, -9223372036854775807 - 1, 0)",
        Prints("0"),
    ),
    c(
        "clamp",
        "Int lo > hi",
        "clamp(1, 3, 0)",
        Fails(UNDEFINED, "`clamp(1, 3, 0)`"),
    ),
    c(
        "clamp",
        "Float внутри",
        "clamp(0.5, 0.0, 1.0)",
        Prints("0.5"),
    ),
    c(
        "clamp",
        "Float выше hi",
        "clamp(2.0, 0.0, 1.0)",
        Prints("1.0"),
    ),
    c(
        "clamp",
        "-0.0 внутри — сам x",
        "clamp(-0.0, 0.0, 1.0)",
        Prints("-0.0"),
    ),
    c(
        "clamp",
        "0.0 при lo = -0.0 — сам x",
        "clamp(0.0, -0.0, 1.0)",
        Prints("0.0"),
    ),
    c(
        "clamp",
        "0.0 при hi = -0.0 — сам x",
        "clamp(0.0, -1.0, -0.0)",
        Prints("0.0"),
    ),
    c(
        "clamp",
        "hi = -0.0 ниже lo = 0.0 — нули равны, не ошибка",
        "clamp(1.0, 0.0, -0.0)",
        Prints("-0.0"),
    ),
    c(
        "clamp",
        "inf и конечная hi",
        "clamp(inf, 0.0, 1.0)",
        Prints("1.0"),
    ),
    c(
        "clamp",
        "бесконечные границы",
        "clamp(2.0, -inf, inf)",
        Prints("2.0"),
    ),
    c(
        "clamp",
        "-inf на границе -inf",
        "clamp(-inf, -inf, 0.0)",
        Prints("-inf"),
    ),
    c(
        "clamp",
        "Float lo > hi",
        "clamp(0.5, 1.0, 0.0)",
        Fails(UNDEFINED, "`clamp(0.5, 1.0, 0.0)`"),
    ),
    c(
        "clamp",
        "inf > -inf",
        "clamp(0.0, inf, -inf)",
        Fails(UNDEFINED, "`clamp(0.0, inf, -inf)`"),
    ),
    c(
        "clamp",
        "не число — ошибка типа",
        "clamp(\"a\", \"b\", \"c\")",
        Fails("K0205", "не числовой"),
    ),
    // --- log1p, expm1: § 4.1 ---------------------------------------------------------
    c("log1p", "-1", "log1p(-1.0)", Prints("-inf")),
    c("log1p", "0", "log1p(0.0)", Prints("0.0")),
    c("log1p", "-0.0", "log1p(-0.0)", Prints("-0.0")),
    c("log1p", "inf", "log1p(inf)", Prints("inf")),
    c(
        "log1p",
        "меньше -1",
        "log1p(-2.0)",
        Fails(UNDEFINED, "`log1p` от числа меньше -1: -2.0"),
    ),
    c(
        "log1p",
        "-inf",
        "log1p(-inf)",
        Fails(UNDEFINED, "`log1p` от числа меньше -1: -inf"),
    ),
    c("expm1", "-inf", "expm1(-inf)", Prints("-1.0")),
    c("expm1", "0", "expm1(0.0)", Prints("0.0")),
    c("expm1", "-0.0", "expm1(-0.0)", Prints("-0.0")),
    c("expm1", "inf", "expm1(inf)", Prints("inf")),
    c("expm1", "переполнение", "expm1(1000.0)", Prints("inf")),
    // --- log2, log10: как log, § 4.1 -------------------------------------------------
    c("log2", "0", "log2(0.0)", Prints("-inf")),
    c("log2", "-0.0", "log2(-0.0)", Prints("-inf")),
    c("log2", "inf", "log2(inf)", Prints("inf")),
    c("log2", "степень двойки", "log2(8.0)", Prints("3.0")),
    c(
        "log2",
        "отрицательное",
        "log2(-1.0)",
        Fails(UNDEFINED, "`log2` от отрицательного числа: -1.0"),
    ),
    c(
        "log2",
        "-inf",
        "log2(-inf)",
        Fails(UNDEFINED, "`log2` от отрицательного числа: -inf"),
    ),
    c("log10", "0", "log10(0.0)", Prints("-inf")),
    c("log10", "-0.0", "log10(-0.0)", Prints("-inf")),
    c("log10", "inf", "log10(inf)", Prints("inf")),
    c("log10", "степень десяти", "log10(1000.0)", Prints("3.0")),
    c(
        "log10",
        "отрицательное",
        "log10(-1.0)",
        Fails(UNDEFINED, "`log10` от отрицательного числа: -1.0"),
    ),
    c(
        "log10",
        "-inf",
        "log10(-inf)",
        Fails(UNDEFINED, "`log10` от отрицательного числа: -inf"),
    ),
    // --- sigmoid, logit: § 4.1 -------------------------------------------------------
    c("sigmoid", "0", "sigmoid(0.0)", Prints("0.5")),
    c("sigmoid", "-0.0", "sigmoid(-0.0)", Prints("0.5")),
    c("sigmoid", "inf", "sigmoid(inf)", Prints("1.0")),
    c("sigmoid", "-inf", "sigmoid(-inf)", Prints("0.0")),
    c(
        "sigmoid",
        "большое положительное — без переполнения exp",
        "sigmoid(1000.0)",
        Prints("1.0"),
    ),
    c(
        "sigmoid",
        "большое отрицательное — без переполнения exp",
        "sigmoid(-1000.0)",
        Prints("0.0"),
    ),
    c(
        "sigmoid",
        "отрицательная ветвь точна в хвосте",
        "sigmoid(-40.0)",
        Prints("4.248354255291589e-18"),
    ),
    c("logit", "0", "logit(0.0)", Prints("-inf")),
    c("logit", "-0.0", "logit(-0.0)", Prints("-inf")),
    c("logit", "1", "logit(1.0)", Prints("inf")),
    c("logit", "½", "logit(0.5)", Prints("0.0")),
    c(
        "logit",
        "больше 1",
        "logit(1.5)",
        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: 1.5"),
    ),
    c(
        "logit",
        "меньше 0",
        "logit(-0.1)",
        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: -0.1"),
    ),
    c(
        "logit",
        "inf",
        "logit(inf)",
        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: inf"),
    ),
    c(
        "logit",
        "-inf",
        "logit(-inf)",
        Fails(UNDEFINED, "`logit` от числа вне [0, 1]: -inf"),
    ),
    // --- logsumexp: § 4.1 ------------------------------------------------------------
    c(
        "logsumexp",
        "пустой список",
        "logsumexp(empty)",
        Prints("-inf"),
    ),
    c(
        "logsumexp",
        "все -inf",
        "logsumexp([-inf, -inf])",
        Prints("-inf"),
    ),
    c(
        "logsumexp",
        "inf среди конечных",
        "logsumexp([0.0, inf])",
        Prints("inf"),
    ),
    c(
        "logsumexp",
        "inf и -inf",
        "logsumexp([-inf, inf])",
        Prints("inf"),
    ),
    c(
        "logsumexp",
        "два нуля — ln 2",
        "logsumexp([0.0, 0.0])",
        Prints("0.6931471805599453"),
    ),
    c(
        "logsumexp",
        "без переполнения",
        "logsumexp([1000.0, 1000.0])",
        Prints("1000.6931471805599"),
    ),
    c(
        "logsumexp",
        "-inf не вносит вклада",
        "logsumexp([-inf, 1.5])",
        Prints("1.5"),
    ),
    // --- lgamma: § 4.1 ---------------------------------------------------------------
    c("lgamma", "0 — полюс", "lgamma(0.0)", Prints("inf")),
    c("lgamma", "-0.0 — полюс", "lgamma(-0.0)", Prints("inf")),
    c("lgamma", "inf", "lgamma(inf)", Prints("inf")),
    c("lgamma", "Γ(1) = 1", "lgamma(1.0)", Prints("0.0")),
    c("lgamma", "Γ(2) = 1", "lgamma(2.0)", Prints("0.0")),
    // Ланцош (g = 7), которым пользуются распределения (§ 4.1): точные значения —
    // 0.5723649429247001 и 12.801827480081469, приближение отстоит от них на несколько ulp.
    c(
        "lgamma",
        "Γ(½) = √π",
        "lgamma(0.5)",
        Prints("0.5723649429246995"),
    ),
    c(
        "lgamma",
        "ln 9!",
        "lgamma(10.0)",
        Prints("12.801827480081474"),
    ),
    c(
        "lgamma",
        "наименьшее субнормальное — около -ln x, не inf",
        "lgamma(5e-324)",
        Prints("744.4400719213812"),
    ),
    c(
        "lgamma",
        "1e-300 — около -ln x, не inf",
        "lgamma(1e-300)",
        Prints("690.7755278982137"),
    ),
    c(
        "lgamma",
        "отрицательное",
        "lgamma(-1.0)",
        Fails(UNDEFINED, "`lgamma` от отрицательного числа: -1.0"),
    ),
    c(
        "lgamma",
        "отрицательное нецелое",
        "lgamma(-0.5)",
        Fails(UNDEFINED, "`lgamma` от отрицательного числа: -0.5"),
    ),
    c(
        "lgamma",
        "-inf",
        "lgamma(-inf)",
        Fails(UNDEFINED, "`lgamma` от отрицательного числа: -inf"),
    ),
    // --- div_floor, mod_floor: § 4.1, ошибки — K0501, как у / и % -------------------
    c(
        "div_floor",
        "вниз, не к нулю",
        "div_floor(-5, 2)",
        Prints("-3"),
    ),
    c("div_floor", "положительные", "div_floor(5, 2)", Prints("2")),
    c(
        "div_floor",
        "отрицательный делитель",
        "div_floor(5, -2)",
        Prints("-3"),
    ),
    c(
        "div_floor",
        "оба отрицательные",
        "div_floor(-5, -2)",
        Prints("2"),
    ),
    c("div_floor", "нацело", "div_floor(-6, 2)", Prints("-3")),
    c("div_floor", "0", "div_floor(0, -3)", Prints("0")),
    c(
        "div_floor",
        "i64::MIN / 1",
        "div_floor(-9223372036854775807 - 1, 1)",
        Prints("-9223372036854775808"),
    ),
    c(
        "div_floor",
        "i64::MIN / 2 нацело",
        "div_floor(-9223372036854775807 - 1, 2)",
        Prints("-4611686018427387904"),
    ),
    c(
        "div_floor",
        "делитель 0",
        "div_floor(5, 0)",
        Fails(ARITHMETIC, "`div_floor(5, 0)`: деление на ноль"),
    ),
    c(
        "div_floor",
        "i64::MIN / -1",
        "div_floor(-9223372036854775807 - 1, -1)",
        Fails(
            ARITHMETIC,
            "переполнение Int: `div_floor(-9223372036854775808, -1)`",
        ),
    ),
    c(
        "mod_floor",
        "знак делителя +",
        "mod_floor(-5, 3)",
        Prints("1"),
    ),
    c(
        "mod_floor",
        "знак делителя -",
        "mod_floor(5, -3)",
        Prints("-1"),
    ),
    c("mod_floor", "положительные", "mod_floor(5, 3)", Prints("2")),
    c(
        "mod_floor",
        "оба отрицательные",
        "mod_floor(-5, -3)",
        Prints("-2"),
    ),
    c("mod_floor", "нацело", "mod_floor(-6, 3)", Prints("0")),
    c(
        "mod_floor",
        "i64::MIN, -1 — остаток есть",
        "mod_floor(-9223372036854775807 - 1, -1)",
        Prints("0"),
    ),
    c(
        "mod_floor",
        "i64::MIN, 3",
        "mod_floor(-9223372036854775807 - 1, 3)",
        Prints("1"),
    ),
    c(
        "mod_floor",
        "i64::MAX, -2",
        "mod_floor(9223372036854775807, -2)",
        Prints("-1"),
    ),
    c(
        "mod_floor",
        "делитель 0",
        "mod_floor(5, 0)",
        Fails(ARITHMETIC, "`mod_floor(5, 0)`: остаток от деления на ноль"),
    ),
    // --- sort: § 4.1, § 3.4 ----------------------------------------------------------
    c("sort", "Int", "sort([3, 1, 2])", Prints("[1, 2, 3]")),
    c(
        "sort",
        "Int на границах Int",
        "sort([9223372036854775807, -9223372036854775807 - 1, 0])",
        Prints("[-9223372036854775808, 0, 9223372036854775807]"),
    ),
    c("sort", "пустой", "sort(empty)", Prints("[]")),
    c(
        "sort",
        "нули равны — порядок [0.0, -0.0] сохраняется",
        "sort([0.0, -0.0])",
        Prints("[0.0, -0.0]"),
    ),
    c(
        "sort",
        "нули равны — порядок [-0.0, 0.0] сохраняется",
        "sort([-0.0, 0.0])",
        Prints("[-0.0, 0.0]"),
    ),
    c(
        "sort",
        "нули среди других чисел",
        "sort([2.0, 0.0, -1.0, -0.0, 1.0])",
        Prints("[-1.0, 0.0, -0.0, 1.0, 2.0]"),
    ),
    c(
        "sort",
        "-inf и inf по краям",
        "sort([inf, 1.0, -inf, -1.0])",
        Prints("[-inf, -1.0, 1.0, inf]"),
    ),
    c(
        "sort",
        "устойчивость на равных",
        "sort([1.0, 0.0, 1.0, -0.0, 0.0])",
        Prints("[0.0, -0.0, 0.0, 1.0, 1.0]"),
    ),
    c(
        "sort",
        "не число — ошибка типа",
        "sort([\"b\", \"a\"])",
        Fails("K0205", "не числовой"),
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

/// Моменты результата `infer` (§ 3.1, § 3.2): `K0514` только там, где IEEE дал бы
/// `NaN`. Бесконечность, которая может выпасть, — это и есть среднее; значение, чей вес
/// ноль (выборку отвергло наблюдение), в моментах не участвует, как не участвует в
/// квантиле; переполнение суммы квадратов — `inf`, а не «не определено».
#[test]
fn moments_of_inference_results_are_the_ieee_answers() {
    let two = |a: &str, b: &str| {
        format!(
            "model m() -> Float {{\n    if sample(Bernoulli(0.5)) {{ {a} }} else {{ {b} }}\n}}\n"
        )
    };
    let rejected = "model m() -> Float {\n    let x = sample(Bernoulli(0.5))\n    \
                    observe(Bernoulli(if x { 0.0 } else { 1.0 }), true)\n    \
                    if x { -inf } else { 1.0 }\n}\n";
    let cases: Vec<(&str, String, Expect)> = vec![
        (
            "mean точного с -inf",
            two("-inf", "1.0") + "print(infer(Enumerate, m()).mean)\n",
            Prints("-inf"),
        ),
        (
            "mean точного с inf",
            two("inf", "1.0") + "print(infer(Enumerate, m()).mean)\n",
            Prints("inf"),
        ),
        (
            "mean выборочного с inf",
            two("1.0", "inf") + "print(infer(Importance(20), m()).mean)\n",
            Prints("inf"),
        ),
        (
            "mean точного с inf и -inf",
            two("inf", "-inf") + "print(infer(Enumerate, m()).mean)\n",
            Fails(UNDEFINED, "`mean` от точного распределения"),
        ),
        (
            "variance точного с inf — inf - inf",
            two("inf", "1.0") + "print(infer(Enumerate, m()).variance)\n",
            Fails(UNDEFINED, "`variance`"),
        ),
        (
            "mean, когда -inf отвергнут наблюдением",
            format!("{rejected}print(infer(Importance(20), m()).mean)\n"),
            Prints("1.0"),
        ),
        (
            "variance, когда -inf отвергнут наблюдением",
            format!("{rejected}print(infer(Importance(20), m()).variance)\n"),
            Prints("0.0"),
        ),
        (
            "variance с переполнением квадратов",
            two("1e200", "-1e200") + "print(infer(Enumerate, m()).variance)\n",
            Prints("inf"),
        ),
    ];
    let mut wrong = Vec::new();
    for (class, src, expect) in &cases {
        let got = crate::support::run(src);
        if let Some(what) = judge(expect, &got) {
            wrong.push(format!("{class}: {what}"));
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
    // `Forward` ignores the weight of an observation but not its density: a model
    // whose observation has no density is invalid under every strategy alike.
    const STRATEGIES: [&str; 5] = [
        "Forward(1)",
        "Importance(1)",
        "Enumerate",
        "SMC(3)",
        "MH(3, 0)",
    ];
    let beta = "`log_prob` от `Beta(1.7976931348623157e308, 1.7976931348623157e308)` в 0.5";
    let mut cases: Vec<(String, String, Expect)> = STRATEGIES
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
            "ESS цепочки MH над константой inf".to_string(),
            "model m() -> Float {\n    1.0 / 0.0\n}\nprint(infer(MH(20, 0), m()).ess)\n"
                .to_string(),
            Fails(
                UNDEFINED,
                "(длина цепочки 20, наименьшее значение inf, наибольшее inf;",
            ),
        ),
        (
            "ESS цепочки MH, где inf встречается не всегда".to_string(),
            "model m() -> Float {\n    if sample(Bernoulli(0.5)) { 1.0 / 0.0 } else { 1.0 }\n}\n\
             print(infer(MH(50, 0), m()).ess)\n"
                .to_string(),
            Fails(
                UNDEFINED,
                "(длина цепочки 50, наименьшее значение 1.0, наибольшее inf;",
            ),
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
    // The complete text of the density diagnostic, under every strategy.
    for s in STRATEGIES {
        assert_eq!(
            crate::support::run(&observed(s)),
            Err((UNDEFINED, format!("{beta} не определено"))),
            "полное сообщение плотности под {s}"
        );
    }
    // The complete text of the ESS diagnostic: operation and arguments.
    for (src, extremes) in [
        (
            "model m() -> Float {\n    1.0 / 0.0\n}\nprint(infer(MH(20, 0), m()).ess)\n",
            ("20", "inf", "inf"),
        ),
        (
            "model m() -> Float {\n    if sample(Bernoulli(0.5)) { 1.0 / 0.0 } else { 1.0 }\n}\n\
             print(infer(MH(50, 0), m()).ess)\n",
            ("50", "1.0", "inf"),
        ),
    ] {
        let (n, lo, hi) = extremes;
        let want = format!(
            "ESS цепочки `MH` не определено: автокорреляция её значений не вычисляется \
             (длина цепочки {n}, наименьшее значение {lo}, наибольшее {hi}; среди них \
             бесконечность или числа на грани переполнения)"
        );
        assert_eq!(
            crate::support::run(src),
            Err((UNDEFINED, want)),
            "полное сообщение ESS"
        );
    }
}

/// Числовые функции prelude (§ 4.1, § 4.2). `div_floor`/`mod_floor` здесь явно: в их
/// сигнатуре только `Int`, и по типу их не отличить от `len` или `range`.
const NUMERIC: &[&str] = &[
    "to_float",
    "abs",
    "min",
    "max",
    "floor",
    "round",
    "ceil",
    "trunc",
    "clamp",
    "exp",
    "log",
    "log1p",
    "expm1",
    "log2",
    "log10",
    "sqrt",
    "pow",
    "sigmoid",
    "logit",
    "logsumexp",
    "lgamma",
    "div_floor",
    "mod_floor",
    "sum",
    "sort",
];

/// § 6: у каждой числовой функции prelude есть ячейки. Числовой считается и функция
/// из `NUMERIC`, и любая функция prelude с `Float` или `N: Num` в сигнатуре, кроме
/// распределений и запросов к ним (у них свои матрицы, `matrix.rs` и `points.rs`).
#[test]
fn every_numeric_builtin_has_cells() {
    let checker_enums =
        std::collections::HashMap::from([("Strategy".to_string(), 0), ("Option".to_string(), 1)]);
    let all = builtins(&checker_enums);
    let mut missing = Vec::new();
    for name in NUMERIC {
        assert!(
            all.iter().any(|b| b.name == *name),
            "`{name}` нет в prelude"
        );
    }
    for b in &all {
        let ty = format!("{:?}", b.scheme.ty);
        let numeric = b.kind == BuiltinKind::Function
            && !ty.contains("Dist(")
            && (ty.contains("Float") || b.scheme.gens.iter().any(|(_, g)| g.num));
        if (numeric || NUMERIC.contains(&b.name)) && !CELLS.iter().any(|c| c.op == b.name) {
            missing.push(b.name);
        }
    }
    assert!(missing.is_empty(), "нет ячеек для: {missing:?}");
}

/// § 6: `sort` на 100 000 элементов — без переполнения стека, по возрастанию и
/// устойчиво (нули с разными знаками сохраняют исходный порядок).
#[test]
fn sort_handles_a_hundred_thousand_elements() {
    let cases = [
        (
            "let s = sort(reverse(range(0, 100000)))\nprint((head(s), last(s), len(s)))",
            "(0, 99999, 100000)",
        ),
        (
            "let s = sort(map(reverse(range(0, 100000)), |i| to_float(i)))\n\
             print((head(s), last(s)))",
            "(0.0, 99999.0)",
        ),
        (
            "let s = sort(map(range(0, 100000), |i| if i % 2 == 0 { -0.0 } else { 0.0 }))\n\
             print(take(s, 4))\nprint(last(s))",
            "[-0.0, 0.0, -0.0, 0.0]\n0.0",
        ),
        // Новый список; исходный не меняется.
        (
            "let xs = [3.0, 1.0, 2.0]\nlet s = sort(xs)\nprint(xs)\nprint(s)",
            "[3.0, 1.0, 2.0]\n[1.0, 2.0, 3.0]",
        ),
    ];
    for (src, want) in cases {
        let got =
            crate::support::run(&format!("{src}\n")).unwrap_or_else(|e| panic!("{src}: {e:?}"));
        assert_eq!(got, format!("{want}\n"), "{src}");
    }
}
