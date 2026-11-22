# Мутационный гейт — только локально: план

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** убрать из CI мутационные задания, которые не могут завершиться, и сделать
локальный прогон гейта записанным шагом процесса этапа.

**Architecture:** две правки YAML (удаление заданий) и три правки документации; код
крейтов, `scripts/mutation-gate.sh` и `docs/mutation-baseline.txt` (кроме одного
пункта шапки) не трогаются.

**Tech Stack:** GitHub Actions YAML, Markdown.

**Spec:** `docs/superpowers/specs/2026-11-22-kestrel-mutation-gate-local-design.md`

## Global Constraints

- Ветка `stage-2a-strings`; коммиты — до начала работы над этапом 2a.
- Тексты документации — на русском, в стиле окружающего текста.
- Режим гейта не меняется: `--jobs 1 --timeout 90`, `--test-package kestrel-machine --test-package kestrel-infer`, шесть файлов ядра.
- Старые спецификации (plan 6, plan 7, этап 2) и старые планы не редактируются.

## Review Focus

- Шапка `long-run.yml` после правки не должна упоминать мутантов как часть файла — иначе ревьюер решит, что задание потеряно случайно.
- Инструкция в дорожной карте должна быть исполнимой копированием: полная команда `cargo mutants`, а не «прогнать гейт».
- `--in-diff` берёт дифф относительно `main` (`git diff main...HEAD`), а не относительно предыдущего коммита.
- В `docs/conformance.md` и `docs/mutation-baseline.txt` не должно остаться обещания сквозного подтверждения «на раннере CI».
- `ci.yml` остаётся валидным YAML с единственным заданием `check`.

---

### Task 1: убрать мутационные задания из CI

**Files:**
- Modify: `.github/workflows/ci.yml` — удалить задание `mutants-diff` целиком вместе с предшествующим ему блоком комментариев («Третий уровень гейта…»).
- Modify: `.github/workflows/long-run.yml` — удалить задание `mutants` целиком (с комментариями внутри); переписать шапку файла.

- [ ] **Step 1: Удалить задание `mutants-diff` из `ci.yml`.** В шапку `ci.yml` добавить строку:
  `# Мутационного гейта в CI нет — он идёт локально, см. docs/superpowers/specs/2026-11-22-kestrel-mutation-gate-local-design.md.`
- [ ] **Step 2: Удалить задание `mutants` из `long-run.yml`.** Шапку заменить на: долгий прогон — только статистическая валидация § 10 в release; запуск вручную (`gh workflow run long-run.yml`); мутационный гейт — локально, ссылка на тот же документ. Причину (потолок 6 часов, минуты Actions) — одной строкой.
- [ ] **Step 3: Проверить.**
  Run: `python3 -c "import yaml,sys;[print(f, list(yaml.safe_load(open(f))['jobs'])) for f in sys.argv[1:]]" .github/workflows/ci.yml .github/workflows/long-run.yml`
  Expected: `ci.yml ['check']`, `long-run.yml ['statistical']`.
  Run: `grep -n -i "cargo mutants\|mutation-gate" .github/workflows/*.yml`
  Expected: пусто.
- [ ] **Step 4: Commit**
  ```bash
  git add .github/workflows/ci.yml .github/workflows/long-run.yml docs/superpowers/specs/2026-11-22-kestrel-mutation-gate-local-design.md docs/superpowers/plans/2026-11-22-kestrel-mutation-gate-local.md
  git commit -m "ci: drop mutation jobs that cannot finish on hosted runners"
  ```

### Task 2: локальный гейт как шаг процесса этапа

**Files:**
- Modify: `docs/superpowers/plans/2026-10-27-kestrel-library-runtime-roadmap.md` § 4, шаг 6.
- Modify: `docs/conformance.md:101` (абзац «Происхождение списка»).
- Modify: `docs/mutation-baseline.txt:121-125` (пункт «ни один отдельный прогон…»).

- [ ] **Step 1: Шаг 6 дорожной карты.** После «review всей ветки.» добавить вложенный пункт с точной командой:
  ```
  Перед PR — обязательный локальный прогон мутационного гейта по диффу ветки
  (в CI его нет, см. `docs/superpowers/specs/2026-11-22-kestrel-mutation-gate-local-design.md`):
  git diff main...HEAD -- <изменённые src-каталоги> > /tmp/branch.diff
  cargo mutants --in-diff /tmp/branch.diff --jobs 1 --timeout 90 \
    --test-package kestrel-machine --test-package kestrel-infer <--file … по набору гейта>
  ./scripts/mutation-gate.sh docs/mutation-baseline.txt mutants.out
  Если скрипт заподозрил перегрузку машины — перепроверить `cargo mutants --iterate`.
  Итог (поймано / пропущено / таймауты / нежизнеспособные) — в описание PR.
  ```
  `--file` — шесть файлов ядра из `docs/conformance.md` плюс файлы, на которые гейт расширил этап (общий критерий готовности, § 4).
- [ ] **Step 2: `docs/conformance.md:101`.** Фразу «первое сквозное подтверждение даст первый долгий прогон на выделенном раннере CI (задание «Long run», запускается вручную)» заменить: сквозное подтверждение даст только полный локальный прогон на незанятой машине (порядка 15 часов); в CI мутантов нет (ссылка на документ решения), и такой прогон пока не запланирован.
- [ ] **Step 3: `docs/mutation-baseline.txt:124-125`.** Ту же замену в шапке, сохраняя префикс `#` и ширину строк.
- [ ] **Step 4: Проверить.**
  Run: `grep -n -i "раннере CI\|Long run" docs/conformance.md docs/mutation-baseline.txt`
  Expected: пусто.
  Run: `git diff --stat`
  Expected: ровно три файла.
- [ ] **Step 5: Commit**
  ```bash
  git add docs/superpowers/plans/2026-10-27-kestrel-library-runtime-roadmap.md docs/conformance.md docs/mutation-baseline.txt
  git commit -m "docs: make the local mutation gate a stage step"
  ```
