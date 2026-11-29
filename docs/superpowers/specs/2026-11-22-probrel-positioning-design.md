# Probrel stage 2 — позиционирование PPL/DSL

**Дата:** 2026-11-22
**Статус:** review пользователя 2026-11-29 — решения в § 13; открыты § 7.1 и
§ 8.2 (предложения ждут подтверждения)
**Зависимости:** stage 1 — имя Probrel, `.probrel`, Apache-2.0
**Версия продукта:** Probrel 0.2.1 (0.2.0 выпущен тегом `v0.2.0` со stage 1)
**Разблокирует:** публичные API, benchmark claims и AI evaluation

## 1. Цель

Зафиксировать, что Probrel — не general-purpose programming language и не
замена Python. Это небольшой standalone probabilistic programming DSL для
типизированных, детерминированных и аудируемых моделей с дискретной или
динамической структурой.

Позиционирование является продуктовым контрактом: README, help, package
descriptions, примеры и benchmark-выводы не должны обещать больше, чем реально
проверяет проект.

## 2. Каноническая формулировка

Английская формулировка является канонической для package metadata:

> **Probrel is a typed, deterministic probabilistic programming DSL for small,
> auditable models with discrete and dynamic structure.**

Русская формулировка:

> **Probrel — типизированный детерминированный DSL вероятностного
> программирования для небольших аудируемых моделей с дискретной и динамической
> структурой.**

Короткое описание CLI/package:

> Typed probabilistic models with explicit inference.

Поверхности, которые получают эти формулировки:

| поверхность | текст |
|---|---|
| `[workspace.package] description` в `Cargo.toml` | короткое описание |
| `about` CLI (`crates/probrel-cli/src/main.rs`) | короткое описание |
| первая строка `README.md` | английская каноническая формулировка |
| первая строка `README.ru.md` | русская формулировка |

Ни одна официальная поверхность не называет Probrel «языком общего назначения»
или «production-ready statistical platform» до отдельного решения после 1.0.

## 3. Для кого

Приоритетные пользователи, в этом порядке:

1. исследователи и преподаватели probabilistic programming, которым нужно
   небольшое ядро с явной семантикой;
2. инженеры, описывающие небольшие структурные модели риска, последовательности,
   агентов и скрытых дискретных состояний;
3. разработчики AI-систем, которым нужен проверяемый DSL для моделей,
   сгенерированных агентом;
4. разработчики inference algorithms, использующие CEK/trace boundary как
   исследовательскую платформу.

Data scientists, которым нужны обычная регрессия, большие тензоры, NUTS и
Jupyter-first workflow, направляются к Stan, PyMC, NumPyro или Turing, а не
убеждаются заменить их на Probrel.

## 4. Обещания продукта

Probrel обещает только свойства, которые можно проверить:

| обещание | основание |
|---|---|
| типы моделей и чистых функций различаются | type/effect checker |
| дискретные скрытые значения пишутся напрямую | `sample` + Enumerate/MH/SMC |
| ветвления, рекурсия и переменное число выборов законны | Core/CEK/trace tests |
| `infer` и вложенный `infer` — выражения языка | type + runtime tests |
| одинаковый seed на одной платформе и закреплённом toolchain (`rust-toolchain.toml`) воспроизводит результат | seeded goldens в CI (`ubuntu-latest`) |
| неопределённое число не проходит как `NaN` | numeric invariant и `P0514` |
| вычисление ограничивается явными budgets | fuel, max paths, nesting limits |
| диагностики имеют стабильный код и span | diagnostic registry/conformance |

Слова «fast», «safe», «correct», «exact» и «auditable» используются с
квалификатором:

- `exact` — только для Enumerate на конечном дискретном носителе;
- `safe` — только о запрете эффектов/`NaN`/неограниченного выполнения в
  заявленных границах, не о математической корректности модели;
- `auditable` — исходник, strategy, seed, limits и версия runtime можно сохранить
  и воспроизвести; это не regulatory certification;
- performance claims публикуются только как ссылка на stage 5 benchmark;
- `reproducible`/`deterministic` — только в границах одной платформы и
  закреплённого toolchain. Кроссплатформенная воспроизводимость не обещается,
  пока CI не прогоняет seeded goldens на нескольких ОС; добавление такой
  матрицы — отдельное решение вне этого этапа.

