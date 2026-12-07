# Cyber-loss prototype

> Synthetic prototype: a forward simulation with made-up coefficients, not a
> calibrated insurance model. The broker-backed feature stream that used to be
> described here is in [`feature-stream.md`](feature-stream.md).

The executable model is [`examples/cyber_loss.probrel`](../../examples/cyber_loss.probrel).
It uses synthetic coefficients only.

The model draws one Gamma bad-year factor (Probrel's second Gamma parameter is a
rate), then draws C/I/A incident counts from Poisson distributions and sums Gamma
severities recursively.  `LossParts` shows
the deterministic expense allocation and checks that the components add to
`total`.  The Probrel run prints the frequency, mean, median and 99th percentile
of the simulated annual total, followed by mean and q99 for separate C, I and A
diagnostic distributions. The total shares one bad-year factor across C/I/A;
the separate diagnostic queries draw their own factors.

Run it with:

```text
cargo run -p probrel-cli -- run examples/cyber_loss.probrel --seed 7
cat > /tmp/company.json <<'JSON'
{"country":"US","industry":9999,"revenue":25.0,"employees":180,"personal_records":12000,"protection_score":0.7}
JSON
cargo run -p probrel-cli -- run examples/cyber_loss.probrel --input /tmp/company.json --seed 7
python3 scripts/cyber_loss_oracle.py --seed 7
cargo build -q -p probrel-cli
python3 scripts/cyber_loss_gate.py --binary target/debug/probrel --input /tmp/company.json --seed 7
# Без --seed gate проверяет seed 7, 19 и 101.
```

`--input` is a Native host feature. It reads a JSON object and replaces the
record literal marked with `// native-input: variable` in the source. The
marker can name any record with primitive `String`, `Int`, `Float`, or `Bool`
fields; Probrel itself still has no file or JSON operations.

The gate compares the Probrel mean and quantiles with the analytic and
independent Monte Carlo oracle values using fixed relative tolerances. Individual
samples do not match because the oracle uses Python's independent random
generator. Coefficients,
country and industry tables, external files, RabbitMQ, portfolio aggregation and
real insurance data are deliberately outside this first prototype.
