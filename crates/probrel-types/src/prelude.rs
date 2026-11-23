//! The prelude (plan-2 spec § 5.3): the `Strategy` enum, written in Probrel,
//! and the built-in functions, whose signatures are written in Probrel type
//! syntax and parsed with `probrel_syntax::parse_type`.

use std::collections::HashMap;

use probrel_syntax::parse_type;

use crate::annot::{TypeScope, lower_type};
use crate::ty::{EnumId, GenId, GenInfo, Scheme};

/// Probrel source of the prelude enums; checked like user enums.
pub const PRELUDE_SRC: &str = "enum Strategy { Forward(Int), Enumerate, Importance(Int), MH(Int, Int), SMC(Int) }\n\
     enum Option { None, Some(Int) }\n";

/// `Option<T>` is the prelude enum with this id. Its type is `Ty::Option(T)`,
/// never `Ty::Enum`: the checker gives `Some` its payload type from that
/// parameter, so the `Int` written in `PRELUDE_SRC` is replaced by
/// `OPTION_PARAM` and is never used.
pub const OPTION_ENUM: EnumId = 1;
pub const NONE_TAG: u32 = 0;
pub const SOME_TAG: u32 = 1;
/// The placeholder field type of `Some` in the enum table. Any code that reads
/// it instead of the `Option` parameter fails loudly: no type unifies with it.
pub const OPTION_PARAM: GenId = GenId::MAX;

/// Index into the list returned by `builtins`.
pub type BuiltinId = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinKind {
    /// An ordinary function value.
    Function,
    /// `sample`, `observe`, `factor`, `condition`: callable only, only in `model`.
    Effect,
    /// A value that is not a function (`inf`, `pi`).
    Constant,
}

#[derive(Clone, Debug)]
pub struct Builtin {
    pub name: &'static str,
    pub scheme: Scheme,
    pub kind: BuiltinKind,
}

use BuiltinKind::{Constant, Effect, Function};