## 5. Ядро отличия

Публичное объяснение строится вокруг четырёх свойств:

1. **Typed effects.** `fn` не может сэмплировать или наблюдать; `model` может.
2. **Dynamic structure.** Ветвления, рекурсия и число random choices могут
   зависеть от предыдущих выборов.
3. **Inference is explicit.** Strategy является частью программы, а результат
   `Dist<T>` — обычным типизированным значением.
4. **Deterministic boundary.** Seed, limits, diagnostics и отсутствие `NaN`
   делают прогон подходящим для тестов, review и agent feedback loop.

Статическая типизация сама по себе не считается достаточным отличием: ценность
даёт сочетание типов, trace semantics, explicit inference и reproducibility.

## 6. Не-цели

Probrel не обещает и roadmap не должен незаметно превращать его в:

- general-purpose application language;
- замену Python/Julia/R;
- платформу обучения или исполнения нейросетей;
- tensor/GPU framework;
- систему больших данных или distributed runtime;
- универсальный ETL/runtime с собственной сетью, БД, CSV, regex и UI toolkit;
- конкурент Stan/PyMC в непрерывных differentiable-моделях;
- средство получения калиброванной вероятности из confidence LLM;
- автоматическое доказательство корректности вероятностной модели;
- систему принятия решений без human review.

JSON boundary, Python binding, LSP и benchmark tooling существуют вокруг DSL,
но не расширяют Pure Core до general-purpose runtime.

## 7. Информационная архитектура документации

После этапа документация имеет следующие входы:

- `README.md` — английский canonical overview. Сейчас README только русский,
  поэтому этап включает перевод: текущий русский текст после перестройки
  становится `README.ru.md`, английская версия пишется по той же структуре;
- `README.ru.md` — русская синхронизированная версия;
- `docs/why-probrel.md` — use cases, non-goals и decision guide;
- `docs/comparison.md` — сравнение с другими системами (§ 9);
- `docs/language/` — нормативный синтаксис, типы, эффекты и semantics;
- `docs/inference/` — стратегии, применимость и диагностика качества;
- `examples/` — примеры, перечисленные в § 8.

Разделы создаются только для того, что уже существует:

- `docs/integrations/` (Rust, JSON CLI, Python) появляется в stage 3 вместе с
  этими интерфейсами;
- `docs/ai/` (ограниченный agent workflow, без маркетинга «AI solves
  uncertainty») появляется в stage 6.

Stage 2 не создаёт пустых разделов и заглушек для них.

`docs/probrel-session-start-prompt.md` обновляется в этом этапе: целевая
архитектура приводится к не-целям § 6 (RabbitMQ, DB API и host connectors —
внешние интеграции, а не направление развития Pure Core), список
реализованного и важных коммитов — к состоянию после stage 2, путь
репозитория — к текущему.

### 7.1. Перенос текущих разделов README *(предложение, ждёт подтверждения)*

| текущий раздел README | куда |
|---|---|
| «Состояние» | короткий абзац в README; подробности — `docs/why-probrel.md` |
| «Проверки», «Разработка» | `CONTRIBUTING.md` |
| «Язык», «Модели и вывод», «Списки и математические функции» | `docs/language/` и `docs/inference/`; в README остаётся одна модель с `observe` |
| «Host input и feature stream», «Онлайн-визуализация» | `docs/demos/feature-stream.md` с пометкой integration demo |
| «Для каких задач» | `docs/why-probrel.md` |
| «Чем отличается от других» | `docs/comparison.md` |
| «Устройство» | `docs/architecture.md` |
| «Диагностика» | `docs/language/diagnostics.md`; в README — одна строка о стабильных кодах |
| «Лицензия» | остаётся в README |

`docs/cyber-loss-prototype.md` переезжает в `docs/demos/cyber-loss.md`, а его
раздел «Feature stream demo» — в `docs/demos/feature-stream.md`; ссылки из
скриптов и тестов обновляются в том же коммите.

README начинает с canonical sentence, затем показывает одну компактную модель с
дискретным latent state и `observe`. Установка и запуск идут до внутреннего
устройства компилятора. CEK, De Bruijn slots и mutation testing остаются в
architecture/contributing docs, а не в первом экране.

