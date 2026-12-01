# Output and exit codes

What a run leaves behind, and what a script can rely on: the report in the shell, its exports, every request as CSV, the JSON report and its schema, thresholds that set the exit code, live metrics for Prometheus, and the exit codes themselves.

## The report in the shell

Every screen leaves its report in the scrollback when you quit: the verdict and its findings for a run, the table and the estimate for a ramp, the summary for a ping, the report for the logs. Coloured when the shell shows colour, plain with `NO_COLOR`.

## Without a terminal

Piped, redirected, or run by a script, pepe doesn't try to draw: the run goes to its end and the report the dashboard would have left is printed, the same verdict and findings, so a forgotten `--json` costs nothing. `--snapshot` and `--metrics` work as they do on the dashboard. A ramp prints its steps and estimate; API mode needs its endpoints picked on the command line (`--all`, `--tag`, `--only`), since there is no plan screen to pick them on. A ping prints a line per ping, then its summary.

```bash
pepe -z 30s -c 20 https://example.com > run.txt
pepe ramp https://example.com --to 200 | tee ramp.txt
```

## Exports

```bash
pepe -z 5m -c 50 --fail-if 'p99 > 300ms' --export checkout.html --export checkout.md https://api.example.com/checkout
pepe export report.json --to all             # any run's, ramp's or ping's JSON report, recorded runs too
```

A run's report comes in six shapes, the extension saying which:

