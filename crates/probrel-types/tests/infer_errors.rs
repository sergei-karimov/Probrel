//! One test per type-checker error code (spec § 9), pinning the exact text.

mod common;
use common::diags;

#[test]
fn k0101_unknown_name_with_hint() {
    insta::assert_snapshot!(diags("let x = lenn([1])"), @r"
    K0101 неизвестное имя `lenn` @8..12
      note: возможно, имелось в виду `len`
    ");
}

#[test]
fn k0102_duplicate_and_reserved_names() {
    insta::assert_snapshot!(diags("enum Role { A }\nenum Role { B }\nfn map(x: Int) -> Int { x }\nenum Q { Normal }"), @r"
    K0102 имя `Role` уже занято @21..25
    K0102 имя `Normal` уже занято @69..75
    K0102 имя `map` уже занято @35..38
    ");
}

#[test]
fn record_field_errors_name_the_field() {
    insta::assert_snapshot!(diags("record Company { country: String, country: String }\nlet c = Company { country: \"EE\" }"), @r"
    K0109 поле `country` объявлено дважды @34..41
    K0108 не заполнено поле `country` @60..85
    ");
}

#[test]
fn unknown_record_field_is_not_a_missing_ufcs_function() {
    insta::assert_snapshot!(diags("record Company { revenue: Float }\nlet c = Company { revenue: 1.0 }\nlet x = c.revenu"), @r"
    K0107 неизвестное поле `revenu` записи @77..83
    ");
}

#[test]
fn record_has_no_positional_constructor() {
    insta::assert_snapshot!(diags("record Company { revenue: Float }\nlet c = Company(1.0)"), @r"
    K0110 запись `Company` не имеет позиционного конструктора; используйте `Company { ... }` @42..49
    ");
    insta::assert_snapshot!(diags("record Company { revenue: Float }\nlet c = Company { revenue: 1.0 }\nlet x = match c { Company(v) => v }"), @r"
    K0110 запись `Company` не имеет позиционного конструктора; используйте `Company` { ... } @85..92
    ");
}

#[test]
fn k0103_unknown_type() {
    insta::assert_snapshot!(diags("fn f(x: Rolee) -> Int { 1 }"), @"K0103 неизвестный тип `Rolee` @8..13");
}

#[test]
fn k0104_wrong_number_of_type_arguments() {
    insta::assert_snapshot!(diags("fn f(x: List<Int, Int>) -> Int { 1 }"), @"K0104 тип `List` принимает 1 аргумент, передано 2 @8..22");
}

#[test]
fn k0105_top_level_let_inside_a_body() {
    insta::assert_snapshot!(diags("let limit = 10\nfn f(x: Int) -> Bool { x < limit }"), @r"
    K0105 переменная верхнего уровня `limit` недоступна внутри `fn`/`model` @42..47
      note: передайте её параметром
    ");
}

#[test]
fn k0201_mismatch_with_the_reason_as_a_label() {
    insta::assert_snapshot!(diags("fn f(x: Float) -> Float { 1 }"), @r"
    K0201 несовпадение типов: ожидался `Float`, найден `Int` @26..27
      label @18..23: так объявлен тип результата
    ");
    insta::assert_snapshot!(diags("let v = if true { 1 }"), @r"
    K0201 несовпадение типов: ожидался `()`, найден `Int` @18..19
      label @8..21: у `if` без `else` значение ветки — `()`
    ");
}

#[test]
fn k0201_generics_are_rigid_inside_their_function() {
    insta::assert_snapshot!(diags("fn id<T>(x: T) -> T { 1 }"), @r"
    K0201 несовпадение типов: ожидался `T`, найден `Int` @22..23
      label @18..19: так объявлен тип результата
    ");
}

#[test]
fn k0201_num_is_not_generalized_through_an_alias() {
    insta::assert_snapshot!(diags("let plus_self = |x| x + x\nlet alias = plus_self\nlet i = alias(1)\nlet f = alias(1.0)"), @"K0201 несовпадение типов: ожидался `Int`, найден `Float` @79..82");
}

#[test]
fn k0202_argument_count() {
    insta::assert_snapshot!(diags("let y = max(1, 2, 3)"), @"K0202 неверное число аргументов: ожидалось 2, передано 3 @8..20");
    insta::assert_snapshot!(diags("enum Obs { Call(Int), Quiet }\nlet k = match Quiet { Call(a, b) => a, Quiet => 0 }"), @"K0202 у конструктора `Call` полей: 1, в образце: 2 @52..62");
}

#[test]
fn k0206_named_argument_errors() {
    insta::assert_snapshot!(diags("fn f(company: Int, multiplier: Float) -> Float { multiplier }\nlet x = f(company: 1, company: 2)"), @r"
    K0206 неверный именованный аргумент `company`: аргумент указан повторно @84..94
    ");
    insta::assert_snapshot!(diags("fn f(company: Int) -> Int { company }\nlet x = f(revenue: 1)"), @r"
    K0206 неверный именованный аргумент `revenue`: такого параметра нет @48..55
    ");
    insta::assert_snapshot!(diags("fn f(company: Int, revenue: Int) -> Int { company }\nlet x = f(company: 1)"), @r"
    K0206 неверный именованный аргумент: не указан параметр `revenue` @60..73
    ");
}

#[test]
fn k0203_calling_a_non_function() {
    insta::assert_snapshot!(diags("let n = 5\nlet z = n(1)"), @"K0203 вызывается не функция: тип `Int` @18..19");
}

#[test]
fn k0204_infinite_type() {
    insta::assert_snapshot!(diags("let f = |x| x(x)"), @"K0204 бесконечный тип: `'a` не может совпадать с `('a) -> 'b` @14..15");
}

#[test]
fn k0205_non_numeric() {
    insta::assert_snapshot!(diags("let b = true + 1"), @"K0205 тип `Bool` не числовой: здесь нужен `Int` или `Float` @8..12");
    insta::assert_snapshot!(diags("fn add<T>(a: T, b: T) -> T { a + b }"), @"K0205 тип `T` не числовой: здесь нужен `Int` или `Float` @29..30");
}

#[test]
fn one_error_does_not_cascade() {
    insta::assert_snapshot!(diags("let id = |x| x\nlet bad = if true { 1 } else { \"s\" }\nlet after = bad + 1\nlet ok = id(2)"), @r"
    K0201 несовпадение типов: ожидался `Int`, найден `String` @46..49
      label @33..38: тип первой ветки
    ");
}

/// The occurs check looks inside tuples: `'a` cannot equal `('a, Int)`.
#[test]
fn a_type_cannot_contain_itself_through_a_tuple() {
    insta::assert_snapshot!(diags("let g = |x| (x, 1) == x"), @r"
    K0204 бесконечный тип: `('a, Int)` не может совпадать с `'a` @22..23
      label @12..18: тип левой части
    ");
}
