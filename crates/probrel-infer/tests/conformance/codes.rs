//! Every error code is declared through the registry (plan-6 spec § 3.1).
//!
//! The macro generates a constant and its registry entry from one line, so those two
//! cannot drift. What it cannot see is a code declared around it — a bare
//! `pub const X: &str = "K0999"` somewhere, or a code written as a literal at the
//! place it is raised. This test closes that hole by reading the sources, and it is
//! the one check in the conformance frame that rests on a convention rather than on
//! the types. It says so out loud because a reader deserves to know which guarantees
//! are held by the compiler and which by a grep.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Every `Kxxxx` code the registries declare.
fn registered() -> BTreeSet<&'static str> {
    probrel_syntax::codes::ALL
        .iter()
        .chain(probrel_types::codes::ALL)
        .chain(probrel_machine::codes::ALL)
        .map(|(code, _)| *code)
        .collect()
}

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("crates")
}

/// Every `"Kxxxx"` literal that appears in a crate's `src/`, with the file it is in.
///
/// Only `src/`: the check is "a code the implementation uses is in the registry",
/// and a test naming a code it expects (in `tests/`), or a literal in `examples/`
/// or `benches/`, is not the implementation.
fn literals_in_sources() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut stack: Vec<PathBuf> = std::fs::read_dir(crates_dir())
        .expect("read crates dir")
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| path.is_dir())
        .map(|krate| krate.join("src"))
        .filter(|src| src.is_dir())
        .collect();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("read src dir") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read source");
            for code in extract_codes(&text) {
                found.push((code, path.clone()));
            }
        }
    }
    found
}

/// The `Kdddd` strings in a source file: a quote, `K`, four digits, a quote.
fn extract_codes(text: &str) -> Vec<String> {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for i in 0..bytes.len() {
        if bytes[i] != '"' || i + 6 >= bytes.len() {
            continue;
        }
        if bytes[i + 1] != 'K' {
            continue;
        }
        let digits: String = bytes[i + 2..i + 6].iter().collect();
        if digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()) && bytes[i + 6] == '"' {
            out.push(format!("K{digits}"));
        }
    }
    out
}

#[test]
fn every_code_in_the_sources_is_in_a_registry() {
    let registered = registered();
    let mut unregistered: Vec<String> = Vec::new();
    for (code, path) in literals_in_sources() {
        if !registered.contains(code.as_str()) {
            unregistered.push(format!("{code} в {}", path.display()));
        }
    }
    unregistered.sort();
    unregistered.dedup();
    assert!(
        unregistered.is_empty(),
        "коды, объявленные в обход регистра — их не увидит конформная матрица:\n{}",
        unregistered.join("\n")
    );
}

/// The registries agree with themselves: no code listed twice anywhere, and no name
/// twice **within** a registry. A duplicated code would make one of its witnesses
/// unreachable.
///
/// Across registries a name may repeat, and one does: `TOO_DEEP` is `K0012` in the
/// parser and `K0509` for a nested `infer`. They live in different modules and mean
/// different things, so the first version of this test — which required names to be
/// distinct globally — was wrong about the code rather than the other way round.
#[test]
fn the_registries_have_no_duplicates() {
    let registries: [(&str, &[(&str, &str)]); 3] = [
        ("probrel-syntax", probrel_syntax::codes::ALL),
        ("probrel-types", probrel_types::codes::ALL),
        ("probrel-machine", probrel_machine::codes::ALL),
    ];
    let mut all: Vec<(&str, &str)> = Vec::new();
    for (crate_name, registry) in registries {
        let names: BTreeSet<&str> = registry.iter().map(|(_, n)| *n).collect();
        assert_eq!(
            names.len(),
            registry.len(),
            "{crate_name}: имя кода объявлено дважды"
        );
        all.extend_from_slice(registry);
    }
    let codes: BTreeSet<&str> = all.iter().map(|(c, _)| *c).collect();
    assert_eq!(codes.len(), all.len(), "код объявлен дважды: {all:?}");
}

/// The numbering has no accidental gaps: a missing number is either retired on
/// purpose (K0511) or a code someone forgot to declare. The test names the gaps it
/// finds so the reader decides which, rather than leaving the question unasked.
///
/// This only sees a gap **between** two codes that are both registered, plus — via
/// the minimum-of-group check below — a gap at the **start** of a group. A gap at
/// the **end** of a group (the last number a group would otherwise reach, never
/// declared) is invisible to it: nothing here knows where a group is supposed to
/// stop. That gap is caught by `every_code_in_the_sources_is_in_a_registry` instead:
/// a code removed from the registry but still raised somewhere shows up there as a
/// literal with no registry entry.
#[test]
fn the_only_gap_in_the_numbering_is_the_retired_code() {
    let codes = registered();
    let numbers: Vec<u32> = codes
        .iter()
        .map(|c| c[1..].parse().expect("four digits"))
        .collect();
    // Numbering is grouped by hundreds — K00xx syntax, K01–04xx checking, K05xx
    // runtime — so gaps are looked for inside a group, not across the groups.
    let mut gaps = Vec::new();
    for group in [0, 1, 2, 3, 4, 5] {
        let mut in_group: Vec<u32> = numbers
            .iter()
            .copied()
            .filter(|n| n / 100 == group)
            .collect();
        in_group.sort_unstable();
        if let Some(&min) = in_group.first() {
            let expected = group * 100 + 1;
            assert_eq!(
                min, expected,
                "группа K{group:02}xx: коды в группе начинаются с K{expected:04}, а \
                 наименьший найденный — K{min:04}"
            );
        }
        for pair in in_group.windows(2) {
            for missing in (pair[0] + 1)..pair[1] {
                gaps.push(format!("K{missing:04}"));
            }
        }
    }
    assert_eq!(
        gaps,
        vec!["K0005", "K0006", "K0007", "K0008", "K0009", "K0511"],
        "неожиданный пропуск в нумерации кодов"
    );
}
