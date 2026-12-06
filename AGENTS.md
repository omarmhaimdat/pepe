# pepe for agents

pepe is an HTTP load generator and latency tool, one binary: `pepe` (a load
test), `pepe ping` (a request a second, split into DNS, connect, TLS, first
byte and download), `pepe ramp` (find the capacity), `pepe api` (an OpenAPI
spec), `pepe flow` (a sequence of requests), `pepe replay` (an access log),
`pepe logs` (nginx's logs), `pepe compare` (two reports). This file is what
a coding agent needs to call it safely and read the answer. The whole
documentation is at https://pepe.mhaimdat.com/docs/ and in `docs/`.

## Always

- Pass `--json` for a report on stdout, or let stdout be piped for the
  text verdict. There is never a screen to drive.
- End the run: `-n N` for a count, or `-z 30s` for a duration. A ping
  without either runs until stopped.
- Read `schema_version` first; the field names it covers never change.
  `pepe schema run|ramp|ping|compare` prints each report's JSON Schema.
- Use the exit code: 0 as asked; 1 couldn't start, nothing answered, or
  a regression under `pepe compare --gate`; 2 a usage error (including a
  guardrail refusing the run); 4 a limit crossed (`--fail-if`, a ping's
  `--slo`). The report is printed before a non-zero code.
- Only send to what you are allowed to load. A load test is traffic.
- `PEPE_NO_UPDATE_CHECK=1` in the environment keeps the update notice off.

## Guardrails

Set these on every call, or once in a `pepe.toml` next to the code, so a
wrong URL or a wrong number does no harm. They are checked before
anything is sent, in every mode, and a refusal is exit code 2 with the
reason on stderr.

| Flag | Holds |
| --- | --- |
| `--allow-host .example.com` | Every target's host must be `example.com` or under it; `api.example.com` is that host exactly; repeat for more. Every redirect hop is checked too, and a `-p` proxy. A flow step whose host comes from a capture, and a ping of a command (`--cmd`), are refused under it. |
| `--max-requests 5000` | `-n` must be under it, times a flow's steps; `-z` needs a `--rate` that bounds it; a `--warmup` counts too, and needs a `--rate`; a ping needs `-n` or `-z`; a ramp is refused (it has no bound). |
| `--max-rate 500` | `--rate` must be under it, and must be given: without it a run sends as fast as the target answers. A ping's targets over its interval count. |
| `--max-concurrency 64` | `-c` and a ramp's top step must be under it, and so must a change made while the run goes (keys, Slack). |
| `--dry-run` | Says what would be sent, to where and how much (secrets in headers masked), and sends nothing; `--json` gives it as JSON with `"sent": 0`. Use it before the real call when the URL came from input. |

`~/.config/pepe/settings.toml` (the settings page, F2 on a screen) holds
the same keys under `[defaults]` for every run on the machine. Every
place that sets them holds at once: the settings, `./pepe.toml` (even
under `--load` or `--config`) and the command line. Of their caps the
lowest holds, and a host must be allowed by every list that names
hosts, so a flag can tighten a file's guardrails but never loosen them.

```toml
# pepe.toml, next to the code: holds for every run in that directory
allow-host = [".staging.example.com", "localhost"]
max-requests = 10000
max-rate = 500
max-concurrency = 64
```

A test worth keeping: `--keep NAME` writes the settings as given to
`.pepe/tests/NAME.toml` next to the code, then runs; `pepe --load NAME`
runs it again, flags on the command line winning. `--load NAME --keep`
updates it in place. `--record` keeps the run's report under the test
(`.pepe/runs/NAME/<moment>.json`); `pepe rerun NAME --json` runs it,
records it and prints what moved since the run before (`--gate` for
exit 1 on a regression); `pepe history NAME --json` lists the runs;
`pepe compare NAME` holds the last two against each other.

## Diagnose one endpoint

```bash
pepe ping https://api.example.com/health -n 5 --json
```

A host alone (`pepe ping example.com`) is an ICMP echo, as `ping` sends,
with only `dns` and the round trip; give a URL for the phases below.

Read `targets[0]`: `latency_ms` (`min`, `avg`, `max`, `jitter`, `p50`,
`p95`, `p99`); `phases_ms` (`dns`, `connect`, `tls_full`, `tls_resumed`,
`ttfb`, `download`, each `median_ms`, `p99_ms`, `max_ms`; the largest
median is the bottleneck); `loss`, `timeouts`, `failures` by cause;
`tls.cert.days_left`, `tls.cert.valid`; `status_codes`; `findings`, what
to look at, most serious first, each with `level` (`bad`, `warn`,
`note`, `good`) and `text`. `--once` prints the same as a few lines.
`--slo total=500,ttfb=200` adds `slo.pass` and exit code 4 when broken.

## Load-test

```bash
pepe --json -z 30s -c 50 --rate 500 --fail-if 'p99 > 500ms' --fail-if 'errors > 1%' https://api.example.com/health
```

Read `summary`: `total_requests`, `failed_requests`,
`requests_per_second`, `latency.median_ms`, `latency.p99_ms`,
`latency.phases`, `status_codes`, `failures` with the first body of each
cause, `anomalies`. Read `generator.peak_busy_percent`: near 100, pepe
rather than the target was the limit, so add `--threads auto` and run
again. `--rate` is an open loop (arrivals at that rate, as users
arrive); without it the run is a closed loop that finds the most the
target can do. Under `--rate`, `latency` is timed from when each request
went out; `summary.schedule` says how many started late because every
connection was busy (`late_requests`) and `response_time_ms`, the latency
counted from each request's slot, which is what a user on schedule saw.

## Find the capacity

```bash
pepe ramp --json https://api.example.com/health --to 200 --until 'p99 > 500ms'
```

Read `holds_concurrency`, `capacity.requests_per_second` (`null` when
the curve hadn't bent; `extrapolated` when read past the ramp), each
`steps[]`, and `findings`.

## Make it faster, and prove it

```bash
OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4318 ./my-service &
pepe --json --otlp :4318 -n 2000 -c 16 http://localhost:8080/checkout > before.json
```

Each request carries its own `traceparent`; pepe takes the service's
OpenTelemetry spans over OTLP/HTTP at `--otlp` and says where the server's
time went. Read `spans.operations[]`, the most of the slowest requests'
time first: `name`, `service`, `median_ms`, `calls_per_request`,
`share_percent` (its own time over all requests) and
`slowest_share_percent`; `spans.coverage_percent`; and
`summary.slowest_requests[].spent` with its `trace_id`. No spans: the
`verdict` findings say what to set on the service. Change the code behind
the top operation, run again into `after.json`, and `pepe compare` names
what moved inside the service in `operations[]`. As an MCP prompt:
`speed-up`.

## Compare before and after

```bash
pepe --json -n 5000 -c 20 "$URL" > before.json
pepe --json -n 5000 -c 20 "$URL" > after.json
pepe compare before.json after.json --json --gate
```

Read `verdict` (`faster`, `same`, `slower`, `better`, `worse`),
`regression`, `changes[]` with `significant` and `noise_percent`, and
`findings`. Ping reports compare too, phase by phase.

## Watch nginx

```bash
pepe logs /var/log/nginx/access.log /var/log/nginx/error.log --since 15m --json --fail-if '5xx > 2%' --fail-if 'rate < 5/s'
```

Read `verdict.level` and `verdict.findings[]` (`level`, `kind`, `text`,
`path`, `since`, `now`, `usual`): what is out of the usual in the last
minute, most serious first; and `fail_if[]` (`condition`, `held`,
`measured`). A crossed limit is exit code 4. `--webhook` sends the
verdict, so a cron line is an alert. `--path '/api/*'`, `--status 5xx`,
`--host .example.com` and `--until 1h` keep only those lines; rotated
`.gz` files are read as they are. `--serve` shows a person the same
screen as a live web page; the link it prints carries the page's token.

## A whole API, a journey, real traffic

`pepe api openapi.yaml --all --json` (writes need `--include-writes`;
`--set id=1,2,3` gives values) with `endpoints[]`; given the app's base
URL (`pepe api http://localhost:8000`) it looks for the spec where
frameworks serve it and says where in `spec_found`; `pepe init SPEC`
writes a saved test per GET endpoint into `.pepe/tests/`, sending nothing; `pepe flow
checkout.toml --json` with `flow.steps[]`; `pepe replay access.log
--base-url "$STAGING" --json` with `replay.urls[]`.

## The same request in every mode

`-H 'Name: value'`, `-m`, `-d`, `-u`, `-p`, `-k`, `-t`,
`--disable-compression`, `--disable-keepalive`, `--disable-redirects`.
`--curl -- curl ...` takes a request as a curl command.

`--vars users.csv` fills `{{holes}}` in the URL, headers and body from a
CSV file whose first line names them, a row a request in turn (a row a
chain in a flow); a hole that isn't a column is refused before anything
is sent, and `--allow-host` checks every row's host.

## Exports

`--export report.html` (or `.json`, `.md`, `.txt`, `.csv`, `.xml`,
repeatable) writes the report in that shape as well: a self-contained
page, a Markdown summary for a PR, the numbers a row a second, JUnit
XML with a test for the run (failed if nothing answered) and one for
each `--fail-if`, ping `--slo` limit, ramp `--until` and `pepe logs`
limit. `pepe export report.json -o summary.md` (or `--to all`) makes
them from a JSON report. `--requests-csv FILE` writes every request as
the run goes, a line each: `time`, `at_s`, `endpoint`, `status`, `ok`,
`latency_ms`, `ttfb_ms`, `download_ms`, `dns_ms`, `waited_ms`, `bytes`,
`error`.

## Tell a channel

`--webhook "$SLACK_WEBHOOK_URL"` sends the verdict when the run ends
(Slack, Discord, Teams and Google Chat URLs get their own layout, any
other the JSON report); `--webhook-on start,progress,anomaly,end,fail`
says when. `[[webhook]]` in `pepe.toml` takes `on`, `format`, `headers`,
a `body` with `{{holes}}`, `every` and `mention`; `${NAME}` is read from
the environment. `--slack` (or `--slack=#channel`) keeps one Slack message
up to date as the run goes, after `pepe slack connect`, or with
`PEPE_SLACK_TOKEN` set. `pepe slack serve` answers the message's buttons
(Stop, Run again, Edit and run) and `/pepe` for the people
`pepe slack allow` names, running only this directory's saved tests.

## Live numbers

`--metrics :9100` serves Prometheus metrics at `/metrics` while a run or
a ping goes. `--snapshot soak.json` keeps a long run's report current on
disk every minute.

## As a server

`pepe serve` (127.0.0.1:7878, a token printed on stdout) takes the same
arguments as the MCP tools over HTTP: `POST /api/runs` with
`Authorization: Bearer TOKEN` starts a run, `GET /api/runs/ID/events` is
the run live (Server-Sent Events), `GET /api/runs/ID` its report. Tests,
history, compare and schedules are there too, and `pepe worker --join`
machines take shares of a run. Off loopback it needs every guardrail.
`--events FILE` gives any run's lines without a server.
https://pepe.mhaimdat.com/docs/serve.html

## As an MCP server

`pepe mcp` serves the modes above as tools over stdio (`run`, `ping`,
`ramp`, `compare`, `api`, `flow`, `replay`, `logs`), each returning the
JSON report; `run` takes `otlp`, the others but `compare` and `logs` take
`save` to write the report for `compare`, `logs` reads nginx's logs and
sends nothing, and the `speed-up` prompt walks the loop above.
Guardrail flags given to `pepe mcp` apply to every call. In Codex:
`codex mcp add pepe -- pepe mcp --max-requests 10000 --max-rate 500`. It is
in the MCP registry as `io.github.omarmhaimdat/pepe` (`uvx pepe-http
mcp`, or the `ghcr.io/omarmhaimdat/pepe` image).

As a Claude Code plugin, `claude plugin marketplace add omarmhaimdat/pepe`
then `claude plugin install pepe@pepe` brings the skill and this server,
capped at 10000 requests, 500 a second and 64 connections; the
`allow-host` goes in the project's `pepe.toml`.
