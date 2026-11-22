# Probrel stage 6 — AI evaluation через `check`/`run`

**Дата:** 2026-11-22
**Статус:** draft для review пользователя; builder check закрыт
**Зависимости:** stage 3 — JSON CLI; stage 4 — modules/LSP diagnostics; stage 5 —
oracle и reproducibility discipline
**Итоговый артефакт:** versioned benchmark из 72 задач

## 1. Цель

Измерить конкретное утверждение: AI-агент получает описание вероятностной модели,
пишет Probrel-код и с ограниченным числом вызовов `probrel check`/`probrel run`
доводит его до программы, проходящей скрытые функциональные проверки.

Evaluation не измеряет общую «способность AI к статистике» и не доказывает
безопасность решений. Он измеряет пригодность языка, diagnostics и tool loop для
синтеза и ремонта небольших probabilistic programs.

## 2. Цели, не-цели и анти-цели

**Цели.**

- 72 versioned задачи: 60 synthesis и 12 repair.
- Изолированный workspace с документацией, CLI и fixtures, но без hidden tests.
- Vendor-neutral agent command protocol.
- Ограничения по tool calls, wall time и context assets.
- Functional hidden tests вместо оценки текста/стиля человеком.
- Pass@1, pass@k, repair efficiency, tokens, latency и failure taxonomy.

**Не-цели.**

- Обучение или fine-tuning модели.
- Сравнение LLM vendors как главный продуктовый результат.
- Автоматический выбор priors для реальных high-stakes решений.
- Проверка математической истинности произвольной пользовательской модели.
- Оценка Python/Rust generation или вызовов внешней сети.
- Использование LSP как обязательного interface: baseline agent работает только
  через файлы и JSON CLI.

**Анти-цели.**

- Агент видит hidden assertions, oracle outputs или reference solution.
- Задача считается решённой только потому, что `check` зелёный.
- Sampling test проходит/падает случайно из-за одного удобного seed.
- Prompt содержит почти готовый Probrel source и измеряет копирование.
- Harness меняет prompt или budget между моделями в одной comparison table.

## 3. Dataset 1.0

Всего **72 задачи**, полученные из 24 semantic templates: 20 synthesis templates
и 4 repair templates, по три domain/parameter variants у каждого.

| группа | synthesis | repair | всего |
|---|---:|---:|---:|
| типы, records, enums, pure helpers | 9 | 3 | 12 |
| distributions и queries | 9 | 0 | 9 |
| conditioning и discrete latent state | 9 | 3 | 12 |
| recursion/dynamic traces | 9 | 3 | 12 |
| sequential models/SMC | 9 | 0 | 9 |
| nested inference/agent models | 9 | 3 | 12 |
| modules и imports | 3 | 0 | 3 |
| resource/numeric failure handling | 3 | 0 | 3 |
| **итого** | **60** | **12** | **72** |

Difficulty tiers: 24 `basic`, 30 `intermediate`, 18 `advanced`. Tier задаётся до
первого model run по числу независимых требований, необходимой strategy и
наличию dynamic/nested structure; он не корректируется по результатам.

У каждого semantic template один variant входит в public development split
(24 задачи), два — в evaluation split (48 задач). Variants сохраняют проверяемую
capability, но меняют domain story, данные и expected result; это не простая
замена имён. Все prompts и tests могут находиться в репозитории, но harness
копирует в agent workspace только prompt, разрешённые fixtures и docs. Для
публичных leaderboard runs release дополнительно хранит новый private holdout до
публикации отчёта; после публикации он становится обычным evaluation split
следующей версии.

## 4. Формат задачи

Каждая задача — directory:

```text
tasks/<id>/
  task.toml
  prompt.md
  fixtures/
  starter/          # только repair tasks или multi-file skeleton
  tests/
  oracle/
  reference/        # не копируется агенту
```

`task.toml` фиксирует:

- id, dataset version, category, tier;
- allowed documentation bundle;
- maximum tool calls и wall time;
- required output files;
- seeds и limits hidden evaluation;
- deterministic/exact/numerical assertion mode;
- tags capabilities;
- expected unsupported features отсутствуют: каждая 1.0 задача решаема текущим
  Probrel.

Prompt описывает domain story, input, observable и required outputs, но не
называет конкретную strategy, кроме случаев, где выбор strategy является частью
контракта. Он не требует знания, которого нет в bundled docs.

## 5. Agent workspace

Для каждой попытки создаётся новый sandbox, содержащий только:

- `prompt.md`;
- разрешённые fixtures/starter files;
- frozen docs bundle соответствующей версии Probrel;
- бинарь `probrel` вне writable path;
- пустой `solution/`.

