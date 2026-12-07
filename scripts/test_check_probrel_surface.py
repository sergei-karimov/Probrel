#!/usr/bin/env python3

from __future__ import annotations

import contextlib
import io
import pathlib
import subprocess
import tempfile
import unittest

from check_probrel_surface import (
    CANONICAL_EN,
    CANONICAL_RU,
    SHORT_DESCRIPTION,
    audit,
    audit_positioning,
    broken_relative_links,
    forbidden_outside_non_goals,
    main,
    readme_sync_violations,
)

START = "<!-- non-goals:start -->"
END = "<!-- non-goals:end -->"
FENCE = "`" * 3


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


class PositioningAuditTest(unittest.TestCase):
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

    # forbidden words

    def test_forbidden_word_outside_markers_is_reported(self):
        violations = forbidden_outside_non_goals("Probrel uses the GPU.\n", "README.md")
        self.assertEqual(len(violations), 1)
        self.assertIn("README.md", violations[0])
        self.assertIn("GPU", violations[0])

    def test_forbidden_word_is_case_insensitive(self):
        for text in ("a gpu here", "it is Production-Ready", "язык ОБЩЕГО НАЗНАЧЕНИЯ"):
            with self.subTest(text=text):
                self.assertEqual(len(forbidden_outside_non_goals(text, "x.md")), 1)

    def test_forbidden_word_inside_markers_is_allowed(self):
        text = f"intro\n{START}\n- no GPU, no NUTS\n{END}\nouter\n"
        self.assertEqual(forbidden_outside_non_goals(text, "x.md"), [])

    def test_forbidden_word_in_code_block_or_table_outside_markers_is_reported(self):
        table = "| Stan | mature NUTS |\n"
        code = f"{FENCE}text\nrun on GPU\n{FENCE}\n"
        self.assertEqual(len(forbidden_outside_non_goals(table, "x.md")), 1)
        self.assertEqual(len(forbidden_outside_non_goals(code, "x.md")), 1)

    def test_forbidden_word_requires_word_boundaries(self):
        self.assertEqual(forbidden_outside_non_goals("in a NUTSHELL, GPUs", "x.md"), [])
        self.assertEqual(len(forbidden_outside_non_goals("Stan (NUTS) here", "x.md")), 1)

    def test_forbidden_phrase_split_across_lines_is_reported(self):
        violations = forbidden_outside_non_goals("язык общего\nназначения\n", "x.md")
        self.assertEqual(len(violations), 1, violations)
        self.assertIn("x.md:1", violations[0])

    def test_forbidden_phrase_without_hyphen_is_reported(self):
        for text in ("a general purpose tool", "production ready", "AI safe"):
            with self.subTest(text=text):
                self.assertEqual(len(forbidden_outside_non_goals(text, "x.md")), 1)

    def test_forbidden_russian_phrase_in_inflected_form_is_reported(self):
        for text in ("язык готов к продакшну", "система готова к продакшну", "готовый к продакшну"):
            with self.subTest(text=text):
                self.assertEqual(len(forbidden_outside_non_goals(text, "x.md")), 1)

    def test_forbidden_word_followed_by_hyphen_is_reported(self):
        for text in ("NUTS-based sampler", "GPU-accelerated"):
            with self.subTest(text=text):
                self.assertEqual(len(forbidden_outside_non_goals(text, "x.md")), 1)

    def test_forbidden_phrase_split_by_a_marker_is_not_joined(self):
        text = f"общего\n{START}\n- x\n{END}\nназначения\n"
        self.assertEqual(forbidden_outside_non_goals(text, "x.md"), [])

    def test_unbalanced_markers_are_reported(self):
        for text in (f"{START}\nopen\n", f"close\n{END}\n", f"{START}\n{START}\n{END}\n"):
            with self.subTest(text=text):
                violations = forbidden_outside_non_goals(text, "x.md")
                self.assertTrue(any("marker" in v for v in violations), violations)

    # README sync

    def test_sync_reports_heading_level_mismatch(self):
        english = "# A\n## B\n## C\n"
        russian = "# А\n## Б\n### В\n"
        self.assertTrue(any("heading" in v for v in readme_sync_violations(english, russian)))

    def test_sync_reports_code_block_difference(self):
        english = f"# A\n{FENCE}bash\ncargo build\n{FENCE}\n"
        russian = f"# А\n{FENCE}bash\ncargo built\n{FENCE}\n"
        self.assertTrue(any("code block" in v for v in readme_sync_violations(english, russian)))

    def test_sync_reports_version_difference(self):
        violations = readme_sync_violations("# A\nversion 0.2.1\n", "# А\nверсия 0.2.0\n")
        self.assertTrue(any("version" in v for v in violations), violations)

    def test_sync_reports_non_goals_item_count_difference(self):
        english = f"# A\n{START}\n- one\n- two\n- three\n{END}\n"
        russian = f"# А\n{START}\n- один\n- два\n{END}\n"
        violations = readme_sync_violations(english, russian)
        self.assertTrue(any("non-goals" in v for v in violations), violations)

    def test_sync_accepts_translated_prose(self):
        english = f"# Probrel\nA model.\n## Run\n{FENCE}bash\ncargo build\n{FENCE}\nVersion 0.2.1.\n"
        russian = f"# Probrel\nМодель.\n## Запуск\n{FENCE}bash\ncargo build\n{FENCE}\nВерсия 0.2.1.\n"
        self.assertEqual(readme_sync_violations(english, russian), [])

    def test_sync_ignores_headings_and_versions_inside_code_blocks(self):
        english = f"# A\n{FENCE}\n# comment 1.2.3\n{FENCE}\n"
        self.assertEqual(readme_sync_violations(english, english), [])

    def test_sync_reports_two_part_and_prefixed_version_difference(self):
        for english, russian in (
            ("# A\nRust 1.85\n", "# А\nRust 1.90\n"),
            ("# A\nsee v0.3.0\n", "# А\nсм.\n"),
        ):
            with self.subTest(english=english):
                violations = readme_sync_violations(english, russian)
                self.assertTrue(any("version" in v for v in violations), violations)

    def test_sync_reports_inline_command_difference(self):
        for english, russian in (
            ("# A\n| `probrel run FILE --json` | x |\n", "# А\n| `probrel run FILE` | x |\n"),
            ("# A\nflags `--fuel` and `--max-depth`\n", "# А\nфлаги `--fuel`\n"),
            ("# A\nRun `probrel fmt FILE`.\n", "# А\nЗапуск.\n"),
            ("# A\nRun `cargo test`.\n", "# А\nЗапуск `cargo build`.\n"),
        ):
            with self.subTest(english=english):
                violations = readme_sync_violations(english, russian)
                self.assertTrue(any("command" in v for v in violations), violations)

    def test_sync_ignores_inline_code_that_is_not_a_command(self):
        english = "# A\nThe `Dist<T>` value and `Enumerate`.\n"
        russian = "# А\nЗначение `Dist<T>`.\n"
        self.assertEqual(readme_sync_violations(english, russian), [])

    # links

    def test_broken_link_is_reported(self):
        self.write("docs/existing_dir/x.md", "")
        page = self.write("README.md", "[a](docs/missing.md) [b](docs/existing_dir)\n")
        violations = broken_relative_links(self.root, [page])
        self.assertEqual(len(violations), 1)
        self.assertIn("docs/missing.md", violations[0])

    def test_link_anchor_and_external_links_are_ignored_but_file_part_is_checked(self):
        self.write("docs/ok.md", "")
        page = self.write(
            "docs/page.md",
            "[a](#top) [b](https://example.org/x.md) [c](mailto:x@example.org) "
            "[d](ok.md#a) [e](gone.md#b)\n",
        )
        violations = broken_relative_links(self.root, [page])
        self.assertEqual(len(violations), 1)
        self.assertIn("gone.md", violations[0])

    def test_links_inside_historical_docs_are_not_checked(self):
        page = self.write("docs/superpowers/plans/old.md", "[a](missing.md)\n")
        self.assertEqual(broken_relative_links(self.root, [page]), [])

    def test_links_inside_code_blocks_are_not_checked(self):
        page = self.write("README.md", f"{FENCE}\n[a](missing.md)\n{FENCE}\n")
        self.assertEqual(broken_relative_links(self.root, [page]), [])

    # canonical surfaces

    def write_repository(self, canonical: bool) -> list[pathlib.Path]:
        english = CANONICAL_EN if canonical else "Probrel is a language."
        russian = CANONICAL_RU if canonical else "Probrel — язык."
        short = SHORT_DESCRIPTION if canonical else "Probrel"
        return [
            self.write("README.md", f"# Probrel\n\n{english}\n"),
            self.write("README.ru.md", f"# Probrel\n\n{russian}\n"),
            self.write("docs/why-probrel.md", "# Why\n"),
            self.write("docs/comparison.md", "# Comparison\n"),
            self.write(
                "Cargo.toml",
                '[workspace]\nmembers = []\n\n[workspace.package]\n'
                f'version = "0.2.1"\ndescription = "{short}"\n\n[workspace.dependencies]\n',
            ),
            self.write(
                "crates/probrel-cli/src/main.rs",
                f'#[command(name = "probrel", version, about = "{short}")]\n',
            ),
        ]

    def test_canonical_sentences_and_short_description_are_required(self):
        paths = self.write_repository(canonical=False)
        violations = audit_positioning(self.root, paths)
        self.assertEqual(len(violations), 4, violations)
        for name in ("README.md", "README.ru.md", "Cargo.toml", "main.rs"):
            self.assertTrue(any(name in v for v in violations), (name, violations))

    def test_canonical_repository_passes(self):
        paths = self.write_repository(canonical=True)
        self.assertEqual(audit_positioning(self.root, paths), [])

    def test_canonical_sentence_may_wrap_across_lines(self):
        paths = self.write_repository(canonical=True)
        wrapped = CANONICAL_EN.replace(" for small,", "\nfor small,")
        self.write("README.md", f"# Probrel\n\n{wrapped}\n")
        self.assertEqual(audit_positioning(self.root, paths), [])

    def test_missing_positioning_page_is_reported(self):
        paths = self.write_repository(canonical=True)
        (self.root / "docs/comparison.md").unlink()
        violations = audit_positioning(self.root, paths)
        self.assertTrue(any("docs/comparison.md" in v for v in violations), violations)


    def test_main_runs_the_positioning_audit(self):
        self.write_repository(canonical=False)
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=self.root, check=True)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr), contextlib.redirect_stdout(io.StringIO()):
            status = main(self.root)
        self.assertEqual(status, 1)
        self.assertIn("canonical sentence is missing", stderr.getvalue())

if __name__ == "__main__":
    unittest.main()
