//! Effects and model calls (spec § 6.3): `sample` & co only inside `model`,
//! `Run` inside a model, `Make` elsewhere and where a `Model<…>` is expected.

mod common;
use common::{diags, hir};

#[test]
fn model_calls_run_inside_models_and_make_values_elsewhere() {
    insta::assert_snapshot!(hir("model inner() -> Int { 1 }\nmodel outer() -> Model<Int> {\n    let f = || inner()\n    f()\n}\nmodel rec(n: Int) -> Int { if n == 0 { 0 } else { rec(n - 1) } }\nlet m = inner()"), @r"
    (model inner () -> Int (block 1))
    (model outer () -> Model<Int> (block (let (f : () -> Model<Int>) (lambda () (make : Model<Int> inner))) (call : Model<Int> f)))
    (model rec ((n : Int)) -> Int (block (if : Int (== : Bool n 0) (block 0) (block (run : Int rec (- : Int n 1))))))
    (let (m : Model<Int>) (make : Model<Int> inner))
    ");
}

#[test]
fn nested_infer_inside_a_model_makes_the_model_value() {
    insta::assert_snapshot!(hir("model coin() -> Bool { sample(Bernoulli(0.5)) }\nmodel draw() -> Bool {\n    let post = infer(Enumerate, coin())\n    sample(post)\n}\nlet d = infer(Importance(1000), draw())"), @r"
    (model coin () -> Bool (block (call : Bool sample (call : Dist<Bool> Bernoulli 0.5))))
    (model draw () -> Bool (block (let (post : Dist<Bool>) (call : Dist<Bool> infer Enumerate (make : Model<Bool> coin))) (call : Bool sample post)))
    (let (d : Dist<Bool>) (call : Dist<Bool> infer (call : Strategy Importance 1000) (make : Model<Bool> draw)))
    ");
}

#[test]
fn the_spec_example_type_checks() {
    let src = include_str!("../../../examples/victim_or_perp.probrel");
    insta::assert_snapshot!(hir(src), @r"
    (enum Role (Victim) (Perpetrator))
    (model who ((calls : List<Int>)) -> Role (block (let (role : Role) (call : Role sample (call : Dist<Role> Categorical (list : List<(Role, Float)> (tuple : (Role, Float) Victim 0.5) (tuple : (Role, Float) Perpetrator 0.5))))) (let (rate : Float) (match : Float role (Victim => 3.0) (Perpetrator => 8.0))) (for (c : Int) calls (block (call : () observe (call : Dist<Int> Poisson rate) c))) role))
    (let (post : Dist<Role>) (call : Dist<Role> infer Enumerate (make : Model<Role> who (list : List<Int> 6 7 9))))
    (call : () print (call : Float prob post Victim))
    (call : () print (call : Float log_evidence post))
    ");
}

#[test]
fn model_call_annotated_as_a_model_value_is_made() {
    insta::assert_snapshot!(hir("model inner() -> Int { 1 }\nmodel outer() -> Model<Int> {\n    let m: Model<Int> = inner()\n    m\n}"), @r"
    (model inner () -> Int (block 1))
    (model outer () -> Model<Int> (block (let (m : Model<Int>) (make : Model<Int> inner)) m))
    ");
}

#[test]
fn effects_outside_a_model_are_rejected() {
    insta::assert_snapshot!(diags("fn g() -> Int { sample(Normal(0.0, 1.0)) }"), @"P0301 `sample` допустим только внутри `model` @16..22");
    insta::assert_snapshot!(diags("observe(Normal(0.0, 1.0), 1.0)"), @"P0301 `observe` допустим только внутри `model` @0..7");
}

#[test]
fn lambdas_inside_models_are_pure() {
    insta::assert_snapshot!(diags("model m() -> Int {\n    let f = || sample(UniformInt(1, 6))\n    f()\n}"), @"P0301 `sample` допустим только внутри `model` @34..40");
}

#[test]
fn models_and_effects_are_not_values() {
    insta::assert_snapshot!(diags("model who() -> Int { 1 }\nlet w = who\nlet s = sample"), @r"
    P0106 модель `who` можно только вызвать, но не использовать как значение @33..36
    P0106 `sample` можно только вызвать, но не использовать как значение @45..51
    ");
}