## 8. Канонические примеры

### 8.1. Канонический набор

Публичный набор обязан показывать причины выбрать Probrel:

1. `coin.probrel` — минимальный continuous posterior и ограничения MH;
2. `victim_or_perp.probrel` — точный дискретный latent inference;
3. `surveillance_hmm.probrel` — последовательная модель и SMC;
4. `recursive_tree.probrel` — переменное число random choices;
5. `nested_agents.probrel` — вложенный `infer`;
6. `invalid_effect.probrel` — compile-time запрет `sample` в `fn`;
7. `bounded_failure.probrel` — предсказуемый отказ по resource limit.

Правило для существующих примеров: пример, на который ссылаются тесты,
скрипты или документация, остаётся; неиспользуемый — удаляется. Сверка на
2026-11-29:

| пример | используется в | решение |
|---|---|---|
| `coin`, `victim_or_perp`, `surveillance_hmm` | `criteria.rs`, `statistical.rs`, `examples.rs`, `effects.rs`, README | остаются, входят в канонический набор |
| `nested` | `criteria.rs` (§ 11.5), `nested.rs` | остаётся; `nested_agents` — новый, другой пример (ниже) |
| `if_then_else` | `criteria.rs` | остаётся |
| `cyber_loss`, `feature_update`, `feature_stream.jsonl` | gate- и stream-скрипты, `cyber_loss.rs`, `cli.rs` | остаются как demo |
| `feature_window` | только общий прогон примеров | удаляется |
| `cyber_loss_small` | только общий прогон примеров (тест в `strategies.rs` держит собственную копию модели) | удаляется |

`nested_agents.probrel` не дублирует `nested.probrel`: там внешняя модель
сэмплирует из апостериорного распределения, а здесь агент моделирует вывод
другого агента о себе (рассуждение о рассуждении). Например, преступник
выбирает действие с учётом того, что заключит наблюдатель по этому действию.

Ошибочные примеры:

| пример | команда | ожидаемый результат |
|---|---|---|
| `invalid_effect.probrel` | `probrel check` | код `P0301` (`sample` вне `model`), span на `sample` |
| `bounded_failure.probrel` | `probrel run` | код `P0508` (`Enumerate` превышает `--max-paths`) с дефолтными лимитами; прогон быстрее 1 с |

Тест `every_example_runs` (`crates/probrel-cli/tests/programs.rs`) сейчас
требует, чтобы каждый пример выполнился успешно, и фиксирует число примеров.
Этап меняет его: пример с файлом `examples/NAME.expected-error` обязан
завершиться ошибкой с указанным в нём кодом, как в `tests/programs/`; число
примеров обновляется под итоговый набор.

### 8.2. Оракул `recursive_tree` *(предложение, ждёт подтверждения)*

Модель — ветвящийся процесс: узел с вероятностью `p` делится на два, иначе
становится листом. Априорное распределение `p` дискретно на `{0.1, 0.2, 0.3,
0.4}` (все `< 0.5`, поэтому дерево конечно почти наверное). Наблюдается число
листьев `n`; вопрос — апостериорное распределение `p`.

Число случайных выборов зависит от предыдущих выборов, поэтому `Enumerate`
неприменим, и пример показывает это явно; вывод — `Importance` или `SMC`.

Оракул — замкнутая формула: число бинарных деревьев с `n` листьями равно числу
Каталана `C(n-1)`, поэтому `P(n | p) = C(n-1) · p^(n-1) · (1-p)^n`, и
апостериорное распределение — нормированное `prior(p) · P(n | p)`. Тест
сравнивает оценку с формулой с допуском на seed `7`, `19`, `101`, как
cyber-loss gate; формула считается в Rust-тесте напрямую, без исполнения
Probrel.

### 8.3. Demo-примеры

Feature stream остаётся integration demo, но не является headline-примером:
арифметическое усреднение вероятностей не демонстрирует PPL. Cyber-loss остаётся
примером forward simulation и прямо называется synthetic prototype.

### 8.4. Содержимое примера

Каждый пример содержит:

- вопрос, на который отвечает модель;
- почему выбранная strategy применима;
- ожидаемый результат или независимый oracle;
- ограничения и случай, когда следует выбрать другую систему.

## 9. Сравнение с другими системами

