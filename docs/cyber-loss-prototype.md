# Cyber-loss prototype

The executable model is [`examples/cyber_loss.probrel`](../examples/cyber_loss.probrel).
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

## Feature stream demo

The separate [`feature_update.probrel`](../examples/feature_update.probrel) example
accepts three probabilities from a feature producer and updates the event
probability. Each update is the arithmetic mean of the previous probability and
the three incoming feature probabilities:

```text
updated = (prior + weapon + uniform + raised_arm) / 4
```

The first event uses a prior of `0.5`; later events use the last accepted
probability for that job and entity. The consumer records its sequence,
event ID and probability in the JSONL result ledger, so restarting it with the
same output file restores ordering and duplicate detection.

Run the broker-backed flow locally:

```text
python3 -m pip install -r requirements-feature-stream.txt
docker compose -f docker-compose.feature-stream.yml up -d --wait
python3 scripts/run_feature_stream.py --seed 7 --output /tmp/feature-results.jsonl
cat /tmp/feature-results.jsonl
```

The orchestration starts RabbitMQ, publishes
[`feature_stream.jsonl`](../examples/feature_stream.jsonl), consumes all five
deliveries and writes one result per unique event. The expected output is
[`feature_stream.expected.jsonl`](../tests/feature_stream.expected.jsonl).
For a local model-only run that does not require Docker or `pika`, add
`--offline`. The RabbitMQ queue is purged at the start of each orchestration
run to make fixture playback repeatable.

Online chart streaming is a future Runtime adapter: it should replay points
after the client's last sequence, then continue with live updates. The model
and Pure Core remain independent of the browser and transport.
