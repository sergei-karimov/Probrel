# Диагностика

У каждой ошибки стабильный код и спан в байтах; сообщения на русском,
подсветка исходника — через `ariadne`.

| Диапазон | Чему принадлежит |
|---|---|
| P00xx | лексер и парсер |
| P01xx–P04xx | имена, типы, эффекты, образцы |
| P05xx | выполнение: арифметика, списки, несравнимые значения, лимит шагов, вероятностные конструкции, неопределённый результат числа (`P0514`) |
| P90xx | окружение (host): файлы, аргументы CLI, лимиты, Native input, отмена |

```
[P0501] Error: деление на ноль
   ╭─[ program.probrel:2:7 ]
   │
 2 │ print(2 / 0)
   │       ──┬──
   │         ╰──── деление на ноль
───╯
```

## Коды

Код определяет фазу (`phase`) и стабильный ключ сообщения (`message_key`);
оба попадают в JSON-документ и в `Diagnostic` Rust API. Таблицы совпадают с
`probrel::registry::LANGUAGE` и `probrel::registry::HOST`; тесты сверяют реестр с
кодами в крейтах и эти таблицы — с реестром.

### Коды языка

| код | phase | message_key |
|---|---|---|
| `P0001` | `lex` | `lex.unexpected_char` |
| `P0002` | `lex` | `lex.unterminated_comment` |
| `P0003` | `lex` | `lex.int_overflow` |
| `P0004` | `lex` | `lex.bad_escape` |
| `P0010` | `parse` | `parse.expected` |
| `P0011` | `parse` | `parse.one_tuple` |
| `P0012` | `parse` | `parse.too_deep` |
| `P0101` | `name` | `name.unknown` |
| `P0102` | `name` | `name.duplicate` |
| `P0103` | `name` | `name.unknown_type` |
| `P0104` | `name` | `name.type_arity` |
| `P0105` | `name` | `name.top_level_let_in_body` |
| `P0106` | `name` | `name.not_in_call_position` |
| `P0107` | `name` | `name.unknown_field` |
| `P0108` | `name` | `name.missing_field` |
| `P0109` | `name` | `name.duplicate_field` |
| `P0110` | `name` | `name.record_positional` |
| `P0201` | `type` | `type.mismatch` |
| `P0202` | `type` | `type.arg_count` |
| `P0203` | `type` | `type.not_a_function` |
| `P0204` | `type` | `type.infinite` |
| `P0205` | `type` | `type.not_numeric` |
| `P0206` | `type` | `type.bad_named_argument` |
| `P0207` | `type` | `type.too_deep` |
| `P0208` | `type` | `type.too_large` |
| `P0301` | `effect` | `effect.outside_model` |
| `P0401` | `pattern` | `pattern.non_exhaustive` |
| `P0402` | `pattern` | `pattern.unreachable_arm` |
| `P0403` | `pattern` | `pattern.refutable` |
| `P0404` | `pattern` | `pattern.too_large` |
| `P0501` | `runtime` | `runtime.arithmetic` |
| `P0502` | `runtime` | `runtime.list` |
| `P0503` | `runtime` | `runtime.not_comparable` |
| `P0504` | `runtime` | `runtime.out_of_fuel` |
| `P0505` | `runtime` | `runtime.probabilistic` |
| `P0506` | `runtime` | `runtime.bad_parameter` |
| `P0507` | `runtime` | `runtime.no_support` |
| `P0508` | `runtime` | `runtime.too_many_paths` |
| `P0509` | `runtime` | `runtime.too_deep` |
| `P0510` | `runtime` | `runtime.not_applicable` |
| `P0512` | `runtime` | `runtime.zero_likelihood` |
| `P0513` | `runtime` | `runtime.observe_empirical_continuous` |
| `P0514` | `runtime` | `runtime.undefined` |

`P0511` выведен из употребления и не выдаётся.

### Host-коды

Ошибки окружения вокруг программы. У всех фаза `host` и нет спана; human CLI
печатает их как `[P9xxx] probrel: <сообщение>`. Когда выдаётся каждый код —
в [`json-cli.md`](../integrations/json-cli.md#host-codes).

| код | phase | message_key | status |
|---|---|---|---|
| `P9001` | `host` | `host.source_too_large` | `usage_error` |
| `P9002` | `host` | `host.output_limit` | `runtime_error` |
| `P9003` | `host` | `host.path_escape` | `usage_error` |
| `P9004` | `host` | `host.source_unreadable` | `usage_error` |
| `P9005` | `host` | `host.source_not_utf8` | `usage_error` |
| `P9006` | `host` | `host.source_extension` | `usage_error` |
| `P9007` | `host` | `host.legacy_extension` | `usage_error` |
| `P9008` | `host` | `host.bad_limit` | `usage_error` |
| `P9009` | `host` | `host.bad_arguments` | `usage_error` |
| `P9010` | `host` | `host.input_unreadable` | `usage_error` |
| `P9011` | `host` | `host.input_too_large` | `usage_error` |
| `P9012` | `host` | `host.input_invalid_json` | `usage_error` |
| `P9013` | `host` | `host.input_not_object` | `usage_error` |
| `P9014` | `host` | `host.input_marker` | `usage_error` |
| `P9015` | `host` | `host.input_missing_field` | `usage_error` |
| `P9016` | `host` | `host.input_extra_field` | `usage_error` |
| `P9017` | `host` | `host.input_wrong_type` | `usage_error` |
| `P9018` | `host` | `host.input_unrepresentable` | `usage_error` |
| `P9020` | `host` | `host.cancelled` | `runtime_error` |

`P9003` зарезервирован и не выдаётся, `P9019` не используется.
