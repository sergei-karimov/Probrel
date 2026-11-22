# Probrel stage 5 — воспроизводимый benchmark против Gen, Turing, WebPPL и NumPyro

**Дата:** 2026-11-22
**Статус:** draft для review пользователя; builder check закрыт
**Зависимости:** stage 3 — machine protocol; stage 4 — modules и diagnostics
**Версия Probrel под тестом:** 0.4.x с точным commit hash в manifest
**Разблокирует:** проверяемые performance/capability claims

## 1. Цель

Создать не рекламный рейтинг, а воспроизводимый набор свидетельств о том, где
Probrel полезен и какой ценой. Сравниваются:

- Probrel;
- Gen.jl;
- Turing.jl;
- WebPPL;
- NumPyro.

Benchmark обязан различать **возможность выразить модель**, **точность вывода**,
**стоимость выполнения**, **воспроизводимость** и **качество diagnostics**. Один
сводный «общий балл языка» запрещён.

## 2. Цели, не-цели и анти-цели

**Цели.**

- Одинаковые generative models и observables, насколько позволяет система.
- Независимый oracle для каждого численного сценария.
- Pin версий, environments, hardware metadata и raw results.
- Capability result `supported/unsupported/partial`, не скрывающий пробелы.
- Отдельные cold-start, warm execution, accuracy и memory measurements.
- Автоматизированная оценка diagnostics по ошибочному corpus.

**Не-цели.**

- Доказать, что один язык «лучший».
- GPU, TPU, distributed execution или neural components.
- Сравнение со Stan/PyMC в первом выпуске: выбранные системы уже покрывают
  host-language, standalone и programmable-inference подходы; расширение списка
  требует отдельной версии suite.
- Microbenchmarks lexer/parser или отдельных math functions.
- Ручная оптимизация чужой системы без такой же возможности для остальных.

**Анти-цели.**

- Сравнить разные математические модели под одинаковым названием.
- Объявить `unsupported` проигрышем со временем `∞` или нулевым score.
- Подбирать seed/tolerance после просмотра финальных результатов.
- Смешивать compile/startup time с inference time без отдельного поля.
- Публиковать только агрегаты без raw samples и command lines.

## 3. Структура suite

```text
benchmarks/cross-ppl/
  README.md
  manifest.toml
  harness/
  schemas/
  oracles/
  scenarios/
    recursive_tree/
    dynamic_mixture/
    discrete_hmm/
    nested_inference/
    reproducibility/
    diagnostics/
  systems/
    probrel/
    gen/
    turing/
    webppl/
    numpyro/
  environments/
  results/
```

Каждый scenario содержит language-neutral model statement, input fixtures,
oracle, target observables, допустимые algorithms и per-system implementation.
System adapter принимает JSON request на stdin и возвращает один JSON result на
stdout; служебный logging идёт в stderr.

## 4. Зафиксированные сценарии

### 4.1 `recursive_tree`

Galton–Watson binary tree с maximum depth 10: узел на depth `< 10` имеет двух
детей с вероятностью `0.43`, иначе является leaf. Observable — total node count;
условие — total leaves ≥ 4. Проверяются recursion и случайное число choices.

- Oracle: независимый dynamic-programming exact distribution.
- Основной query: posterior mean node count и `P(count ≥ 15)`.
- Probrel strategies: Enumerate для уменьшенного depth 5; Importance/MH для 10.
  Depth считается от root с depth 0. Depth 5 выбран нормативно: ordered exact
  trace space содержит 458 330 путей и укладывается в default `max_paths`; depth
  6 содержит более 210 млрд путей и используется отдельным expected
  budget-failure case, а не timed exact fixture.

### 4.2 `dynamic_mixture`

Число mixture components `K ~ UniformInt(1, 5)`. Для каждого component
сэмплируется centre из `Categorical([(-2.0, 0.5), (2.0, 0.5)])`. Для каждого из
наблюдений `[-2.2, -1.8, 1.7, 2.1, 1.9, -2.0]` latent assignment равномерно
выбирается из `[0, K)`, после чего значение наблюдается под
`Normal(centre[assignment], 0.5)`. Observable — `K`; duplicate centres законны.
Число random choices зависит от sampled K.

