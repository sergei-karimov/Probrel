//! The seeded half of the determinism corpus of stage 2 spec § 5: for each
//! strategy, a program from `tests/determinism/` runs through the binary with a
//! fixed seed, and a hash of everything it prints is pinned.
//!
//! **What it protects.** The guarantee that the same seed prints the same bits on
//! macOS aarch64 and Linux x86_64 rests on construction — transcendental
//! functions go through pure-Rust `libm` (clippy.toml forbids the std methods),
//! the toolchain is pinned in `rust-toolchain.toml`. The programs print floats
//! in full (shortest round-trip form), so one ulp anywhere in a sampler, a
//! density, a weight or an acceptance test changes the hash. The hashes are
//! pinned on the development machine (macOS aarch64) and must pass unchanged in
//! CI (Linux x86_64); a mismatch on one platform means the construction broke
//! somewhere. A deliberate change of a sampler changes the hashes too: then the
//! failure prints the new output, and the new hash goes in with the reason.
//!
//! The bit corpus of the functions themselves is in
//! `crates/probrel-machine/src/libm_corpus.rs`.

use std::path::Path;
use std::process::Command;

const SEED: &str = "7";

/// `(program, FNV-1a 64 of its stdout)`, pinned on macOS aarch64.
const PINNED: [(&str, u64); 5] = [
    ("forward", 0x1f6b_a2f6_9485_463d),
    ("importance", 0xc3c3_30cc_d6f8_61dd),
    ("enumerate", 0xc0f2_805e_63f0_243c),
    ("mh", 0x10a9_18e7_d681_fd79),
    ("smc", 0x628f_939e_5aca_3f09),
];

/// FNV-1a, 64 bits: written out here so that the pinned values depend on
/// nothing but these few lines.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
fn fnv1a_is_the_reference_function() {
    // Published test vectors of FNV-1a 64.
    assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn seeded_infer_prints_the_pinned_bits_for_every_strategy() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/determinism");
    let mut failures = Vec::new();
    for (name, want) in PINNED {
        let path = dir.join(format!("{name}.probrel"));
        let out = Command::new(env!("CARGO_BIN_EXE_probrel"))
            .args(["run", path.to_str().expect("utf-8 path"), "--seed", SEED])
            .output()
            .expect("run probrel");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{name}: {stderr}");
        let got = fnv1a(&out.stdout);
        if got != want {
            failures.push(format!(
                "{name}: hash {got:#018x}, pinned {want:#018x}; output:\n{}",
                String::from_utf8_lossy(&out.stdout)
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
