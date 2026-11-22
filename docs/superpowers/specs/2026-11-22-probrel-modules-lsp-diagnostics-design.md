# Probrel stage 4 — модули, минимальный LSP и машинные диагностики

**Дата:** 2026-11-22
**Статус:** draft для review пользователя; builder check закрыт
**Зависимости:** stage 3 — facade API и diagnostics baseline
**Версия продукта:** Probrel 0.4.0
**Разблокирует:** multi-file examples, agent feedback и IDE workflow

## 1. Цель

Дать Probrel минимальную project-модель и editor feedback, не превращая DSL в
general-purpose ecosystem. Этап объединяет три связанные части:

```text
probrel.toml + modules
        ↓
workspace-aware compiler facade
        ↓
machine diagnostics v1 ─→ JSON CLI
        └───────────────→ probrel-lsp
```

Модули нужны не ради package manager, а чтобы реальные модели и общие типы не
жили в одном файле. LSP намеренно read-only: он объясняет код, но не исполняет
вероятностные модели.

## 2. Цели, не-цели и анти-цели

**Цели.**

- Детерминированное разрешение local modules внутри одного проекта.
- Manifest `probrel.toml` и одна entry program.
- Машинные diagnostics с byte spans и LSP UTF-16 ranges.
- LSP diagnostics, hover, go-to-definition и document symbols.
- Одинаковые name/type/effect results в CLI, library и LSP.

**Не-цели.**

- Registry, remote dependencies, semantic versions packages или lockfile.
- Wildcard imports, re-export, aliases, visibility modifiers и module init.
- Completion, rename, formatting, code actions, semantic tokens или debugger.
- Выполнение `infer` из LSP.
- Incremental type checking на уровне отдельных expressions; первый выпуск может
  перепроверять затронутый module closure целиком.

**Анти-цели.**

- Поиск modules по текущей директории процесса или `PATH`.
- Выполнение top-level statements импортированного файла.
- Разные spans/codes в LSP и `probrel check --format json`.
- LSP, который читает файлы вне project root через `..` или symlink escape.
- Diagnostic order, зависящий от hash-map iteration или порядка открытия файлов.

## 3. Project manifest

Минимальный `probrel.toml`:

```toml
[project]
name = "surveillance-model"
entry = "src/main.probrel"
source-root = "src"
```

Все три поля обязательны. `name` соответствует `[a-z][a-z0-9-]{0,63}`. `entry`
должен находиться внутри `source-root`, иметь `.probrel` и не проходить через
symlink за project root. Неизвестные keys в `[project]` являются ошибкой
manifest, чтобы опечатка не игнорировалась.

Команды принимают файл или project directory:

```text
probrel check model.probrel       # legacy single-file mode, import запрещён
probrel check path/to/project     # manifest mode
probrel run path/to/project
```

При file path поиск manifest вверх не выполняется: режим всегда однозначен.
`dump` в project mode получает `--module dotted.name`; без флага dump entry.

## 4. Module identity и layout

Module name выводится только из относительного пути под `source-root`:

```text
src/main.probrel          → main
src/risk/loss.probrel     → risk.loss
src/risk/types.probrel    → risk.types
```

Каждый segment соответствует `[a-z][a-z0-9_]*`; case-sensitive. Файлы
`risk.probrel` и `risk/mod.probrel` не имеют специального смысла. Явная
declaration `module ...` не добавляется: путь является единственным источником
identity и не может расходиться с текстом.

Entry module может содержать declarations и executable top-level statements.
Любой импортированный module содержит только `enum`, `record`, `fn` и `model`.
Top-level `let`, `for`, `print` или expression в library module дают `P0113`
`module.top_level_effect`. Это устраняет порядок и повтор module initialization.

## 5. Import syntax и name resolution

Единственная форма первого выпуска:

```probrel
import risk.types.{Company, Coefficients}
import risk.loss.{annual_loss}
```

Imports стоят после comments и до первого declaration/statement. Импортируется
явный непустой список top-level names. Wildcards, aliases, whole-module objects,
relative imports и re-export синтаксически запрещены.

Все top-level declarations library module доступны для explicit import;
visibility modifiers пока отсутствуют. Импорт не транзитивен: имя, импортированное
`risk.loss`, не становится export этого module.

Enum type и его constructors — отдельные importable names. Импорт `Threat` не
вводит `Calm`, `Planning` и `Imminent` автоматически; клиент пишет, например,
`import risk.types.{Threat, Calm, Planning, Imminent}`. Constructor можно
импортировать без type name, если type выводится из контекста. Это сохраняет
явность конфликтов имён, а exhaustiveness checker всё равно получает полное
enum declaration через identity типа.

Правила:

- неизвестный module — `P0111 module.not_found`;
- неизвестный exported name — `P0101 name.unknown_import`;
- duplicate local/imported name — существующий duplicate-name code с обеими
  locations;
- import cycle — `P0112 module.cycle` с полным каноническим циклом;
- self import считается циклом;
- import в single-file mode — `P0114 module.manifest_required`;
- traversal, absolute path или invalid segment не преобразуются в module name.

Modules разбираются в лексикографическом порядке canonical names. Diagnostics
сортируются по canonical module, start byte, severity, code.

## 6. Compilation model