- Oracle: exhaustive enumeration independent Python implementation.
- Query: posterior table `P(K=k)` и log evidence.
- Сценарий измеряет dynamic trace structure отдельно от recursion.

### 4.3 `discrete_hmm`

Три hidden states `Calm`, `Planning`, `Imminent`; initial distribution
`[0.9, 0.1, 0.0]`; transition rows `[0.8, 0.2, 0.0]`, `[0.1, 0.7, 0.2]`,
`[0.0, 0.3, 0.7]`; Poisson emission rates `[1.0, 4.0, 9.0]`; observations
`[1, 0, 2, 5, 4, 8, 11]`. Observable — final state и log evidence.

- Oracle: forward algorithm в independent high-precision arithmetic.
- Query: три posterior probabilities и log evidence.
- Systems могут использовать native enumeration/marginalization/SMC, но модель и
  budgets публикуются.

### 4.4 `nested_inference`

Role имеет prior `Victim/Perpetrator = 0.5/0.5`; число calls наблюдается под
`Poisson(3.0)` для Victim и `Poisson(8.0)` для Perpetrator. Два внутренних
`Enumerate` получают calls `4` и `9`; внешняя модель независимо сэмплирует роль
из каждого posterior и возвращает число Victim среди двух результатов. Query —
распределение по `0`, `1`, `2`.

- Oracle: явное суммирование конечного пространства.
- Вложенный inference должен происходить в model semantics. Ручная предварительная
  подстановка заранее вычисленного posterior считается `partial`, не `supported`.
- Если система не предоставляет nested inference с эквивалентной семантикой,
  adapter возвращает `unsupported` с причиной.

### 4.5 `reproducibility`

Три предыдущих sampling-сценария выполняются 20 раз с одним seed и 20 раз с
разными seeds.

- Same system/version/platform + same seed: serialized result и sample digest
  должны совпасть byte-for-byte.
- Different seeds: хотя бы два sample digests различаются, если posterior не
  вырожден.
- Cross-platform bitwise claim измеряется только для Probrel на Linux x86_64 и
  macOS arm64; другие системы не штрафуются за отсутствие такого обещания.

### 4.6 `diagnostics`

24 ошибочные программы, по четыре случая в каждом из шести классов:

1. syntax/recovery;
2. unknown/duplicate names;
3. type mismatch;
4. probabilistic effect misuse;
5. invalid distribution/strategy parameters;
6. resource exhaustion/runtime numeric failure.

Для embedded systems corpus использует максимально близкую native notation.
Оцениваются: no crash, phase, primary location, identification of culprit,
expected/actual type там, где применимо, и machine-readable stable category.
Если система не имеет статической проверки класса, runtime error может получить
частичный результат, но это явно отражается.

## 5. Capability manifest

Каждая пара system/scenario до performance run получает один статус:

- `supported` — эквивалентная модель и query без переноса существенного вывода в
  host code;
- `partial` — математически тот же result, но feature эмулируется preprocessing,
  hand-written marginalization или ограниченной моделью;
- `unsupported` — публичный API/семантика не позволяет честную реализацию;
- `broken` — feature заявлен, implementation существует, но verification не
  проходит.

Статус, причина и ссылка на upstream docs входят в checked-in manifest. Изменить
статус после run можно только отдельным reviewed commit.

## 6. Fairness rules

- CPU-only, один process и один logical core; internal multithreading выключен.
- Одинаковые input data и target observables.
- Language/system versions и dependency hashes pinned до первого измерения.
- Каждая implementation проходит oracle verification до timing.
- Допустим idiomatic native inference algorithm. Suite не заставляет NumPyro
  имитировать trace MH или Probrel — NUTS.
- Для каждого system допускается один reviewed tuning pass на public pilot seeds;
  final seeds закрыты до фиксации configs.
- Hand-written oracle или analytic shortcut нельзя использовать в timed adapter.
- Startup/compile/JIT warmup измеряются, но не входят в warm inference time.
- Source LOC публикуется как descriptive metric, не quality score.

## 7. Два performance tracks

### 7.1 Fixed configuration

Scenario manifest задаёт один algorithm/config для каждой системы и одинаковое
число retained samples/particles там, где понятие сопоставимо. Измеряются:

- process cold wall time;
- setup/compile/JIT time;
- warm inference wall time;
- peak RSS;
- oracle error;
- ESS, если система его корректно предоставляет.

