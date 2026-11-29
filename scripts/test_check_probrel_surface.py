#!/usr/bin/env python3

from __future__ import annotations

import pathlib
import tempfile
import unittest

from check_probrel_surface import audit


class SurfaceAuditTest(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.temporary.name)

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def write(self, relative: str, text: str = "") -> pathlib.Path:
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return pathlib.Path(relative)

    def violations(self, paths: list[pathlib.Path]) -> str:
        return "\n".join(audit(self.root, paths))

    def test_rejects_legacy_product_name_in_any_case(self):
        legacy = "kes" + "trel"
        paths = [
            self.write("lower.txt", legacy),
            self.write("title.txt", legacy.title()),
            self.write("upper.txt", legacy.upper()),
        ]

        violations = self.violations(paths)

        self.assertIn("lower.txt", violations)
        self.assertIn("title.txt", violations)
        self.assertIn("upper.txt", violations)
        self.assertEqual(violations.count("legacy product name"), 3)

    def test_rejects_legacy_extension_in_a_filename_and_in_text(self):
        extension = "." + "ksr"
        paths = [
            self.write("examples/model" + extension, "let x = 1\n"),
            self.write("notes.txt", "rename *" + extension),
        ]

        violations = self.violations(paths)

        self.assertIn("forbidden path", violations)
        self.assertIn("legacy source extension", violations)

    def test_rejects_legacy_diagnostic_code(self):
        code = "K" + "0501"
        path = self.write("notes.txt", "diagnostic " + code)

        violations = self.violations([path])

        self.assertIn("legacy diagnostic code", violations)

    def test_rejects_legacy_diagnostic_code_in_a_filename(self):
        code = "K" + "0501"
        path = self.write("docs/errors/" + code + ".md")

        violations = self.violations([path])

        self.assertIn("forbidden path", violations)
        self.assertIn("legacy diagnostic code", violations)

    def test_allows_only_transition_documents_index_and_migration_guide(self):
        legacy = "kes" + "trel"
        forbidden = legacy.title() + " ." + "ksr K" + "0501"
        paths = [
            self.write(
                f"docs/superpowers/specs/2026-09-21-{legacy}-core-v0.1-design.md",
                forbidden,
            ),
            self.write(
                f"docs/superpowers/plans/2026-09-21-{legacy}-plan-1-syntax.md",
                forbidden,
            ),
            self.write("docs/superpowers/README.md", forbidden),
            self.write("docs/migration/0.2-rename.md", forbidden),
        ]

        self.assertEqual(audit(self.root, paths), [])

        future_paths = [
            self.write("docs/superpowers/specs/2026-12-01-current.md", forbidden),
            self.write("docs/superpowers/plans/2026-12-01-current.md", forbidden),
        ]
        violations = self.violations(future_paths)
        self.assertIn("specs/2026-12-01-current.md", violations)
        self.assertIn("plans/2026-12-01-current.md", violations)

    def test_allows_an_exact_historical_path_but_rejects_adjacent_legacy_prose(self):
        legacy = "kes" + "trel"
        historical_path = (
            "docs/superpowers/specs/2026-11-22-"
            + legacy
            + "-mutation-gate-local-design.md"
        )
        path = self.write(
            "docs/current.md",
            historical_path + "\n" + legacy.title() + " remains the current product\n",
        )

        violations = audit(self.root, [path])

        self.assertEqual(len(violations), 1)
        self.assertIn("legacy product name", violations[0])

    def test_rejects_historical_path_tokens_with_extra_path_characters(self):
        legacy = "kes" + "trel"
        spec = (
            "docs/superpowers/specs/2026-11-22-"
            + legacy
            + "-mutation-gate-local-design.md.bak"
        )
        checkout = "/Users/sergei/source/repos/" + legacy.title() + "-old"
        path = self.write("docs/current.md", spec + "\n" + checkout + "\n")

        violations = self.violations([path])

        self.assertIn("legacy product name", violations)

    def test_cli_migration_exceptions_require_exact_literals_and_counts(self):
        legacy = "kes" + "trel"
        extension = "." + "ksr"
        message = (
            "probrel: расширение `"
            + extension
            + "` принадлежит прежнему имени "
            + legacy.title()
            + "; переименуйте файл в `.probrel`"
        )
        main_path = self.write(
            "crates/probrel-cli/src/main.rs",
            'eprintln!("' + message + '");\n',
        )
        test_path = self.write(
            "crates/probrel-cli/tests/cli.rs",
            'const MESSAGE: &str = "'
            + message
            + '";\nlet legacy = "legacy'
            + extension
            + '";\nlet missing = "missing'
            + extension
            + '";\n',
        )

        self.assertEqual(audit(self.root, [main_path, test_path]), [])

        with (self.root / main_path).open("a", encoding="utf-8") as source:
            source.write('eprintln!("' + message + '");\n')
        violations = self.violations([main_path, test_path])
        self.assertIn("approved migration text count", violations)


if __name__ == "__main__":
    unittest.main()
