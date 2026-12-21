# Probrel

**Probrel — типизированный детерминированный DSL вероятностного программирования для небольших аудируемых моделей с дискретной и динамической структурой.**

[English](README.md) · Русский

Модель — обычная программа: часть значений берётся из распределений, часть
фактов объявляется наблюдёнными, а стратегия вывода записана в самой программе.
Жертва или преступник человек, сделавший 6, 7 и 9 звонков в день?

```probrel
enum Role { Victim, Perpetrator }

model who(calls: List<Int>) -> Role {
    let role = sample(Categorical([(Victim, 0.5), (Perpetrator, 0.5)]))
    let rate = match role {
        Victim => 3.0
        Perpetrator => 8.0
    }
    for c in calls {
        observe(Poisson(rate), c)
    }
    role
}

let post = infer(Enumerate, who([6, 7, 9]))
print(post.prob(Victim))
print(post.log_evidence)
```

`Enumerate` перебирает скрытую роль точно и печатает `P(Victim)` и `log Z`:

```text
0.0013883588819953777
-6.8502839932154
```

## Установка и запуск

Нужен Rust 1.85 или новее; версия toolchain закреплена в `rust-toolchain.toml`.

```bash
cargo build
cargo run -p probrel-cli -- check examples/victim_or_perp.probrel
cargo run -p probrel-cli -- run examples/victim_or_perp.probrel
cargo run -p probrel-cli -- run examples/coin.probrel --seed 7
cargo run -p probrel-cli -- dump examples/coin.probrel --stage core
```

| команда | что делает |
|---|---|
| `probrel check FILE.probrel` | разбор, типы и эффекты; молчит, если всё в порядке |
| `probrel run FILE.probrel` | выполняет программу: вывод в stdout, диагностика в stderr |
| `probrel dump FILE.probrel --stage tokens\|ast\|hir\|core` | печатает промежуточное представление |

У `run` есть `--seed` (по умолчанию `0`), `--fuel` (топливо каждого выполнения, 10⁸; [что оно считает](docs/integrations/rust.md#runoptions-and-limits)),
`--max-paths` (предел путей `Enumerate`, 10⁶) и `--max-depth` (предел
вложенности `infer`, 16, не больше 512). Один и тот же seed на одной платформе и закреплённом
toolchain даёт тот же вывод. Коды выхода: `0` успех, `1` ошибка компиляции, `2`
ошибка выполнения, `64` неверные аргументы или нечитаемый файл, `70` внутренняя
ошибка. У каждой ошибки стабильный код `Pdddd`; у ошибок компиляции и выполнения
есть ещё и спан в исходнике. С `--format json` вместо текста печатается один
машиночитаемый документ.

## Зачем Probrel

Для небольших моделей с дискретной или динамической структурой — скрытые
состояния, рекурсия, агенты, рассуждающие об агентах, — которые нужно проверить,
воспроизвести и отдать на review. Кому подходит, что обещано и каким тестом это
проверено — в [`docs/why-probrel.md`](docs/why-probrel.md); когда лучше выбрать
Stan, PyMC, NumPyro, Turing, Gen или WebPPL — в [`docs/comparison.md`](docs/comparison.md).

## Примеры

| пример | что показывает |
|---|---|
| [`coin.probrel`](examples/coin.probrel) | минимальное непрерывное апостериорное распределение и ограничения `MH` |
| [`victim_or_perp.probrel`](examples/victim_or_perp.probrel) | точный вывод по дискретной скрытой переменной |
| [`surveillance_hmm.probrel`](examples/surveillance_hmm.probrel) | последовательная модель и `SMC` |
| [`recursive_tree.probrel`](examples/recursive_tree.probrel) | переменное число случайных выборов |
| [`nested_agents.probrel`](examples/nested_agents.probrel) | вложенный `infer`: агент рассуждает о выводе другого агента |
| [`invalid_effect.probrel`](examples/invalid_effect.probrel) | запрет `sample` в `fn` при компиляции (`P0301`) |
| [`bounded_failure.probrel`](examples/bounded_failure.probrel) | предсказуемый отказ по лимиту ресурсов (`P0508`) |

Каждый пример начинается с вопроса, стратегии, ожидаемого ответа и ограничений и
выполняется в тестах. Демонстрации интеграции — synthetic cyber-loss prototype и
поток признаков через RabbitMQ — в [`docs/demos/`](docs/demos/cyber-loss.md).

## Чего Probrel не делает

<!-- non-goals:start -->
- язык общего назначения или замена Python, Julia и R;
- платформа обучения или исполнения нейросетей;
- tensor- или GPU-фреймворк;
- система больших данных или распределённый runtime;
- универсальный ETL-runtime с собственной сетью, БД, CSV, regex и UI;
- конкурент Stan и PyMC в непрерывных дифференцируемых моделях (нет autodiff, HMC/NUTS и вариационного вывода);
- способ превратить уверенность LLM в калиброванную вероятность;
- автоматическое доказательство корректности вероятностной модели;
- система принятия решений без проверки человеком.
<!-- non-goals:end -->

## Документация

- [`docs/language/`](docs/language/README.md) — синтаксис, типы, эффекты, встроенные функции; [диагностика](docs/language/diagnostics.md);
- [`docs/inference/`](docs/inference/README.md) — стратегии вывода и когда какая применима;
- [`docs/integrations/`](docs/integrations/rust.md) — использование Probrel из [Rust](docs/integrations/rust.md) и через [JSON CLI](docs/integrations/json-cli.md);
- [`docs/architecture.md`](docs/architecture.md) — устройство компилятора и машины;
- [`docs/conformance.md`](docs/conformance.md) — что проверяет конформная рамка;
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — проверки и правила разработки;
- [`docs/migration/0.3.md`](docs/migration/0.3.md) — что изменилось в 0.3.0;
- [`docs/migration/0.2-rename.md`](docs/migration/0.2-rename.md) — переход на имя Probrel.

## Состояние

Версия 0.3.1. Работают типы и эффекты `fn`/`model`, десять распределений,
пять стратегий вывода — `Forward`, `Enumerate`, `Importance`, `MH`, `SMC` — и
вложенный `infer`. Сообщения диагностик на русском языке.

## Лицензия

[Apache License 2.0](LICENSE) (`Apache-2.0`).
