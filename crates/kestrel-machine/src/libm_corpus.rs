//! The bit corpus of stage 2 spec § 5: `to_bits()` of every transcendental
//! function Kestrel computes, on a fixed set of inputs that includes the
//! boundaries of § 4 (`0`, `-0.0`, `±inf`, subnormals, the largest finite, `1`
//! and its neighbours, the overflow and underflow edges of `exp`).
//!
//! **What it protects.** The guarantee that a seeded `infer` prints the same bits
//! on macOS aarch64 and Linux x86_64 rests on construction: both run the same
//! pure-Rust `libm` code (exact version, no `arch` feature), never the platform
//! math library. A finite corpus cannot prove that for all inputs; it catches
//! the construction breaking — a `libm` upgrade, the `arch` feature switched on,
//! a platform-specific branch, a std method slipping back in under `lgamma`. The
//! table is pinned on the development machine (macOS aarch64) and must pass
//! unchanged in CI (Linux x86_64); a mismatch on one platform means the bits are
//! no longer the same code's bits.
//!
//! A `NaN` result is pinned as `NaN`, not by its bits: the sign of a default `NaN`
//! is a property of the hardware (x86 sets it, aarch64 does not), and Kestrel
//! never lets a `NaN` reach a program value anyway (§ 3).
//!
//! It lives in the crate's unit tests rather than in `tests/`: one more
//! integration target is one more link for every mutant of the mutation gate.

use crate::num::lgamma;

/// Inputs for the one-argument functions.
const UNARY: [f64; 26] = [
    0.0,
    -0.0,
    f64::INFINITY,
    f64::NEG_INFINITY,
    5e-324,            // smallest subnormal
    f64::MIN_POSITIVE, // smallest normal
    1e-300,
    1e-10,
    0.3,
    0.5,
    0.9999999999999999, // 1 − ε/2
    1.0,
    1.0000000000000002, // 1 + ε
    2.0,
    10.0,
    709.782712893384, // largest x with finite exp(x)
    710.0,
    -745.1332191019411, // smallest x with exp(x) > 0
    -746.0,
    1e300,
    f64::MAX,
    -1e-10,
    -0.5,
    -1.0,
    -2.0,
    -f64::MAX,
];

/// Inputs for `lgamma`, which is defined here only for `x > 0` (§ 4.1).
const LGAMMA: [f64; 21] = [
    5e-324,
    f64::MIN_POSITIVE,
    1e-300,
    1e-10,
    0.3,
    0.5,
    0.9999999999999999,
    1.0,
    1.0000000000000002,
    1.5,
    2.0,
    2.5,
    10.0,
    100.5,
    171.6,
    1e7,
    1e8,
    1.5e8, // past the switch to Stirling's series
    1e300,
    f64::MAX,
    f64::INFINITY,
];

/// `(x, y)` for `pow`: the special cases § 4.2 fixes, the `NaN` case it turns
/// into an error, and ordinary points (the `Poisson` envelope's `r^d`).
const POW: [(f64, f64); 30] = [
    (2.0, 0.0),
    (f64::INFINITY, -0.0),
    (f64::NEG_INFINITY, 0.0),
    (1.0, f64::INFINITY),
    (1.0, -7.5),
    (-1.0, f64::INFINITY),
    (-1.0, f64::NEG_INFINITY),
    (0.0, -3.0),
    (-0.0, -3.0),
    (0.0, -2.0),
    (-0.0, -2.0),
    (-0.0, -0.5),
    (2.0, f64::INFINITY),
    (0.5, f64::INFINITY),
    (2.0, f64::NEG_INFINITY),
    (f64::NEG_INFINITY, 3.0),
    (f64::NEG_INFINITY, 2.0),
    (f64::NEG_INFINITY, -3.0),
    (-2.0, 3.0),
    (-8.0, 1.0 / 3.0),
    (2.0, 0.5),
    (10.0, -300.0),
    (2.0, 1024.0),
    (2.0, -1075.0),
    (0.3, 2.5),
    (1.0000000000000002, 1e16),
    (0.9, 50.0),
    (0.75, 374281.0),
    (5e-324, 0.5),
    (f64::MAX, 0.5),
];

fn bits(y: f64) -> String {
    if y.is_nan() {
        "NaN".to_string()
    } else {
        format!("{:#018x}", y.to_bits())
    }
}

