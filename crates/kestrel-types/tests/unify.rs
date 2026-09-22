use std::collections::HashMap;

use kestrel_types::ty::{GenInfo, Scheme, Ty, TyNames, TyPrinter};
use kestrel_types::unify::{Unifier, UnifyError};

fn print(u: &Unifier, tys: &[&Ty]) -> Vec<String> {
    let enums = vec!["Role".to_string()];
    let gens = HashMap::from([(0, "T".to_string())]);
    let mut p = TyPrinter::new(
        u,
        TyNames {
            enums: &enums,
            gens: &gens,
        },
    );
    tys.iter().map(|t| p.print(t)).collect()
}

#[test]
fn a_variable_takes_the_type_it_is_unified_with() {
    let mut u = Unifier::new();
    let a = u.fresh(0, false);
    u.unify(&Ty::list(a.clone()), &Ty::list(Ty::Int)).unwrap();
    assert_eq!(u.zonk(&a), Ty::Int);
}

#[test]
fn different_constructors_do_not_unify() {
    let mut u = Unifier::new();
    assert_eq!(
        u.unify(&Ty::list(Ty::Int), &Ty::list(Ty::Bool)),
        Err(UnifyError::Mismatch)
    );
    assert_eq!(
        u.unify(&Ty::Enum(0), &Ty::Enum(1)),
        Err(UnifyError::Mismatch)
    );
}

#[test]
fn occurs_check_rejects_infinite_types() {
    let mut u = Unifier::new();
    let a = u.fresh(0, false);
    assert_eq!(u.unify(&a, &Ty::list(a.clone())), Err(UnifyError::Occurs));
}

#[test]
fn num_variables_admit_only_int_or_float() {
    let mut u = Unifier::new();
    let n = u.fresh(0, true);
    assert_eq!(u.unify(&n, &Ty::Bool), Err(UnifyError::NotNum(Ty::Bool)));
    u.unify(&n, &Ty::Float).unwrap();
    assert_eq!(u.zonk(&n), Ty::Float);
}

#[test]
fn num_constraint_spreads_to_a_plain_variable() {
    let mut u = Unifier::new();
    let n = u.fresh(0, true);
    let a = u.fresh(0, false);
    u.unify(&a, &n).unwrap();
    assert_eq!(u.unify(&a, &Ty::Str), Err(UnifyError::NotNum(Ty::Str)));
}

#[test]
fn function_arity_mismatch_is_reported_as_such() {
    let mut u = Unifier::new();
    let two = Ty::func(vec![Ty::Int, Ty::Int], Ty::Int);
    let one = Ty::func(vec![Ty::Int], Ty::Int);
    assert_eq!(
        u.unify(&two, &one),
        Err(UnifyError::Arity { left: 2, right: 1 })
    );
}

#[test]
fn generic_parameters_are_rigid() {
    let mut u = Unifier::new();
    assert_eq!(u.unify(&Ty::Gen(0), &Ty::Int), Err(UnifyError::Mismatch));
    assert_eq!(u.unify(&Ty::Gen(0), &Ty::Gen(1)), Err(UnifyError::Mismatch));
    u.unify(&Ty::Gen(0), &Ty::Gen(0)).unwrap();
    let a = u.fresh(0, false);
    u.unify(&a, &Ty::Gen(0)).unwrap();
    assert_eq!(u.zonk(&a), Ty::Gen(0));
    let n = u.fresh(0, true);
    assert_eq!(
        u.unify(&n, &Ty::Gen(0)),
        Err(UnifyError::NotNum(Ty::Gen(0)))
    );
}

#[test]
fn the_error_type_unifies_silently() {
    let mut u = Unifier::new();
    u.unify(&Ty::Error, &Ty::list(Ty::Bool)).unwrap();
    u.unify(
        &Ty::func(vec![Ty::Int], Ty::Error),
        &Ty::func(vec![Ty::Int], Ty::Str),
    )
    .unwrap();
}

