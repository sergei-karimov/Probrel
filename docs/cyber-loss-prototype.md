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
cargo run -p kestrel -- run examples/cyber_loss.ksr --seed 7
python3 scripts/cyber_loss_oracle.py --seed 7
```

The oracle uses Python's independent random generator, so individual samples do
not match.  Its mean and quantiles are a distribution-level check.  Coefficients,
country and industry tables, external files, RabbitMQ, portfolio aggregation and
real insurance data are deliberately outside this first prototype.