### 7.2 Time to quality

Для sampling scenarios заранее задаётся target:

- total variation distance ≤ 0.02 для posterior `K`, HMM state и nested result;
- для `recursive_tree`: absolute posterior mean error ≤ 0.25 и absolute error
  `P(count ≥ 15)` ≤ 0.02; full-PMF TV не используется из-за широкого sparse
  support;
- absolute log-evidence error ≤ 0.05, если query поддерживается;
- не менее 18 из 20 final seeds достигают target.

Sampling adapters возвращают samples либо normalized discrete table. Harness
сам вычисляет empirical table, mean и tail probability; adapter не может
подменить samples analytic shortcut.

Harness выполняет опубликованную геометрическую sweep budget. Результат —
минимальный median wall time configuration, достигший target. Если target не
достигнут, публикуется `target_not_reached` и лучшая измеренная ошибка, не
бесконечное время.

## 8. Measurement protocol

- Один untimed validation run.
- Три warmup run, не входящие в результат.
- 20 measured repetitions fixed track.
- Final report: median, p10, p90 и все raw values.
- Process affinity и environment variables записываются.
- Host metadata: OS image digest, kernel, CPU model, core count, RAM, architecture,
  compiler/runtime versions, git commit, dirty flag.
- Network disabled; dependency environments подготовлены заранее.
- Timeout scenario-specific и равен 10× pilot median, но не меньше 60 секунд;
  timeout является raw outcome.

Harness написан на Python standard library плюс `psutil`; numerical oracle может
использовать pinned `mpmath`. Measurement не импортируется внутрь system process,
чтобы не менять runtime behaviour.

## 9. Result schema и отчёт

Raw result JSONL содержит:

```json
{
  "suite_version": "1.0.0",
  "scenario": "discrete_hmm",
  "system": "probrel",
  "system_version": "0.4.0",
  "capability": "supported",
  "track": "fixed",
  "seed": 101,
  "status": "ok",
  "metrics": {
    "cold_ms": 0.0,
    "setup_ms": 0.0,
    "inference_ms": 0.0,
    "peak_rss_bytes": 0,
    "tv_error": 0.0
  }
}
```

Report генерируется из raw JSONL без ручного копирования чисел. Он показывает:

- capability matrix;
- correctness до performance;
- per-scenario tables/plots;
- fixed и time-to-quality отдельно;
- diagnostics rubric results;
- limitations и failed/unsupported rows;
- точные reproduction commands.

Geometric mean ratios допустимы только внутри одной metric и только для rows,
где все сравниваемые systems достигли quality target. Общий weighted score
запрещён.

## 10. Diagnostics rubric

Каждый corpus case имеет machine-readable expectations. Максимум 5 баллов:

1. процесс не упал и вернул ошибку;
2. правильная phase/category;
3. primary location пересекает labelled culprit span;
4. сообщение/structured fields называют culprit;
5. expected/actual либо actionable constraint присутствует.

Отсутствие stable code не обнуляет остальные пункты, но отражается отдельным
boolean metric. Автоматический matcher работает по structured output, если оно
есть, иначе adapter нормализует human diagnostic без изменения содержания.

## 11. Версионирование

Suite использует semver независимо от Probrel:

- patch — harness/report fix без изменения models/configs;
- minor — новый scenario/system или additive metric;
- major — изменение model, oracle, fairness или target threshold.

Результат всегда ссылается на suite version и immutable environment digests.
Сравнивать результаты разных major versions как одну таблицу нельзя.

## 12. Проверка

- Каждый adapter проходит JSON schema и oracle test.
- Intentional wrong implementation каждого scenario отклоняется до timing.
- Report полностью регенерируется из checked-in raw fixture.
- Harness self-test обнаруживает stdout noise, timeout, malformed JSON, nonzero
  exit, missing metric и process child leak.
- Два последовательных report builds byte-identical, кроме явно вынесенного
  generation timestamp, который не входит в content digest.
- Clean-machine reproduction script создаёт все пять pinned environments.

## 13. Критерий готовности

Этап готов, когда все пять систем имеют reviewed capability status для всех
сценариев, поддерживаемые реализации проходят независимые oracles, raw results и
environment digests опубликованы, а отчёт можно полностью воспроизвести одной
документированной командой без ручного редактирования цифр.
