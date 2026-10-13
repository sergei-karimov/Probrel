# Cyber-loss prototype

The executable model is [`examples/cyber_loss.ksr`](../examples/cyber_loss.ksr).
It uses synthetic coefficients only.

The model draws one Gamma bad-year factor (Kestrel's second Gamma parameter is a
rate), then draws C/I/A incident counts from Poisson distributions and sums Gamma
severities recursively.  `LossParts` shows
the deterministic expense allocation and checks that the components add to
`total`.  The Kestrel run prints the frequency, mean, median and 99th percentile
of the simulated annual total, followed by mean and q99 for separate C, I and A
diagnostic distributions. The total shares one bad-year factor across C/I/A;
the separate diagnostic queries draw their own factors.

Run it with:

```text
cargo run -p kestrel-cli -- run examples/cyber_loss.ksr --seed 7
cat > /tmp/company.json <<'JSON'
{"country":"US","industry":9999,"revenue":25.0,"employees":180,"personal_records":12000,"protection_score":0.7}
JSON
cargo run -p kestrel-cli -- run examples/cyber_loss.ksr --input /tmp/company.json --seed 7
python3 scripts/cyber_loss_oracle.py --seed 7
cargo build -q -p kestrel-cli
python3 scripts/cyber_loss_gate.py --binary target/debug/kestrel --input /tmp/company.json --seed 7
# Без --seed gate проверяет seed 7, 19 и 101.
```

`--input` is a Native host feature. It reads a JSON object and replaces the
record literal marked with `// native-input: variable` in the source. The
marker can name any record with primitive `String`, `Int`, `Float`, or `Bool`
fields; Kestrel itself still has no file or JSON operations.

The gate compares the Kestrel mean and quantiles with the analytic and
independent Monte Carlo oracle values using fixed relative tolerances. Individual
samples do not match because the oracle uses Python's independent random
generator. Coefficients,
country and industry tables, external files, RabbitMQ, portfolio aggregation and
real insurance data are deliberately outside this first prototype.