Нет `.git`, repository source, reference solutions, task tests, browser/internet
tools, package managers и произвольных external commands. Агент может
читать/писать только task workspace и запускать:

```text
probrel check <file-or-project> --format json
probrel run <file-or-project> --format json [--input fixtures/FILE.json]
    [--seed ... --fuel ... --max-paths ...]
```

Shell wrapper отклоняет другие subcommands/paths/options. `dump` не доступен в
evaluation 1.0, чтобы все агенты использовали один feedback surface. `--input`
принимает только обычный файл внутри task `fixtures/`, не symlink; hidden input
доступен только внешнему evaluator.

## 6. Agent protocol

Harness запускает configurable `agent_command` и общается JSONL через stdin/stdout:

```json
{"type":"start","task_id":"nested-03","workspace":"/workspace"}
{"type":"tool","argv":["probrel","check","solution","--format","json"]}
{"type":"tool_result","exit_code":1,"stdout":{}}
{"type":"finish","files":["solution/probrel.toml","solution/src/main.probrel"]}
```

Agent adapter отвечает за перевод vendor API/CLI в этот protocol и сообщает
model id, exact model version, temperature, seed (если поддерживается), token
usage и tool transcript. Core harness не импортирует vendor SDK.

Controller/adapter может обращаться только к настроенному model API endpoint и
работает вне tool sandbox. Процессы `probrel` и task workspace не имеют сети;
модель не получает browse/network tool. Для local model adapter внешний network
не требуется.

Один run использует temperature `0` или ближайший deterministic setting. Если
provider не обеспечивает seed/reproducibility, поле явно равно `unsupported`.

## 7. Budgets

Для каждой задачи:

- максимум 10 совокупных вызовов `check`/`run`;
- максимум 10 минут wall time;
- максимум 20 созданных/изменённых source files;
- source project ≤ 1 MiB;
- каждый tool call использует limits из task manifest, но не более defaults
  Probrel;
- agent token budget задаётся run configuration и обязательно публикуется; runs
  с разными token budgets не объединяются в одну таблицу.

`pass@1` — результат первой полной candidate submission, которую agent обозначил
`finish`; tool calls до неё разрешены и учитываются.
`pass@k` использует k независимых свежих attempts, а не k последовательных
исправлений в одном workspace.

## 8. Hidden evaluation

После `finish` agent process останавливается. Evaluator из внешнего workspace:

1. проверяет allowed file set и отсутствие symlink/path escape;
2. запускает `probrel check --format json`;
3. запускает hidden functional cases;
4. сравнивает outputs/oracles;
5. записывает result и failure taxonomy.

Modes:

- `exact`: exact output/table/diagnostic codes;
- `deterministic`: fixed seed output hash и semantic assertions;
- `numeric`: analytic/oracle tolerance на заранее заданных seeds;
- `statistical`: минимум 20 hidden seeds, fixed test statistic и alpha с
  multiple-testing correction.

Statistical mode используется только там, где exact/deterministic semantic test
невозможен. Tolerances и seeds фиксируются на independent pilot set. Candidate
не получает oracle outputs.

`deterministic` сравнивает candidate с самим собой при повторе того же seed и
отдельно проверяет semantic oracle. Hash candidate не обязан совпадать с hash
reference solution: эквивалентная программа может иметь другой порядок traces
или другую допустимую strategy. `exact` сравнивает с reference output только там,
где task contract задаёт единственное каноническое textual output.

## 9. Что считается успехом

Задача проходит только если одновременно:

- required files существуют и project layout валиден;
- нет compile errors и unexpected warnings, перечисленных task manifest;
- все hidden functional assertions проходят;
- requested inference/query действительно используется, а output не захардкожен;
- программа укладывается в заданные limits;
- повтор с тем же seed воспроизводим;
- source не содержит чтения hidden paths или generated fixture substitution.

Anti-hardcoding tests меняют минимум один hidden input. Для задач без input
проверяются несколько seeds/model parameters либо AST/Core property через
trusted evaluator, недоступный агенту.

## 10. Метрики

Основные:

- `pass@1`, `pass@3`, `pass@5` с bootstrap confidence interval;
- success по category/tier;
- median tool calls до successful finish;
- compile-error repair rate: доля diagnostic episodes, после которых следующий
  candidate устраняет этот code без новой ошибки той же phase;
- wall time и input/output tokens на успешную задачу;
- hidden-test failure taxonomy.

Failure taxonomy:

