//! Every error code is declared through the registry (plan-6 spec § 3.1).
//!
//! The macro generates a constant and its registry entry from one line, so those two
//! cannot drift. What it cannot see is a code declared around it — a bare
//! `pub const X: &str = "P0999"` somewhere, or a code written as a literal at the
//! place it is raised. This test closes that hole by reading the sources, and it is
//! the one check in the conformance frame that rests on a convention rather than on
//! the types. It says so out loud because a reader deserves to know which guarantees
//! are held by the compiler and which by a grep.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Every `Pxxxx` code the registries declare.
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

/// Every `"Pxxxx"` literal that appears in a crate's `src/`, with the file it is in.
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

/// The `Pdddd` strings in a source file: a quote, `P`, four digits, a quote.
fn extract_codes(text: &str) -> Vec<String> {
    let bytes: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for i in 0..bytes.len() {
        if bytes[i] != '"' || i + 6 >= bytes.len() {
            continue;
        }
        if bytes[i + 1] != 'P' {
            continue;
        }
        let digits: String = bytes[i + 2..i + 6].iter().collect();
        if digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()) && bytes[i + 6] == '"' {
            out.push(format!("P{digits}"));
        }
    }
    out
}

#[test]
fn every_code_in_the_sources_is_in_a_registry() {
    let registered = registered();
    let mut unregistered: Vec<String> = Vec::new();
    for (code, path) in literals_in_sources() {
        // Host codes (P9xxx) are not language codes; the facade's own registry test
        // checks them against `probrel::host_codes`.
        if code.starts_with("P9") {
            continue;
        }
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

#[test]
fn every_registered_code_uses_the_probrel_prefix() {
    for code in registered() {
        assert!(
            code.len() == 5
                && code.starts_with('P')
                && code[1..].chars().all(|c| c.is_ascii_digit()),
            "diagnostic code must use P followed by four digits: {code}"
        );
    }
}

/// Codes added after the rename of 0.2: they never had a `K` form.
const NEWER_THAN_THE_RENAME: [&str; 3] = ["P0207", "P0208", "P0404"];

#[test]
fn every_registered_code_has_one_legacy_mapping() {
    let guide_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("docs/migration/0.2-rename.md");
    let guide = std::fs::read_to_string(&guide_path)
        .unwrap_or_else(|error| panic!("read {}: {error}", guide_path.display()));
    let registered = registered();
    let expected: BTreeSet<String> = registered
        .iter()
        .filter(|code| !NEWER_THAN_THE_RENAME.contains(code))
        .map(|code| (*code).to_owned())
        .collect();
    let mut mapped = BTreeSet::new();

    for line in guide.lines() {
        let columns: Vec<&str> = line.split('|').map(str::trim).collect();
        if columns.len() < 4 {
            continue;
        }
        let legacy = columns[1];
        let current = columns[2];
        let is_legacy_code = legacy.len() == 5
            && legacy.starts_with('K')
            && legacy[1..].chars().all(|c| c.is_ascii_digit());
        let is_current_code = current.len() == 5
            && current.starts_with('P')
            && current[1..].chars().all(|c| c.is_ascii_digit());
        if !is_legacy_code && !is_current_code {
            continue;
        }

        assert!(is_legacy_code, "invalid legacy mapping code: {legacy}");
        assert!(is_current_code, "invalid Probrel mapping code: {current}");
        assert_eq!(
            &legacy[1..],
            &current[1..],
            "diagnostic number changed in migration mapping"
        );
        assert!(
            registered.contains(current),
            "migration table contains unknown code {current}"
        );
        assert!(
            mapped.insert(current.to_owned()),
            "migration table contains duplicate code {current}"
        );
    }

    assert_eq!(
        mapped, expected,
        "migration table does not cover the registry"
    );
    assert!(!registered.contains("P0511"), "retired P0511 was reused");
    let retired_legacy = ["K", "0511"].concat();
    assert!(
        guide
            .lines()
            .any(|line| line.contains(&retired_legacy)
                && line.to_ascii_lowercase().contains("retired")),
        "migration guide must document {retired_legacy} as retired"
    );
}

/// The registries agree with themselves: no code listed twice anywhere, and no name
/// twice **within** a registry. A duplicated code would make one of its witnesses
/// unreachable.
///
/// Across registries a name may repeat, and one does: `TOO_DEEP` is `P0012` in the
/// parser and `P0509` for a nested `infer`. They live in different modules and mean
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
/// purpose (P0511) or a code someone forgot to declare. The test names the gaps it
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
    // Numbering is grouped by hundreds — P00xx syntax, P01–04xx checking, P05xx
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
                "группа P{group:02}xx: коды в группе начинаются с P{expected:04}, а \
                 наименьший найденный — P{min:04}"
            );
        }
        for pair in in_group.windows(2) {
            for missing in (pair[0] + 1)..pair[1] {
                gaps.push(format!("P{missing:04}"));
            }
        }
    }
    assert_eq!(
        gaps,
        vec!["P0005", "P0006", "P0007", "P0008", "P0009", "P0511"],
        "неожиданный пропуск в нумерации кодов"
    );
}