Facade получает новый тип `ProjectSource`, содержащий manifest и map canonical
module name → `Source`. Filesystem loading принадлежит CLI/LSP adapter; compiler
facade работает с уже загруженными UTF-8 strings.

Pipeline:

1. проверить manifest и layout;
2. прочитать imports каждого module;
3. построить directed graph и отвергнуть cycles;
4. name/type/effect-check modules в topological order;
5. lower declarations в общую Program с устойчивыми module-qualified ids;
6. выполнять только entry top-level.

Одинаковые declarations в разных modules законны. Diagnostic и Core dump
показывают qualified name (`risk.loss.annual_loss`) там, где короткое имя
неоднозначно.

## 7. Diagnostics v1 complete schema

Stage 4 завершает baseline stage 3. Каждый diagnostic содержит:

```json
{
  "code": "P0201",
  "severity": "error",
  "phase": "type",
  "message_key": "type.mismatch",
  "message": "ожидался Int, получен String",
  "primary": {
    "source": "src/main.probrel",
    "span": { "start_byte": 41, "end_byte": 44 },
    "range": {
      "start": { "line": 2, "character": 8 },
      "end": { "line": 2, "character": 11 }
    }
  },
  "labels": [],
  "notes": [],
  "help": null,
  "related": []
}
```

Byte span остаётся каноническим. `range` zero-based и использует UTF-16 code
units, как LSP. Newline нормализуется логически: `\n`, `\r\n` и lone `\r`
увеличивают line один раз; byte offsets относятся к исходным bytes. Invalid UTF-8
не становится source и даёт host diagnostic без фиктивного source span.

`message_key` стабилен в пределах major protocol. `message`, labels, notes и help
локализуемы и не являются matcher API. `related` используется для duplicate
definition, import cycle и cross-file causes. Schema лежит в
`schemas/diagnostic-v1.schema.json` и переиспользуется CLI fixtures.

## 8. LSP server

Бинарь `probrel-lsp` реализует LSP 3.17 поверх stdio. TCP/socket mode отсутствует.
Server поддерживает:

- `initialize` / `initialized` / `shutdown` / `exit`;
- `textDocument/didOpen`;
- `textDocument/didChange` с `TextDocumentSyncKind::FULL`;
- `textDocument/didClose`;
- `textDocument/publishDiagnostics`;
- `textDocument/hover`;
- `textDocument/definition`;
- `textDocument/documentSymbol`.

Capabilities, которых нет в списке, не объявляются. Client-specific extensions
не используются.

Workspace root должен содержать `probrel.toml`. Если manifest отсутствует,
открытый `.probrel` проверяется как single-file document; при наличии import он
получает ту же ошибку `P0114 module.manifest_required`, что и CLI.

## 9. LSP semantics

- Diagnostics публикуются для всех затронутых modules после каждого open/change,
  с debounce 150 ms; новая change отменяет ещё не начатую проверку.
- Version result сверяется с document version: stale diagnostics не публикуются.
- Unsaved buffer заменяет disk content только для своего URI; остальные modules
  читаются из project snapshot.
- `hover` показывает inferred type, declaration kind (`fn`/`model`/record/enum)
  и effect; prose documentation не извлекается в первом выпуске.
- `definition` работает для local, imported и constructor names.
- `documentSymbol` возвращает top-level declarations и record fields/enum
  constructors как children.
- Runtime diagnostics не возникают: LSP не выполняет программу.

Server ограничивает один document 4 MiB и workspace 1 000 modules/64 MiB source.
Превышение даёт один workspace diagnostic и не приводит к зависанию editor.

## 10. Cache и concurrency

Cache key module — `(canonical name, SHA-256 text, compiler version)`. При change
инвалидируется module и transitive importers. Независимые subgraphs могут
проверяться параллельно, но output сортируется нормативно (§ 5).

Один workspace snapshot immutable во время check. Filesystem events, пришедшие
во время проверки, формируют следующий snapshot. Server не держит global RNG и
не вызывает inference driver.

## 11. Безопасность файлов

- Canonicalized source root задаёт допустимую границу чтения.
- Symlink, выходящий за root, отвергается `P9003 host.path_escape`.
- Import syntax никогда не содержит raw path.
- Hidden files и directories не сканируются без import; project loader начинает
  с entry и читает только reachable modules.
- Manifest parsing не интерпретирует environment variables.

## 12. Проверка

- Project tests: valid diamond graph, missing module/name, duplicate name,
  self-cycle, multi-module cycle, top-level effect, traversal и symlink escape.
- CRLF, Cyrillic, emoji и astral Unicode доказывают byte↔UTF-16 mapping.
- JSON diagnostics проходят schema и совпадают между library, CLI и LSP.
- LSP transcript tests покрывают open/change/stale result/close, hover,
  definition и symbols.
- Изменение leaf module обновляет diagnostics его transitive importers, но не
  независимого subgraph.
- LSP test запускает model с огромным `infer` только как текст и доказывает, что
  inference не исполнялся.
- Single-file programs без imports сохраняют прежнее поведение.

## 13. Критерий готовности

Этап готов, когда multi-file project одинаково проверяется facade, CLI и LSP;
каждая ошибка имеет schema-valid byte и UTF-16 locations; editor получает
diagnostics/hover/definition/symbols без исполнения модели; imports не могут
читать за пределами project root.