/// One line per evaluation: `name(input) = bits`.
fn corpus() -> Vec<String> {
    type Unary = (&'static str, fn(f64) -> f64);
    let unary: [Unary; 6] = [
        ("exp", libm::exp),
        ("log", libm::log),
        ("log1p", libm::log1p),
        ("expm1", libm::expm1),
        ("log2", libm::log2),
        ("log10", libm::log10),
    ];
    let mut lines = Vec::new();
    for (name, f) in unary {
        for x in UNARY {
            lines.push(format!("{name}({x:?}) = {}", bits(f(x))));
        }
    }
    for x in LGAMMA {
        lines.push(format!("lgamma({x:?}) = {}", bits(lgamma(x))));
    }
    for (x, y) in POW {
        lines.push(format!("pow({x:?}, {y:?}) = {}", bits(libm::pow(x, y))));
    }
    lines
}

/// Pinned on macOS aarch64 with `libm` 0.2.16 (no `arch`) and Rust 1.97.1.
const PINNED: &str = "\
exp(0.0) = 0x3ff0000000000000
exp(-0.0) = 0x3ff0000000000000
exp(inf) = 0x7ff0000000000000
exp(-inf) = 0x0000000000000000
exp(5e-324) = 0x3ff0000000000000
exp(2.2250738585072014e-308) = 0x3ff0000000000000
exp(1e-300) = 0x3ff0000000000000
exp(1e-10) = 0x3ff000000006df38
exp(0.3) = 0x3ff599058c8c1a96
exp(0.5) = 0x3ffa61298e1e069c
exp(0.9999999999999999) = 0x4005bf0a8b145769
exp(1.0) = 0x4005bf0a8b14576a
exp(1.0000000000000002) = 0x4005bf0a8b14576b
exp(2.0) = 0x401d8e64b8d4ddae
exp(10.0) = 0x40d5829dcf950560
exp(709.782712893384) = 0x7fefffffffffff2a
exp(710.0) = 0x7ff0000000000000
exp(-745.1332191019411) = 0x0000000000000001
exp(-746.0) = 0x0000000000000000
exp(1e300) = 0x7ff0000000000000
exp(1.7976931348623157e308) = 0x7ff0000000000000
exp(-1e-10) = 0x3feffffffff24190
exp(-0.5) = 0x3fe368b2fc6f960a
exp(-1.0) = 0x3fd78b56362cef38
exp(-2.0) = 0x3fc152aaa3bf81cc
exp(-1.7976931348623157e308) = 0x0000000000000000
log(0.0) = 0xfff0000000000000
log(-0.0) = 0xfff0000000000000
log(inf) = 0x7ff0000000000000
log(-inf) = NaN
log(5e-324) = 0xc0874385446d71c3
log(2.2250738585072014e-308) = 0xc086232bdd7abcd2
log(1e-300) = 0xc085963447f87fb5
log(1e-10) = 0xc037069e2aa2aa5b
log(0.3) = 0xbff34378fcbda721
log(0.5) = 0xbfe62e42fefa39ef
log(0.9999999999999999) = 0xbca0000000000000
log(1.0) = 0x0000000000000000
log(1.0000000000000002) = 0x3cafffffffffffff
log(2.0) = 0x3fe62e42fefa39ef
log(10.0) = 0x40026bb1bbb55516
log(709.782712893384) = 0x401a428494faf1b1
log(710.0) = 0x401a42d4d1ff8154
log(-745.1332191019411) = NaN
log(-746.0) = NaN
log(1e300) = 0x4085963447f87fb5
log(1.7976931348623157e308) = 0x40862e42fefa39ef
log(-1e-10) = NaN
log(-0.5) = NaN
log(-1.0) = NaN
log(-2.0) = NaN
log(-1.7976931348623157e308) = NaN
log1p(0.0) = 0x0000000000000000
log1p(-0.0) = 0x8000000000000000
log1p(inf) = 0x7ff0000000000000
log1p(-inf) = NaN
log1p(5e-324) = 0x0000000000000001
log1p(2.2250738585072014e-308) = 0x0010000000000000
log1p(1e-300) = 0x01a56e1fc2f8f359
log1p(1e-10) = 0x3ddb7cdfd9d1d693
log1p(0.3) = 0x3fd0ca937be1b9dc
log1p(0.5) = 0x3fd9f323ecbf984c
log1p(0.9999999999999999) = 0x3fe62e42fefa39ef
log1p(1.0) = 0x3fe62e42fefa39ef
log1p(1.0000000000000002) = 0x3fe62e42fefa39f0
log1p(2.0) = 0x3ff193ea7aad030a
log1p(10.0) = 0x40032ee3b77f374c
log1p(709.782712893384) = 0x401a43f5a6e6b0c2
log1p(710.0) = 0x401a4445c70632f8
log1p(-745.1332191019411) = NaN
log1p(-746.0) = NaN
log1p(1e300) = 0x4085963447f87fb5
log1p(1.7976931348623157e308) = 0x40862e42fefa39ef
log1p(-1e-10) = 0xbddb7cdfd9dda4e3
log1p(-0.5) = 0xbfe62e42fefa39ef
log1p(-1.0) = 0xfff0000000000000
log1p(-2.0) = NaN
log1p(-1.7976931348623157e308) = NaN
expm1(0.0) = 0x0000000000000000
expm1(-0.0) = 0x8000000000000000
expm1(inf) = 0x7ff0000000000000
expm1(-inf) = 0xbff0000000000000
expm1(5e-324) = 0x0000000000000001
expm1(2.2250738585072014e-308) = 0x0010000000000000
expm1(1e-300) = 0x01a56e1fc2f8f359
expm1(1e-10) = 0x3ddb7cdfd9dda4e3
expm1(0.3) = 0x3fd6641632306a56
expm1(0.5) = 0x3fe4c2531c3c0d38
expm1(0.9999999999999999) = 0x3ffb7e151628aed1
expm1(1.0) = 0x3ffb7e151628aed2
expm1(1.0000000000000002) = 0x3ffb7e151628aed6
expm1(2.0) = 0x40198e64b8d4ddae
expm1(10.0) = 0x40d5825dcf950560
expm1(709.782712893384) = 0x7fefffffffffff2a
expm1(710.0) = 0x7ff0000000000000
expm1(-745.1332191019411) = 0xbff0000000000000
expm1(-746.0) = 0xbff0000000000000
expm1(1e300) = 0x7ff0000000000000
expm1(1.7976931348623157e308) = 0x7ff0000000000000
expm1(-1e-10) = 0xbddb7cdfd9d1d693
expm1(-0.5) = 0xbfd92e9a0720d3ec
expm1(-1.0) = 0xbfe43a54e4e98864
expm1(-2.0) = 0xbfebab5557101f8d
expm1(-1.7976931348623157e308) = 0xbff0000000000000
log2(0.0) = 0xfff0000000000000
log2(-0.0) = 0xfff0000000000000
log2(inf) = 0x7ff0000000000000
log2(-inf) = NaN
log2(5e-324) = 0xc090c80000000000
log2(2.2250738585072014e-308) = 0xc08ff00000000000
log2(1e-300) = 0xc08f24a09f1a8b89
log2(1e-10) = 0xc0409c1165ec0627
log2(0.3) = 0xbffbca9c6f53897b
log2(0.5) = 0xbff0000000000000
log2(0.9999999999999999) = 0xbca71547652b82fe
log2(1.0) = 0x0000000000000000
log2(1.0000000000000002) = 0x3cb71547652b82fd
log2(2.0) = 0x3ff0000000000000
log2(10.0) = 0x400a934f0979a371
log2(709.782712893384) = 0x4022f14588b1f44a
log2(710.0) = 0x4022f17f69e84b95
log2(-745.1332191019411) = NaN
log2(-746.0) = NaN
log2(1e300) = 0x408f24a09f1a8b89
log2(1.7976931348623157e308) = 0x4090000000000000
log2(-1e-10) = NaN
log2(-0.5) = NaN
log2(-1.0) = NaN
log2(-2.0) = NaN
log2(-1.7976931348623157e308) = NaN
log10(0.0) = 0xfff0000000000000
log10(-0.0) = 0xfff0000000000000
log10(inf) = 0x7ff0000000000000
log10(-inf) = NaN
log10(5e-324) = 0xc07434e6420f4374
log10(2.2250738585072014e-308) = 0xc0733a7146f72a42
log10(1e-300) = 0xc072c00000000000
log10(1e-10) = 0xc024000000000000
log10(0.3) = 0xbfe0bb6c34d81502
log10(0.5) = 0xbfd34413509f79ff
log10(0.9999999999999999) = 0xbc8bcb7b1526e50f
log10(1.0) = 0x0000000000000000
log10(1.0000000000000002) = 0x3c9bcb7b1526e50d
log10(2.0) = 0x3fd34413509f79ff
log10(10.0) = 0x3ff0000000000000
log10(709.782712893384) = 0x4006cf1ad7ce0276
log10(710.0) = 0x4006cf608981902a
log10(-745.1332191019411) = NaN
log10(-746.0) = NaN
log10(1e300) = 0x4072c00000000000
log10(1.7976931348623157e308) = 0x40734413509f79ff
log10(-1e-10) = NaN
log10(-0.5) = NaN
log10(-1.0) = NaN
log10(-2.0) = NaN
log10(-1.7976931348623157e308) = NaN
lgamma(5e-324) = 0x40874385446d71c3
lgamma(2.2250738585072014e-308) = 0x4086232bdd7abcd2
lgamma(1e-300) = 0x4085963447f87fb5
lgamma(1e-10) = 0x4037069e2aa26ae4
lgamma(0.3) = 0x3ff188637a6c4199
lgamma(0.5) = 0x3fe250d048e7a1b8
lgamma(0.9999999999999999) = 0x0000000000000000
lgamma(1.0) = 0x0000000000000000
lgamma(1.0000000000000002) = 0x0000000000000000
lgamma(1.5) = 0xbfbeeb95b094c180
lgamma(2.0) = 0x0000000000000000
lgamma(2.5) = 0x3fd2383e809a6808
lgamma(10.0) = 0x40299a8921a7f7d2
lgamma(100.5) = 0x407696f7f9481306
lgamma(171.6) = 0x40862d42454fa885
lgamma(10000000.0) = 0x41a205ad2abd2baf
lgamma(100000000.0) = 0x41d9f5765886a53a
lgamma(150000000.0) = 0x41e3ec19e9aa1408
lgamma(1e300) = 0x7ed017f38e7a1ab5
lgamma(1.7976931348623157e308) = 0x7ff0000000000000
lgamma(inf) = 0x7ff0000000000000
pow(2.0, 0.0) = 0x3ff0000000000000
pow(inf, -0.0) = 0x3ff0000000000000
pow(-inf, 0.0) = 0x3ff0000000000000
pow(1.0, inf) = 0x3ff0000000000000
pow(1.0, -7.5) = 0x3ff0000000000000
pow(-1.0, inf) = 0x3ff0000000000000
pow(-1.0, -inf) = 0x3ff0000000000000
pow(0.0, -3.0) = 0x7ff0000000000000
pow(-0.0, -3.0) = 0xfff0000000000000
pow(0.0, -2.0) = 0x7ff0000000000000
pow(-0.0, -2.0) = 0x7ff0000000000000
pow(-0.0, -0.5) = 0x7ff0000000000000
pow(2.0, inf) = 0x7ff0000000000000
pow(0.5, inf) = 0x0000000000000000
pow(2.0, -inf) = 0x0000000000000000
pow(-inf, 3.0) = 0xfff0000000000000
pow(-inf, 2.0) = 0x7ff0000000000000
pow(-inf, -3.0) = 0x8000000000000000
pow(-2.0, 3.0) = 0xc020000000000000
pow(-8.0, 0.3333333333333333) = NaN
pow(2.0, 0.5) = 0x3ff6a09e667f3bcd
pow(10.0, -300.0) = 0x01a56e1fc2f8f359
pow(2.0, 1024.0) = 0x7ff0000000000000
pow(2.0, -1075.0) = 0x0000000000000000
pow(0.3, 2.5) = 0x3fa93d32bceafc29
pow(1.0000000000000002, 1e16) = 0x40226c41b1a61c92
pow(0.9, 50.0) = 0x3f751c1fff764631
pow(0.75, 374281.0) = 0x0000000000000000
pow(5e-324, 0.5) = 0x1e60000000000000
pow(1.7976931348623157e308, 0.5) = 0x5fefffffffffffff
";

#[test]
fn transcendental_bits_are_pinned() {
    let got = corpus();
    let want: Vec<&str> = PINNED.lines().collect();
    let differing: Vec<String> = got
        .iter()
        .zip(want.iter().copied().chain(std::iter::repeat("<missing>")))
        .filter(|(g, w)| g.as_str() != *w)
        .map(|(g, w)| format!("  got  {g}\n  want {w}"))
        .collect();
    assert!(
        differing.is_empty() && got.len() == want.len(),
        "the libm corpus changed ({} of {} lines, {} pinned):\n{}\n\nfull table:\n{}",
        differing.len(),
        got.len(),
        want.len(),
        differing.join("\n"),
        got.join("\n")
    );
}