#[test]
fn let_generalization_makes_identity_polymorphic() {
    let mut u = Unifier::new();
    let a = u.fresh(1, false); // `let id = |x| x` checked at level 0 + 1
    let id = Ty::func(vec![a.clone()], a);
    let mut next_gen = 0;
    let scheme = u.generalize(&id, 0, &mut next_gen);
    assert_eq!(scheme.gens, vec![(0, GenInfo { num: false })]);
    assert_eq!(next_gen, 1);
    let at_int = u.instantiate(&scheme, 0);
    let at_bool = u.instantiate(&scheme, 0);
    u.unify(&at_int, &Ty::func(vec![Ty::Int], Ty::Int)).unwrap();
    u.unify(&at_bool, &Ty::func(vec![Ty::Bool], Ty::Bool))
        .unwrap();
}

#[test]
fn num_variables_are_not_generalized_and_are_lowered() {
    // let plus_self = |x| x + x ; let alias = plus_self ; alias(1) ; alias(1.0)
    let mut u = Unifier::new();
    let n = u.fresh(1, true);
    let plus_self = Ty::func(vec![n.clone()], n);
    let mut next_gen = 0;
    let scheme = u.generalize(&plus_self, 0, &mut next_gen);
    assert!(scheme.gens.is_empty(), "Num must stay monomorphic");
    // `alias` is generalized at the same level: the lowered variable is not
    // deeper than level 0 any more, so it is not captured this time either.
    let alias_ty = u.instantiate(&scheme, 1);
    let alias = u.generalize(&alias_ty, 0, &mut next_gen);
    assert!(alias.gens.is_empty());
    let first_use = u.instantiate(&alias, 0);
    u.unify(&first_use, &Ty::func(vec![Ty::Int], Ty::Int))
        .unwrap();
    let second_use = u.instantiate(&alias, 0);
    assert_eq!(
        u.unify(&second_use, &Ty::func(vec![Ty::Float], Ty::Float)),
        Err(UnifyError::Mismatch)
    );
}

#[test]
fn generalization_leaves_free_rigid_generics_alone() {
    // inside fn keep<T>: let pair = |y| (x, y) with x: T = Gen(0)
    let mut u = Unifier::new();
    let y = u.fresh(1, false);
    let pair = Ty::func(vec![y.clone()], Ty::Tuple(vec![Ty::Gen(0), y]));
    let mut next_gen = 1;
    let scheme = u.generalize(&pair, 0, &mut next_gen);
    assert_eq!(scheme.gens, vec![(1, GenInfo { num: false })]);
    assert_eq!(
        scheme.ty,
        Ty::func(vec![Ty::Gen(1)], Ty::Tuple(vec![Ty::Gen(0), Ty::Gen(1)]))
    );
    let inst = u.instantiate(&scheme, 0);
    u.unify(
        &inst,
        &Ty::func(vec![Ty::Gen(0)], Ty::Tuple(vec![Ty::Gen(0), Ty::Gen(0)])),
    )
    .unwrap();
}

#[test]
fn instantiation_marks_num_generics() {
    let mut u = Unifier::new();
    let abs = Scheme {
        gens: vec![(0, GenInfo { num: true })],
        ty: Ty::func(vec![Ty::Gen(0)], Ty::Gen(0)),
    };
    let inst = u.instantiate(&abs, 0);
    assert!(matches!(
        u.unify(&inst, &Ty::func(vec![Ty::Bool], Ty::Bool)),
        Err(UnifyError::NotNum(Ty::Bool))
    ));
}

#[test]
fn defaulting_turns_num_into_int_and_the_rest_into_unit() {
    let mut u = Unifier::new();
    let n = u.fresh(0, true);
    let a = u.fresh(0, false);
    u.default_all();
    assert_eq!(
        u.zonk(&Ty::Tuple(vec![n, a])),
        Ty::Tuple(vec![Ty::Int, Ty::Unit])
    );
}

#[test]
fn types_print_with_shared_variable_names() {
    let mut u = Unifier::new();
    let a = u.fresh(0, false);
    let b = u.fresh(0, false);
    let n = u.fresh(0, true);
    let f = Ty::func(vec![a.clone(), Ty::list(b.clone())], Ty::Tuple(vec![b, a]));
    let printed = print(
        &u,
        &[
            &f,
            &n,
            &Ty::dist(Ty::Enum(0)),
            &Ty::func(vec![], Ty::Gen(0)),
            &Ty::Unit,
        ],
    );
    assert_eq!(
        printed,
        vec![
            "('a, List<'b>) -> ('b, 'a)",
            "числовой тип",
            "Dist<Role>",
            "() -> T",
            "()"
        ]
    );
}