| File | What it is |
| --- | --- |
| `.html` | A page for people who weren't at the terminal: one self-contained file, nothing fetched and nothing run, light or dark as the reader's system is. Pepe's face for the verdict, the run in a sentence, the numbers that matter, the run's curves second by second with what changed marked on them, the latency from p50 to the max, where the time went, each `--fail-if` with what was measured, for a saved test how it compares with its last recorded run, what pepe found with the first body of each failure, the answers, the endpoints or steps, the slowest requests. A ramp's page draws throughput and p99 as the concurrency rose |
| `.json` | The report, as `--json` prints it |
| `.md` | A summary for a pull request or an issue: the verdict, a table of the numbers, the thresholds, the comparison, what pepe found, the command |
| `.txt` | What pepe prints when you quit |
| `.csv` | The run's numbers a row at a time: a second for a run, a step for a ramp, a target for a ping |
| `.xml` | JUnit XML, so a CI system shows the thresholds as test results ([JUnit](#junit-xml)) |

- **During or after a run on screen**, F4 opens the export page: each shape, or all of them, saved to `exports/` (the place can be changed there), the page opened in the browser if you like; the summary copied, ready to paste; the verdict sent to the run's webhooks now. It takes the run as it stands, so an export mid-run has what the run has so far.
- **On the command line**, `--export FILE` writes the report there as the run ends, in the format its extension says; repeat it for more, or say `export = ["checkout.html", "checkout.md"]` in a `pepe.toml`.
- **Afterwards**, `pepe export REPORT.json` makes any of them from a report already written (`--json`, `--snapshot`, a recorded run in `.pepe/runs/`): `-o FILE` says where and, by its extension, what; `--to html|json|md|txt|csv|xml|all` says what when `-o` doesn't; `--open` opens it. A report keeps its minutes rather than its seconds, so a page made from one has a point a minute, and no thresholds or comparison.

### JUnit XML

```bash
pepe -n 2000 -c 20 --fail-if 'p99 > 300ms' --fail-if 'errors > 1%' --export pepe.xml "$URL"
pepe ping "$URL" -n 20 --slo total=500,ttfb=200 --json > ping.json; pepe export ping.json --to xml
pepe logs /var/log/nginx/access.log --since 15m --fail-if '5xx > 2%' --export nginx.xml
```

`.xml` is a JUnit suite, which GitLab, Jenkins, Azure Pipelines, CircleCI and the test-report actions of GitHub show as tests. Each test is one thing the run was held to:

- **`answered`**: the run itself, failed when nothing answered (no response of any status), with the numbers in its output when it passed.
- **`fail if p99 > 300ms`**: a `--fail-if`, failed when crossed, with what was measured as its message: `p99 was 412ms`.
- **`TARGET slo total under 500ms`**: a ping's `--slo`, target by target, failed with the worst it saw; and `TARGET answered` for each target.
- **`until p99 > 500ms`**: the condition that stopped a ramp, passed, saying at what concurrency.
- A report of `pepe logs` has its `--fail-if` limits, and `read` with the verdict.

The same report gives the same file, byte for byte: no clock, no host. The `--fail-if` limits of a run are held as it ends, so they are in its `--export` and the F4 page; a run's JSON report doesn't keep them, so `pepe export` of one has its `answered` test only. A ping's limits and the logs' are in their reports, and come back from them.

## Every request

```bash
pepe -z 1m -c 50 --requests-csv requests.csv https://example.com
```

`--requests-csv FILE` writes every request of a run, a ramp, an API run, a flow or a replay to a CSV file as it goes, a line each, for a spreadsheet or a notebook; `--export .csv` stays a row a second. The lines are written through a buffer as results are collected, so a run of millions of requests holds none of them, and the file is whole once the run ends.

| Column | What |
| --- | --- |
| `time` | When the request went out, UTC, to the millisecond |
| `at_s` | When it went out, in seconds from the start of the run |
| `endpoint` | The endpoint of `pepe api`, the step of `pepe flow`, the URL of `pepe replay`; empty for a plain run |
| `status` | The status; empty when nothing answered |
| `ok` | `true` for a 2xx |
| `latency_ms`, `ttfb_ms`, `download_ms` | The whole request, until the response's head, and its body |
| `dns_ms` | The DNS lookup, on the requests that measured one (about one a second) |
| `waited_ms` | Under `--rate`, how late it went out, every connection being busy |
| `bytes` | The body's bytes |
| `error` | Why it failed: `HTTP 503`, or the error's words |

The warm-up's requests are left out, as they are of everything else. `requests-csv = "requests.csv"` in a `pepe.toml` does the same. A ping has `--csv` for its lines.

## JSON output

`--json` skips the dashboard, runs to completion and prints a report to stdout. Press Ctrl-C to stop early; the report then has `"interrupted": true`. Notes and errors go to stderr, so stdout stays valid JSON.

```bash
pepe --json -n 1000 -c 20 https://example.com > results.json
jq '.summary.latency.p99_ms' results.json
```

```json
{
  "schema_version": 1,
  "target": { "mode": "run", "method": "GET", "url": "https://example.com", "concurrency": 20 },
  "summary": {
    "total_requests": 1000,
    "successful_requests": 1000,
    "failed_requests": 0,
    "http_errors": 0,
    "timeout_errors": 0,
    "connection_errors": 0,
    "interrupted": false,
    "duration_ms": 1843.2,
    "requests_per_second": 542.5,
    "data_transfer_bytes": 1256000,
    "latency": { "min_ms": 9.1, "max_ms": 212.4, "avg_ms": 36.1, "std_dev_ms": 18.0,
                 "median_ms": 31.9, "p90_ms": 58.2, "p95_ms": 71.0, "p99_ms": 120.3,
                 "phases": { "connect": { "count": 20, "median_ms": 12.0, "p99_ms": 30.1, "max_ms": 31.0 },
                             "first_byte": { "count": 1000, "median_ms": 28.0, "p99_ms": 110.2, "max_ms": 201.0 },
                             "download": { "count": 1000, "median_ms": 0.4, "p99_ms": 2.1, "max_ms": 11.0 },
                             "dns_lookup_avg_ms": 1.2 } },
    "status_codes": { "200": 1000 },
    "server_timing": { "responses": 1000, "total": { "count": 1000, "median_ms": 24.1, "p90_ms": 40.2, "p99_ms": 88.0 },
                       "segments": { "db": { "count": 1000, "median_ms": 18.3, "p90_ms": 31.0, "p99_ms": 70.2 },
                                     "app": { "count": 1000, "median_ms": 5.8, "p90_ms": 9.1, "p99_ms": 17.9 } } },
    "slowest_requests": [ { "at_s": 1.204, "latency_ms": 212.4, "status": 200,
                            "request_id": "8f3c1a2e-7b9d", "id_header": "x-request-id" } ],
    "anomalies": [ { "at_s": 26.0, "kind": "latency", "text": "p99 jumped 4.5× to 45ms at 26s" } ],
    "failures": [ { "cause": "HTTP 503", "count": 3, "example_body": "upstream unavailable" } ]
  },
  "generator": { "threads": 1, "peak_busy_percent": 12 },
  "timeline": [ { "at_s": 60, "requests_per_second": 540.1, "errors_per_second": 0, "p50_ms": 31.0, "p90_ms": 57.9, "p99_ms": 118.0 } ],
  "verdict": { "level": "healthy", "findings": [ { "level": "healthy", "text": "No failed requests" },
                                                 { "level": "healthy", "text": "Tight latency: p99 is 3.8× the median" } ] }
}
```

| Section | What it holds |
| --- | --- |
| `target` | What was tested and with what load: `mode` (run, ramp, api, flow, replay), `method`, `url`, `concurrency` |
| `summary` | The counts, `duration_ms`, `requests_per_second`, `data_transfer_bytes`, `latency` with its percentiles, `quantiles_ms` (the distribution, finer in the tail, which `pepe compare` reads its noise from) and `phases`, `status_codes`, and, when there is something to say, `server_timing`, `slowest_requests`, `anomalies` and `failures` by cause with the first body of each. Under `--rate`, `schedule`: `paced_requests`, `late_requests` (started a millisecond or more after their slot, every connection being busy), `late_percent`, `wait_ms` and `response_time_ms` (the latency counted from the slot, each `median`, `p90`, `p99`, `max`) |
| `verdict` | What the dashboard would have said: `level` (healthy, degraded, failing) and `findings`, each with a level and its text, including where the time went |
| `generator` | pepe's own load: `threads`, `peak_busy_percent` (near 100, pepe was the limit), `warmup_s`, `warmup_requests`, `rate_per_second`, `rate_missed` |
| `timeline` | One point per minute over the whole run, for runs over a minute |
| `snapshot` | With `--snapshot`: when it was written and whether the run was still going |
| `endpoints`, `flow`, `replay` | API mode, flows and replays: one entry per endpoint, step or URL |

Ramps print their own shape (every step, `findings`, `capacity`, `holds_concurrency`), pings theirs (every target with its latency, phases, TLS, certificate, SLO and findings), compares theirs (the verdict, each change, the badge), and the logs theirs.

## The schema

Every report starts with `"schema_version": 1`: fields are added within a version and never renamed, so a script can depend on the names. The JSON Schema of each report kind is in every release archive under `schema/`, at `https://pepe.mhaimdat.com/schema/`, and printed by `pepe schema`:

```bash
pepe schema run > run.schema.json
pepe schema ramp
pepe schema ping | jq '.properties.targets.items.required'
pepe schema compare
```

The schemas describe what a report always has and what it has when there is something to say; readers should take an absent optional section as "nothing to say", not an error.

## Thresholds that fail CI

`--fail-if` names what the run must not cross, in the ramp's condition language, and ends with exit code 4 when it does, the report still printed and the condition said on stderr with the number it saw. Repeat it for more than one; every mode that measures requests takes it (a plain run, a ramp, API mode, a flow, a replay, with or without `--json`). `pepe ping` has `--slo` for the same.

```bash
pepe --json -n 2000 -c 20 --fail-if 'p99 > 300ms' --fail-if 'errors > 1%' https://staging.example.com/api
```

```
✖ --fail-if p99 > 300ms: p99 was 412.0ms
```

A condition is `pNN > LATENCY` (any percentile, with a unit: `500ms`, `2s`, `800us`) or `errors > PERCENT`.

## Prometheus metrics

`--metrics :9100` serves the live numbers at `http://localhost:9100/metrics` while the run goes, in Prometheus's text form, so a soak run or a long ping shows up in Grafana next to the server's own metrics. It works with the dashboard and with `--json`, for plain runs, API mode, flows, replays and `pepe ping`; a ramp isn't served, its steps being the point of it. `:9100`, `9100` and `host:port` are all addresses; the one it listens on is printed to stderr at the start.

```bash
pepe -z 6h -c 50 --metrics :9100 https://example.com
pepe ping https://example.com --metrics 127.0.0.1:9100
curl -s localhost:9100/metrics
```

A load run has `pepe_requests_total`, `pepe_requests_succeeded_total`, `pepe_requests_timed_out_total`, `pepe_requests_errored_total`, `pepe_responses_total{status}`, `pepe_failures_total{cause}`, `pepe_response_bytes_total`, `pepe_cache_hits_total`, `pepe_requests_per_second` and `pepe_errors_per_second` over the last second, `pepe_latency_seconds{quantile}` (0.5, 0.9, 0.95, 0.99) and `pepe_first_byte_seconds{quantile}` so far, the histogram `pepe_request_duration_seconds` with fixed buckets from 1 ms to 30 s, `pepe_concurrency` and `pepe_run_elapsed_seconds`. Every line carries `target="GET https://…"`, and in API mode, a flow or a replay the same again per row, with `row="GET /pets/{id}"`.

A ping has `pepe_ping_sent_total`, `pepe_ping_answered_total`, `pepe_ping_lost_total`, `pepe_ping_timed_out_total`, `pepe_ping_slo_broken_total`, `pepe_ping_up`, `pepe_ping_last_seconds`, `pepe_ping_loss_ratio`, `pepe_ping_latency_seconds{quantile}`, `pepe_ping_jitter_seconds`, `pepe_ping_phase_seconds{phase}` (the median of dns, connect, tls, tls_resumed, ttfb and download), `pepe_ping_responses_total{status}`, `pepe_ping_tls_resumed_total`, `pepe_ping_cert_not_after_seconds` and the histogram `pepe_ping_duration_seconds`, each per `target`. The page is rendered once a second at most, whatever scrapes it.

## Soak runs

`--snapshot FILE` writes the JSON report so far every minute, whole or not at all, and once more at the end, with a minute-by-minute `timeline`, so a long run's numbers survive a crash or a lost terminal ([Load testing: soak runs](load-test.md#soak-runs)).

## Exit codes

| Code | Means |
| --- | --- |
| 0 | The run went as asked; `pepe compare` found no regression |
| 1 | It couldn't start (a bad file, no endpoint to run), nothing ever answered (a ping), `pepe compare --gate` found a regression, or `pepe self-update --check` found a newer release |
| 2 | A usage error: a flag or a value pepe doesn't take, or nothing to run |
| 4 | A limit was crossed: `--fail-if` on a run, `--slo` on a ping |
| 130 | Interrupted with Ctrl-C while the screen couldn't be left cleanly |

The report is printed before a non-zero code, so what crossed the limit is still there to read.