/// (name, generic parameters, type, kind). A generic written `N: Num` only
/// admits `Int` or `Float`; that notation exists only in this table.
const TABLE: &[(&str, &str, &str, BuiltinKind)] = &[
    ("sample", "T", "(Dist<T>) -> T", Effect),
    ("observe", "T", "(Dist<T>, T) -> ()", Effect),
    ("factor", "", "(Float) -> ()", Effect),
    ("condition", "", "(Bool) -> ()", Effect),
    ("infer", "T", "(Strategy, Model<T>) -> Dist<T>", Function),
    ("Bernoulli", "", "(Float) -> Dist<Bool>", Function),
    (
        "Categorical",
        "T",
        "(List<(T, Float)>) -> Dist<T>",
        Function,
    ),
    ("UniformInt", "", "(Int, Int) -> Dist<Int>", Function),
    ("Binomial", "", "(Int, Float) -> Dist<Int>", Function),
    ("Poisson", "", "(Float) -> Dist<Int>", Function),
    ("Normal", "", "(Float, Float) -> Dist<Float>", Function),
    ("Uniform", "", "(Float, Float) -> Dist<Float>", Function),
    ("Beta", "", "(Float, Float) -> Dist<Float>", Function),
    ("Gamma", "", "(Float, Float) -> Dist<Float>", Function),
    ("Exponential", "", "(Float) -> Dist<Float>", Function),
    ("prob", "T", "(Dist<T>, T) -> Float", Function),
    ("log_prob", "T", "(Dist<T>, T) -> Float", Function),
    ("mean", "N: Num", "(Dist<N>) -> Float", Function),
    ("variance", "N: Num", "(Dist<N>) -> Float", Function),
    ("quantile", "N: Num", "(Dist<N>, Float) -> Float", Function),
    ("table", "T", "(Dist<T>) -> List<(T, Float)>", Function),
    ("samples", "T", "(Dist<T>) -> List<(T, Float)>", Function),
    ("log_evidence", "T", "(Dist<T>) -> Float", Function),
    ("ess", "T", "(Dist<T>) -> Float", Function),
    ("to_float", "", "(Int) -> Float", Function),
    ("floor", "", "(Float) -> Int", Function),
    ("round", "", "(Float) -> Int", Function),
    ("abs", "N: Num", "(N) -> N", Function),
    ("min", "N: Num", "(N, N) -> N", Function),
    ("max", "N: Num", "(N, N) -> N", Function),
    ("exp", "", "(Float) -> Float", Function),
    ("log", "", "(Float) -> Float", Function),
    ("sqrt", "", "(Float) -> Float", Function),
    ("pow", "", "(Float, Float) -> Float", Function),
    ("ceil", "", "(Float) -> Int", Function),
    ("trunc", "", "(Float) -> Int", Function),
    ("clamp", "N: Num", "(N, N, N) -> N", Function),
    ("log1p", "", "(Float) -> Float", Function),
    ("expm1", "", "(Float) -> Float", Function),
    ("log2", "", "(Float) -> Float", Function),
    ("log10", "", "(Float) -> Float", Function),
    ("sigmoid", "", "(Float) -> Float", Function),
    ("logit", "", "(Float) -> Float", Function),
    ("logsumexp", "", "(List<Float>) -> Float", Function),
    ("lgamma", "", "(Float) -> Float", Function),
    ("div_floor", "", "(Int, Int) -> Int", Function),
    ("mod_floor", "", "(Int, Int) -> Int", Function),
    ("inf", "", "Float", Constant),
    ("pi", "", "Float", Constant),
    ("len", "T", "(List<T>) -> Int", Function),
    ("range", "", "(Int, Int) -> List<Int>", Function),
    ("map", "A, B", "(List<A>, (A) -> B) -> List<B>", Function),
    ("filter", "A", "(List<A>, (A) -> Bool) -> List<A>", Function),
    ("fold", "A, B", "(List<A>, B, (B, A) -> B) -> B", Function),
    ("sum", "N: Num", "(List<N>) -> N", Function),
    ("sort", "N: Num", "(List<N>) -> List<N>", Function),
    (
        "zip",
        "A, B",
        "(List<A>, List<B>) -> List<(A, B)>",
        Function,
    ),
    ("head", "A", "(List<A>) -> A", Function),
    ("tail", "A", "(List<A>) -> List<A>", Function),
    ("reverse", "A", "(List<A>) -> List<A>", Function),
    ("get", "A", "(List<A>, Int) -> A", Function),
    ("append", "A", "(List<A>, A) -> List<A>", Function),
    ("is_empty", "A", "(List<A>) -> Bool", Function),
    ("insert", "A", "(List<A>, Int, A) -> List<A>", Function),
    ("remove", "A", "(List<A>, Int) -> List<A>", Function),
    ("set", "A", "(List<A>, Int, A) -> List<A>", Function),
    ("take", "A", "(List<A>, Int) -> List<A>", Function),
    ("drop", "A", "(List<A>, Int) -> List<A>", Function),
    ("last", "A", "(List<A>) -> A", Function),
    ("contains", "A", "(List<A>, A) -> Bool", Function),
    ("count", "A", "(List<A>, (A) -> Bool) -> Int", Function),
    ("any", "A", "(List<A>, (A) -> Bool) -> Bool", Function),
    ("all", "A", "(List<A>, (A) -> Bool) -> Bool", Function),
    ("find", "A", "(List<A>, (A) -> Bool) -> Option<A>", Function),
    ("index_of", "A", "(List<A>, A) -> Option<Int>", Function),
    ("lookup", "K, V", "(List<(K, V)>, K) -> Option<V>", Function),
    ("unwrap_or", "A", "(Option<A>, A) -> A", Function),
    ("concat", "", "(String, String) -> String", Function),
    ("to_string", "T", "(T) -> String", Function),
    ("print", "T", "(T) -> ()", Function),
];

/// Builds the built-in functions. `enums` must contain the prelude enums
/// (`Strategy`). Panics on a malformed table entry: the table is part of the
/// compiler, and a test checks that it builds.
pub fn builtins(enums: &HashMap<String, EnumId>) -> Vec<Builtin> {
    TABLE
        .iter()
        .map(|&(name, gens, ty, kind)| {
            let mut names = HashMap::new();
            let mut infos = Vec::new();
            for (i, gen_param) in gens
                .split(',')
                .map(str::trim)
                .filter(|g| !g.is_empty())
                .enumerate()
            {
                let (gen_name, num) = match gen_param.strip_suffix(": Num") {
                    Some(n) => (n.trim(), true),
                    None => (gen_param, false),
                };
                names.insert(gen_name.to_string(), i as GenId);
                infos.push((i as GenId, GenInfo { num }));
            }
            let te = parse_type(ty).unwrap_or_else(|d| panic!("prelude `{name}`: {d:?}"));
            let scope = TypeScope {
                enums,
                gens: &names,
            };
            let ty = lower_type(&te, &scope).unwrap_or_else(|d| panic!("prelude `{name}`: {d:?}"));
            Builtin {
                name,
                scheme: Scheme { gens: infos, ty },
                kind,
            }
        })
        .collect()
}