Сравнение находится в `docs/comparison.md`, нейтрально и версионируется датой. Оно отвечает «когда использовать»,
а не объявляет победителя:

- Stan/PyMC/NumPyro — зрелая непрерывная статистика, autodiff, NUTS, ecosystem;
- Turing/Gen — host-language ecosystem и более богатый programmable inference;
- WebPPL — близкая модель nested inference и лёгкая интерактивность;
- Probrel — маленькое standalone typed core, explicit effects и deterministic
  diagnostics для discrete/dynamic models.

Если benchmark не измерял утверждение, сравнительная таблица не может содержать
performance claim об этом утверждении.

## 10. AI-позиционирование

Допустимая формулировка:

> AI agents can generate Probrel models and use stable compiler diagnostics to
> repair them inside a bounded execution loop.

Недопустимые формулировки:

- «Probrel устраняет галлюцинации»;
- «вероятность модели — confidence LLM»;
- «типизация гарантирует истинность priors или observations»;
- «агент может безопасно принимать решения без проверки человеком».

До результатов stage 6 используется будущее время: «designed for evaluation».
После milestone `report-ready` stage 6 разрешены только цифры из опубликованного
evaluation report с версией модели, dataset и harness.

## 11. Проверка

- Docs test утверждает canonical English/Russian sentences и package summary.
- Запрещённые слова `general-purpose`, `production-ready`, `GPU`, `NUTS`,
  `AI-safe` (и русские «общего назначения», «готов к продакшну») проверяются
  правилом разметки: в `README.md`, `README.ru.md`, `docs/why-probrel.md`,
  `docs/comparison.md`, package description и `about` CLI они допустимы только
  между маркерами `<!-- non-goals:start -->` и `<!-- non-goals:end -->`. Вне
  маркеров любое вхождение — ошибка; таблица сравнения, где слово описывает
  другую систему («зрелый NUTS у Stan»), тоже размечается этими маркерами.
  Проверка встраивается в `scripts/check_probrel_surface.py` и покрывается
  тестами в `scripts/test_check_probrel_surface.py`.
- Все семь canonical examples проверяются и выполняются в CI.
- Comparison page содержит дату, версии и ссылки на первичные документы систем.
- Каждое количественное утверждение ссылается на воспроизводимый benchmark или
  conformance test.
- README.ru.md сверяется с README.md тестом: одинаковое число заголовков
  каждого уровня в том же порядке; побайтно одинаковые блоки кода и команды;
  одинаковые номера версий; одинаковое число пунктов в non-goals.
  Литературная идентичность не требуется.
- Оба README и `docs/probrel-session-start-prompt.md` не содержат RabbitMQ,
  DB API или host connectors как направление развития Pure Core.

## 12. Критерий готовности

Этап готов, когда новый пользователь из README может правильно ответить:

1. Probrel — DSL/PPL или general-purpose language;
2. какие модели являются его сильной стороной;
3. когда лучше выбрать Stan/PyMC/NumPyro/Turing/Gen;
4. что именно детерминизм и типы гарантируют, а что не гарантируют;
5. каким опубликованным тестом подтверждено каждое сильное утверждение.

## 13. Решения review (2026-11-29)

1. Версия — 0.2.1: 0.2.0 уже выпущен тегом `v0.2.0` со stage 1.
2. README переводится: английский `README.md` — основной, русский текст
   становится `README.ru.md` (§ 7).
3. Детерминизм обещается на одной платформе и закреплённом toolchain (§ 4).
4. Ошибочные примеры, их коды и изменение `every_example_runs` записаны в
   § 8.1.
5. Запрещённые слова проверяются правилом маркеров non-goals (§ 11).
6. `docs/integrations/` и `docs/ai/` появляются в stage 3 и stage 6 (§ 7).
7. Сравнение — `docs/comparison.md` (§ 9).
8. Перенос разделов README — предложение § 7.1, ждёт подтверждения.
9. Неиспользуемые примеры удаляются, используемые остаются, новые
   добавляются (§ 8.1).
10. Оракул `recursive_tree` — предложение § 8.2, ждёт подтверждения.
11. Сверка README — по структуре, блокам кода и версиям (§ 11).
12. `docs/probrel-session-start-prompt.md` обновляется в этом этапе (§ 7).