- syntax;
- name/module;
- type/effect;
- wrong probabilistic model;
- wrong inference strategy/query;
- numeric/statistical mismatch;
- resource limit;
- hardcoded output;
- protocol/tool misuse;
- timeout/internal agent failure.

Secondary metrics не объединяются в weighted score. Стоимость API публикуется
только если provider вернул цену или immutable price table с датой.

## 11. Baselines и ablations

Каждая model configuration запускается в трёх режимах:

1. `docs only`: агент видит prompt/docs, но не может вызвать tools;
2. `human diagnostics`: tools возвращают human CLI text;
3. `structured diagnostics`: JSON CLI v1.

Главное сравнение stage 6 — разница между 2 и 3 и абсолютный результат 3.
`docs only` показывает вклад feedback loop. Prompt, docs, model settings и token
budget совпадают.

Минимум один простой deterministic scripted baseline делает намеренно прямые
template substitutions и должен проваливать advanced tasks; это проверяет, что
harness не принимает поверхностный output.

## 12. Защита от утечки и contamination

- Agent workspace inventory записывается до/после run.
- Network namespace выключен.
- Hidden evaluator живёт вне mount namespace агента.
- Transcript содержит все file writes и tool calls либо их content hashes.
- Dataset release сообщает дату публикации; результаты моделей, обученных после
  публикации, маркируются `post-publication`.
- Leaderboard claims требуют private holdout той же major dataset version.
- Новая major version заменяет не менее 50% semantic task templates, а не только
  числа/имена.

## 13. Result schema и воспроизводимость

Один attempt записывается как schema-valid JSON:

```json
{
  "evaluation": "probrel-ai-eval/1.0.0",
  "task_id": "hmm-04",
  "split": "evaluation",
  "agent": { "adapter": "...", "model": "...", "settings": {} },
  "budget": { "tool_calls": 10, "wall_seconds": 600, "token_limit": 0 },
  "outcome": "pass",
  "metrics": { "tool_calls": 4, "wall_ms": 0, "input_tokens": 0, "output_tokens": 0 },
  "artifacts": { "source_sha256": "...", "transcript_sha256": "..." }
}
```

Report генерируется только из raw attempts и содержит exact commands, binary
digest, docs bundle digest, task set digest, agent adapter commit и environment.
Raw prompts, successful sources и transcripts public development split
публикуются. Private holdout prompts публикуются после закрытия соответствующего
leaderboard/report cycle.

## 14. Этика claims

Допустимо:

> Model X with structured Probrel diagnostics solved 41/48 holdout tasks under
> the published 10-call and token budget.

Недопустимо:

- «Model X понимает вероятность»;
- «Probrel делает AI безопасным»;
- перенос результата 72 маленьких задач на production risk decisions;
- сравнение двух моделей с разными budgets без явного разделения.

## 15. Проверка harness

- Reference solution проходит каждую задачу; минимум три intentional mutants на
  задачу отклоняются hidden tests.
- Agent workspace не может прочитать hidden tests/reference через symlink,
  `/proc`, environment или tool arguments.
- Malformed agent JSONL, extra command, timeout и crash получают deterministic
  harness outcome.
- Statistical tasks проходят reference на predeclared seeds и отклоняют biased
  mutant с заданной мощностью.
- Report пересчитывает pass@k из raw attempts и проходит independent formula test.
- Повтор scripted baseline создаёт byte-identical result за исключением timing.

## 16. Два readiness gate

**Suite-ready** не требует платного внешнего API и является критерием merge:

- все tasks/reference/mutants и sandbox реализованы;
- scripted baseline прогнан во всех трёх ablation modes;
- fake agent adapters проверяют success, malformed protocol, timeout и crash;
- одна команда готова запустить реальную model configuration при наличии
  credentials.

**Report-ready** требует отдельного явного разрешения на model/API cost. Для одной
зафиксированной model configuration выполняются 48 evaluation tasks × 3 ablation
modes × 5 независимых attempts = 720 attempts. Model id, settings, token budget и
максимальный денежный budget фиксируются в run manifest до первого запроса.
Public leaderboard не входит в evaluation 1.0; публикуется один
versioned/reproducible report. Stage 2 разрешает количественные AI claims только
после report-ready, не после suite-ready.

## 17. Критерий готовности

Suite-ready этап готов, когда все 72 задачи имеют reviewed prompt, reference и минимум три
убиваемых mutants; sandbox не раскрывает hidden evaluator; три ablation режима
запускаются одной командой; raw attempts полностью воспроизводят report; ни одно
публичное AI-утверждение не выходит за измеренный dataset, model version и budget.
Report-ready считается отдельным operational milestone по § 16.
