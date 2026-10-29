//! Source → output (plan-3 spec § 10, row "машина, сквозные").

mod common;

use common::out;

#[test]
fn arithmetic_and_printing_of_every_value_kind() {
    let src = concat!(
        "enum Role { Victim, Call(Int, Bool) }\n",
        "print(1 + 2 * 3)\n",
        "print(7 / 2)\n",
        "print(7 % 2)\n",
        "print(1.5 + 2.0)\n",
        "print(true)\n",
        "print(\"стройка\")\n",
        "print(())\n",
        "print((1, true))\n",
        "print([1, 2, 3])\n",
        "print(Victim)\n",
        "print(Call(3, false))\n",
        "print(|x| x)\n",
        "print(to_string(2.5))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    7
    3
    1
    3.5
    true
    "стройка"
    ()
    (1, true)
    [1, 2, 3]
    Victim
    Call(3, false)
    <функция>
    "2.5"
    "#);
}

#[test]
fn recursion_and_mutual_recursion() {
    let src = concat!(
        "fn fact(n: Int) -> Int {\n",
        "    if n <= 1 { 1 } else { n * fact(n - 1) }\n",
        "}\n",
        "fn even(n: Int) -> Bool {\n",
        "    if n == 0 { true } else { odd(n - 1) }\n",
        "}\n",
        "fn odd(n: Int) -> Bool {\n",
        "    if n == 0 { false } else { even(n - 1) }\n",
        "}\n",
        "print(fact(10))\n",
        "print(even(10))\n",
        "print(odd(7))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    3628800
    true
    true
    "#);
}

#[test]
fn higher_order_functions_run_on_the_machine() {
    let src = concat!(
        "let xs = [1, 2, 3, 4]\n",
        "print(map(xs, |x| x * x))\n",
        "print(xs.filter(|x| x % 2 == 0))\n",
        "print(fold(xs, 0, |a, x| a + x))\n",
        "print(xs.map(to_float))\n",
        "print(map([], |x: Int| x))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    [1, 4, 9, 16]
    [2, 4]
    10
    [1.0, 2.0, 3.0, 4.0]
    []
    "#);
}

#[test]
fn closures_capture_their_environment() {
    let src = concat!(
        "fn adder(k: Int) -> (Int) -> Int {\n",
        "    |x| x + k\n",
        "}\n",
        "let add3 = adder(3)\n",
        "let add10 = adder(10)\n",
        "print(add3(1))\n",
        "print(add10(1))\n",
        "let k = 100\n",
        "print(map([1, 2], |x| add3(x) + k))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    4
    11
    [104, 105]
    "#);
}

#[test]
fn control_flow_statements() {
    let src = concat!(
        "enum Threat { Calm, Alarm(Int) }\n",
        "for (i, x) in zip(range(0, 3), [10, 20, 30]) {\n",
        "    print(i * x)\n",
        "}\n",
        "let t = Alarm(2)\n",
        "let level = match t {\n",
        "    Alarm(n) => n * 10\n",
        "    Calm => 0\n",
        "}\n",
        "print(level)\n",
        "let (a, b) = (1, 2)\n",
        "print(a + b)\n",
        "for xs in [[1, 2], [3]] {\n",
        "    for x in xs {\n",
        "        print(x)\n",
        "    }\n",
        "}\n",
        "print(if level > 10 { \"высокий\" } else { \"низкий\" })\n",
        "let short = false && 1 / 0 == 0\n",
        "print(short)\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    0
    20
    60
    20
    3
    1
    2
    3
    "высокий"
    false
    "#);
}

#[test]
fn every_list_and_string_primitive() {
    let src = concat!(
        "let xs = [3, 1, 2]\n",
        "print(len(xs))\n",
        "print(range(1, 4))\n",
        "print(sum(xs))\n",
        "print(sum([1.5, 2.5]))\n",
        "print(zip(xs, [true, false, true]))\n",
        "print(head(xs))\n",
        "print(tail(xs))\n",
        "print(reverse(xs))\n",
        "print(get(xs, 1))\n",
        "print(append(xs, 9))\n",
        "print(is_empty(xs))\n",
        "print(is_empty([]))\n",
        "print(concat(\"кес\", \"трел\"))\n",
        "print(to_string([1, 2]))\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    3
    [1, 2, 3]
    6
    4.0
    [(3, true), (1, false), (2, true)]
    3
    [1, 2]
    [2, 1, 3]
    1
    [3, 1, 2, 9]
    false
    true
    "кестрел"
    "[1, 2]"
    "#);
}

#[test]
fn every_numeric_primitive() {
    let src = concat!(
        "print(to_float(3))\n",
        "print(floor(2.7))\n",
        "print(round(2.5))\n",
        "print(abs(-4))\n",
        "print(abs(-4.5))\n",
        "print(min(2, 3))\n",
        "print(max(2, 3))\n",
        "print(min(2.5, 3.5))\n",
        "print(max(2.5, 3.5))\n",
        "print(exp(0.0))\n",
        "print(log(1.0))\n",
        "print(sqrt(9.0))\n",
        "print(pow(2.0, 10.0))\n",
        "print(pi)\n",
        "print(inf)\n",
        "print(1.0 / 0.0)\n",
        "print(-2.5 % 2.0)\n",
        "print(!false)\n",
        "print(2 < 3)\n",
        "print(2.0 >= 3.0)\n",
        "print((1, [2]) == (1, [2]))\n",
        "print([1] != [1, 2])\n",
    );
    insta::assert_snapshot!(out(src), @r#"
    3.0
    2
    3
    4
    4.5
    2
    3
    2.5
    3.5
    1.0
    0.0
    3.0
    1024.0
    3.141592653589793
    inf
    inf
    -0.5
    true
    true
    false
    true
    true
    "#);
}

/// A hundred thousand tail calls must run with a continuation list of constant
/// length: `Tail` adds no frame (spec § 5.2).
#[test]
fn tail_recursion_runs_in_constant_continuation_memory() {
    let src = concat!(
        "fn countdown(n: Int, acc: Int) -> Int {\n",
        "    if n == 0 { acc } else { countdown(n - 1, acc + n) }\n",
        "}\n",
        "print(countdown(100000, 0))\n",
    );
    assert_eq!(out(src), "5000050000\n");
}

/// `fold` is tail-recursive too, so a long list folds without growing memory.
#[test]
fn folding_a_long_list_is_tail_recursive() {
    let src = "print(fold(range(0, 100000), 0, |a, x| a + x))\n";
    assert_eq!(out(src), "4999950000\n");
}

/// Deep non-tail recursion is fine too: the frames go on the continuation list,
/// not on the Rust stack, and dropping that list does not recurse either.
#[test]
fn deep_non_tail_recursion_grows_only_the_continuation() {
    let src = concat!(
        "fn down(n: Int) -> Int {\n",
        "    if n == 0 { 0 } else { 1 + down(n - 1) }\n",
        "}\n",
        "print(down(50000))\n",
        "print(len(map(range(0, 50000), |x| x + 1)))\n",
    );
    assert_eq!(out(src), "50000\n50000\n");
}

/// Running out of fuel hands back a machine that continues where it stopped.
#[test]
fn running_out_of_fuel_returns_a_machine_that_continues() {
    let program = common::compile(
        "fn countdown(n: Int) -> Int { if n == 0 { 0 } else { countdown(n - 1) } }\nprint(countdown(500))\n",
    );
    let mut out = Vec::new();
    let mut machine = kestrel_machine::Machine::new(&program);
    let mut restarts = 0;
    loop {
        let mut fuel = 50;
        match kestrel_machine::run(machine, &mut fuel, &mut out) {
            kestrel_machine::Step::OutOfFuel(next) => {
                machine = next;
                restarts += 1;
            }
            kestrel_machine::Step::Done(_) => break,
            kestrel_machine::Step::Error(e) => panic!("{}: {}", e.code, e.message),
            _ => panic!("a pure program has no probabilistic stops"),
        }
    }
    assert!(restarts > 10, "the program takes many rounds of 50 steps");
    assert_eq!(String::from_utf8(out).expect("UTF-8"), "0\n");
}
