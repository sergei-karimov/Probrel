//! The deepest program the parser accepts, for each way of nesting (issue #11).
//! Shared by the tests of the facade and of the command line: both run every
//! pass on these programs and none may run out of stack.

pub struct Shape {
    pub name: &'static str,
    /// The program in which the shape nests or repeats `n` times.
    pub source: fn(usize) -> String,
    /// The largest `n` the parser accepts; one more is P0012.
    pub deepest: usize,
    pub outcome: Outcome,
}

pub enum Outcome {
    /// The program runs and prints this line.
    Prints(&'static str),
    /// The program has a type error with this code: its tree gets as far as
    /// the type checker and no further.
    TypeError(&'static str),
}

impl Shape {
    pub fn deepest_source(&self) -> String {
        (self.source)(self.deepest)
    }

    pub fn too_deep_source(&self) -> String {
        (self.source)(self.deepest + 1)
    }
}

/// `open` and `close` around `inner`, `n` times.
fn nest(n: usize, open: &str, inner: &str, close: &str) -> String {
    format!("{}{inner}{}", open.repeat(n), close.repeat(n))
}

const ID: &str = "fn id(x: Int) -> Int {\n    x\n}\n";

/// Chains: the tree is as deep as the chains are long, all of them together.
pub const CHAINS: &[Shape] = &[
    Shape {
        name: "one sum",
        source: |n| format!("let y = 1{}\nprint(y)\n", " + 1".repeat(n)),
        deepest: 1023,
        outcome: Outcome::Prints("1024"),
    },
    // The reproduction of the issue: neither chain is too long.
    Shape {
        name: "a sum in the first operand of a sum",
        source: |n| {
            let inner = " + 1".repeat(n / 2);
            let outer = " + 1".repeat(n - n / 2);
            format!("let y = (1{inner}){outer}\nprint(y)\n")
        },
        deepest: 1023,
        outcome: Outcome::Prints("1024"),
    },
    Shape {
        name: "seventeen sums, each in the first operand of the next",
        source: |n| {
            let level = format!("{})", " + 1".repeat(n / 17));
            let outer = " + 1".repeat(n - 16 * (n / 17));
            format!(
                "let y = {}1{}{outer}\nprint(y)\n",
                "(".repeat(16),
                level.repeat(16)
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1024"),
    },
    Shape {
        name: "a sum in the second operand of a sum",
        source: |n| {
            let inner = " + 1".repeat(n / 2);
            let outer = " + 1".repeat(n - n / 2);
            format!("let y = 1 + (1{inner}){outer}\nprint(y)\n")
        },
        deepest: 1022,
        outcome: Outcome::Prints("1024"),
    },
    Shape {
        name: "a product under a sum under a comparison",
        source: |n| {
            let product = " * 1".repeat(n / 3);
            let sum = " + 1".repeat(n / 3);
            let rest = " + 0".repeat(n - 2 * (n / 3));
            format!("let y = ((2{product}){sum}){rest} == 342\nprint(y)\n")
        },
        deepest: 1022,
        outcome: Outcome::Prints("true"),
    },
    Shape {
        name: "method calls",
        source: |n| format!("{ID}let y = 1{}\nprint(y)\n", ".id()".repeat(n)),
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "method calls with an argument",
        source: |n| {
            format!(
                "fn add(x: Int, d: Int) -> Int {{\n    x + d\n}}\nlet y = 1{}\nprint(y)\n",
                ".add(1)".repeat(n)
            )
        },
        deepest: 1022,
        outcome: Outcome::Prints("1023"),
    },
    Shape {
        name: "method calls over a sum",
        source: |n| {
            let sum = " + 1".repeat(n / 2);
            let calls = ".id()".repeat(n - n / 2);
            format!("{ID}let y = (1{sum}){calls}\nprint(y)\n")
        },
        deepest: 1023,
        outcome: Outcome::Prints("512"),
    },
    Shape {
        name: "a sum over method calls",
        source: |n| {
            let calls = ".id()".repeat(n / 2);
            let sum = " + 1".repeat(n - n / 2);
            format!("{ID}let y = 1{calls}{sum}\nprint(y)\n")
        },
        deepest: 1023,
        outcome: Outcome::Prints("513"),
    },
    Shape {
        name: "fields",
        source: |n| {
            format!(
                "record R {{\n    f: R\n}}\nfn g(r: R) -> R {{\n    r{}\n}}\nprint(1)\n",
                ".f".repeat(n)
            )
        },
        deepest: 1022,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "fields in the receiver of fields",
        source: |n| {
            let inner = ".f".repeat(n / 2);
            let outer = ".f".repeat(n - n / 2);
            format!(
                "record R {{\n    f: R\n}}\nfn g(r: R) -> R {{\n    (r{inner}){outer}\n}}\nprint(1)\n"
            )
        },
        deepest: 1022,
        outcome: Outcome::Prints("1"),
    },
    // No well-typed program calls the result of a call a thousand times
    // without a type a thousand levels deep; this one stops in the checker.
    Shape {
        name: "calls of a result",
        source: |n| format!("{ID}let y = id{}\nprint(1)\n", "(1)".repeat(n)),
        deepest: 1022,
        outcome: Outcome::TypeError("P0203"),
    },
    Shape {
        name: "calls in the callee of calls",
        source: |n| {
            let inner = "(1)".repeat(n / 2);
            let outer = "(1)".repeat(n - n / 2);
            format!("{ID}let y = (id{inner}){outer}\nprint(1)\n")
        },
        deepest: 1023,
        outcome: Outcome::TypeError("P0203"),
    },
];

/// Nesting: the parser recurses once or twice for each level.
pub const NESTING: &[Shape] = &[
    Shape {
        name: "parentheses",
        source: |n| format!("let y = {}\nprint(y)\n", nest(n, "(", "1", ")")),
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "arguments",
        source: |n| format!("{ID}let y = {}\nprint(y)\n", nest(n, "id(", "1", ")")),
        deepest: 511,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "blocks",
        source: |n| format!("let y = {}\nprint(y)\n", nest(n, "{ ", "1", " }")),
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "blocks with a statement",
        source: |n| {
            format!(
                "let y = {}\nprint(y)\n",
                nest(n, "{ let a = ", "1", "\n a }")
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "branches",
        source: |n| {
            format!(
                "let y = {}\nprint(y)\n",
                nest(n, "if true { ", "1", " } else { 0 }")
            )
        },
        deepest: 511,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "conditions",
        source: |n| {
            format!(
                "let y = {}\nprint(y)\n",
                nest(n, "if ", "true", " { true } else { false }")
            )
        },
        deepest: 1022,
        outcome: Outcome::Prints("true"),
    },
    Shape {
        name: "else if",
        source: |n| {
            format!(
                "let y = if false {{ 0 }}{} else {{ 1 }}\nprint(y)\n",
                " else if false { 0 }".repeat(n)
            )
        },
        deepest: 1021,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "match arms",
        source: |n| {
            format!(
                "let y = {}\nprint(y)\n",
                nest(n, "match 1 { _ => ", "1", " }")
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "match scrutinees",
        source: |n| {
            format!(
                "let y = {}\nprint(y)\n",
                nest(n, "match ", "1", " { _ => 1 }")
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "minus signs",
        source: |n| format!("let y = {}1\nprint(y)\n", "-".repeat(n)),
        deepest: 1023,
        outcome: Outcome::Prints("-1"),
    },
    Shape {
        name: "negations",
        source: |n| format!("let y = {}true\nprint(y)\n", "!".repeat(n)),
        deepest: 1023,
        outcome: Outcome::Prints("false"),
    },
    Shape {
        name: "loops",
        source: |n| nest(n, "for x in [1] {\n", "print(x)\n", "}\n"),
        deepest: 1021,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "record literals",
        source: |n| {
            format!(
                "record R {{\n    a: R\n}}\nfn g(r: R) -> R {{\n    {}\n}}\nprint(1)\n",
                nest(n, "R { a: ", "r", " }")
            )
        },
        deepest: 1022,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "constructors and their patterns",
        source: |n| {
            format!(
                "let v = {}\nlet y = match v {{\n    {} => a\n    _ => 0\n}}\nprint(y)\n",
                nest(n, "Some(", "7", ")"),
                nest(n, "Some(", "a", ")")
            )
        },
        deepest: 511,
        outcome: Outcome::Prints("7"),
    },
];

/// Types: an arrow after a generic type is added above a type that is
/// already built, like a link of a chain.
pub const TYPES: &[Shape] = &[
    Shape {
        name: "generic types",
        source: |n| {
            format!(
                "fn f(x: {}) -> Int {{\n    1\n}}\nprint(1)\n",
                nest(n, "List<", "Int", ">")
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "arrows",
        source: |n| {
            format!(
                "fn f(x: {}Int) -> Int {{\n    1\n}}\nprint(1)\n",
                "Int -> ".repeat(n)
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "arrows after generic types",
        source: |n| {
            format!(
                "fn f(x: {}) -> Int {{\n    1\n}}\nprint(1)\n",
                nest(n, "List<", "Int", " -> Int>")
            )
        },
        deepest: 511,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "tuple types",
        source: |n| {
            format!(
                "fn f(x: {}) -> Int {{\n    1\n}}\nprint(1)\n",
                nest(n, "(Int, ", "Int", ")")
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
];

/// Shapes whose deepest program takes the type checker tens of seconds in a
/// debug build: the types in them are as deep as the tree.
pub const SLOW: &[Shape] = &[
    Shape {
        name: "lambdas",
        source: |n| format!("let y = {}1\nprint(1)\n", "|a| ".repeat(n)),
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "calls of a lambda that returns a lambda",
        source: |n| {
            format!(
                "let g = {}1\nlet y = g{}\nprint(y)\n",
                "|| ".repeat(n),
                "()".repeat(n)
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "lists",
        source: |n| format!("let y = {}\nprint(1)\n", nest(n, "[", "1", "]")),
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "tuples",
        source: |n| format!("let y = {}\nprint(1)\n", nest(n, "(1, ", "1", ")")),
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
    Shape {
        name: "tuple patterns",
        source: |n| {
            format!(
                "let {} = {}\nprint(b)\n",
                nest(n, "(a, ", "b", ")"),
                nest(n, "(1, ", "1", ")")
            )
        },
        deepest: 1023,
        outcome: Outcome::Prints("1"),
    },
];
