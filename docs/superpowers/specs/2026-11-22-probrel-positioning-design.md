# Probrel stage 2 — позиционирование PPL/DSL

**Дата:** 2026-11-22
**Статус:** draft для review пользователя; builder check закрыт
**Зависимости:** stage 1 — имя Probrel, `.probrel`, Apache-2.0
**Версия продукта:** входит в публичный переход Probrel 0.2.0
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
| одинаковый seed воспроизводит результат | cross-platform seeded goldens |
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
- performance claims публикуются только как ссылка на stage 5 benchmark.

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

- `README.md` — английский canonical overview;
- `README.ru.md` — русская синхронизированная версия;
- `docs/why-probrel.md` — use cases, non-goals и decision guide;
- `docs/language/` — нормативный синтаксис, типы, эффекты и semantics;
- `docs/inference/` — стратегии, применимость и диагностика качества;
- `docs/integrations/` — Rust, JSON CLI и Python;
- `docs/ai/` — ограниченный agent workflow, без маркетинга «AI solves
  uncertainty»;
- `examples/` — примеры, перечисленные в § 8.

README начинает с canonical sentence, затем показывает одну компактную модель с
дискретным latent state и `observe`. Установка и запуск идут до внутреннего
устройства компилятора. CEK, De Bruijn slots и mutation testing остаются в
architecture/contributing docs, а не в первом экране.

## 8. Канонические примеры

Публичный набор обязан показывать причины выбрать Probrel:

1. `coin.probrel` — минимальный continuous posterior и ограничения MH;
2. `victim_or_perp.probrel` — точный дискретный latent inference;
3. `surveillance_hmm.probrel` — последовательная модель и SMC;
4. `recursive_tree.probrel` — переменное число random choices;
5. `nested_agents.probrel` — вложенный `infer`;
6. `invalid_effect.probrel` — compile-time запрет `sample` в `fn`;
7. `bounded_failure.probrel` — предсказуемый отказ по resource limit.

Feature stream остаётся integration demo, но не является headline-примером:
арифметическое усреднение вероятностей не демонстрирует PPL. Cyber-loss остаётся
примером forward simulation и прямо называется synthetic prototype.

Каждый пример содержит:

- вопрос, на который отвечает модель;
- почему выбранная strategy применима;
- ожидаемый результат или независимый oracle;
- ограничения и случай, когда следует выбрать другую систему.

## 9. Сравнение с другими системами

Сравнение нейтрально и версионируется датой. Оно отвечает «когда использовать»,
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
- Актуальные README/package metadata не содержат `general-purpose`,
  `production-ready`, `GPU`, `NUTS` или `AI-safe` как обещание Probrel.
- Все семь canonical examples проверяются и выполняются в CI.
- Comparison page содержит дату, версии и ссылки на первичные документы систем.
- Каждое количественное утверждение ссылается на воспроизводимый benchmark или
  conformance test.
- README.ru.md проверяется checklist-тестом на одинаковые заголовки, команды,
  версии и список non-goals; литературная идентичность не требуется.

## 12. Критерий готовности

Этап готов, когда новый пользователь из README может правильно ответить:

1. Probrel — DSL/PPL или general-purpose language;
2. какие модели являются его сильной стороной;
3. когда лучше выбрать Stan/PyMC/NumPyro/Turing/Gen;
4. что именно детерминизм и типы гарантируют, а что не гарантируют;
5. каким опубликованным тестом подтверждено каждое сильное утверждение.
