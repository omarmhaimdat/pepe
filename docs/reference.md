# Command reference

Every command and flag, as `--help` prints them. Generated from the command definition by `cargo test`, so it can't drift from the binary; the pages before this one say what the flags are for.

The options under `pepe` are global: they work after any subcommand too (`pepe ping -H 'Accept: text/html' …`), where they make sense.

## pepe

```text
HTTP load generator

Usage: pepe [OPTIONS] [URL] [-- <ARGS>...] [COMMAND]

Commands:
  ping         Ping a host (ICMP) or a URL (a request a second, split into DNS, connect, TLS, first byte and download), on a graph
  ramp         Raise the load step by step to find where the target stops keeping up
  compare      Hold a run's JSON report against an earlier one and say what moved
  rerun        Run a saved test again, record the run, and say what moved since the run before
  history      The saved tests and their recorded runs
  api          Load-test every endpoint of an OpenAPI spec
  init         Write a saved test per endpoint of an OpenAPI spec into .pepe/tests/, to start a project's tests from
  flow         Run a sequence of requests from a flow file, each step fed by the last
  replay       Send the URLs of an access log in their real proportions
  logs         Read nginx logs: requests per second now, against each minute, hour and day
  schema       Print the JSON Schema of a report: run (the default), ramp, ping or compare
  mcp          Serve pepe's modes as tools for an agent over stdio (the Model Context Protocol); the guardrail flags given here hold for every call
  serve        Serve pepe over HTTP: start, watch, steer and compare runs from a script, an agent or a browser; loopback and a token by default
  worker       Take a share of a `pepe serve`'s distributed runs from this machine, under its own guardrails
  self-update  Update pepe to the latest release, or say what's new in it
  completions  Tab completion for your shell: print the script, or --install it
  slack        Connect pepe to Slack from here, so --slack keeps a message there up to date as a run goes
  export       Turn a JSON report into a page, a Markdown summary, text, CSV or JUnit XML
  help         Print this message or the help of the given subcommand(s)

Arguments:
  [URL]
          HTTP url to request
          
          [default: ""]

  [ARGS]...
          List of arguments to pass to curl command
          
          [default: ""]

Options:
  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

      --curl
          Load-test a curl command: pepe --curl -- curl -X POST http://localhost:8080, or pass it as one quoted string, as @file, or on stdin

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

      --otlp <ADDR>
          Take the service's OpenTelemetry spans at ADDR (OTLP over HTTP, as :4318) and say where its time went: each request carries its own traceparent, and the report breaks the server's time down by span. Point the service at it: OTEL_EXPORTER_OTLP_ENDPOINT=http://localhost:4318

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)

  -V, --version
          Print version
```

## pepe ping

```text
Ping a host (ICMP) or a URL (a request a second, split into DNS, connect, TLS, first byte and download), on a graph

Usage: pepe ping [OPTIONS] [TARGETS]...

Arguments:
  [TARGETS]...
          What to ping: a host (an ICMP echo, as ping does), a URL (HTTP), host:port (http), aws:REGION, a range like 10.0.0.0/29 (ICMP) or 10.0.0.0/29:8080, or commands with --cmd; several are graphed together

Options:
      --every <TIME>
          Time between pings, e.g. 1s, 500ms, 2m
          
          [default: 1s]

      --window <TIME>
          How much of the run the graph shows, e.g. 60s, 5m; + and - change it on screen, w shows the whole run
          
          [default: 60s]

      --name <NAME>
          What to call each target, in order: --name api --name cdn, or --name api,cdn

      --color <COLOR>
          A colour for each target's line, in order: red, green, yellow, blue, magenta, cyan, white, gray, their light- forms, or #RRGGBB

  -4
          Resolve names to IPv4 addresses only

  -6
          Resolve names to IPv6 addresses only

      --all-ips
          Ping every address a name resolves to, each as a target of its own

      --interface <NAME|IP>
          Send from this interface (en0, eth0) or local address

      --tcp
          Only connect: a TCP ping of the port, with no request sent

      --port <PORT>
          With --tcp: the port of a target that names none
          
          [default: 80]

      --tcp-rst <TCP_RST>
          With --tcp: a connection refused counts as an answer (the host is there) rather than a failure

          Possible values:
          - pong: An answer: something is there to refuse
          - fail: A failure
          
          [default: pong]

      --cmd
          The targets are commands: run each one every interval and graph how long it takes; its exit code is the status

      --keep-alive
          Keep the connection between pings, as a browser would. The DNS, connect and TLS phases are then measured once; without it every ping measures all five

      --slo <KEY=MS,...>
          Limits a ping must meet, in milliseconds: total=500,ttfb=200, connect=100,dns=50,tls=150,download=100. Breaking one marks the ping, and the run exits 4 at the end

      --bell
          Ring the terminal bell when a ping fails or breaks the SLO

      --ymin <MS>
          The graph's floor, in milliseconds

      --ymax <MS>
          The graph's ceiling, in milliseconds; without it the graph fits what it shows

  -0
          Start the graph at zero (the same as --ymin 0)

  -h, --help
          Print help

  -s, --simple-graphics
          Draw the graph with dots rather than braille, for terminals and fonts that lack it

      --jsonl
          No screen: one JSON object per ping on stdout, as it happens

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

      --csv
          No screen: one CSV line per ping on stdout, under a header

      --save <FILE>
          Write the JSON report to this file when the run ends, whatever else is shown

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

      --show-body
          Keep the first kilobyte of each body for the inspector

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

      --save-body <FILE>
          Write the last body received to this file when the run ends

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

      --http1
          Speak HTTP/1.1 even when the server offers HTTP/2; without it a ping takes h2 when the server offers it through ALPN

      --once
          One diagnosis and out: three quick pings, then the last one's phases, what answered, and what to look at; no screen

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe ramp

```text
Raise the load step by step to find where the target stops keeping up

Usage: pepe ramp [OPTIONS] [URL]

Arguments:
  [URL]
          HTTP url to request; without one, the setup screen opens

Options:
      --from <FROM>
          Concurrency of the first step
          
          [default: 10]

      --to <TO>
          Concurrency of the last step
          
          [default: 100]

      --step <STEP>
          Concurrency added at each step
          
          [default: 10]

      --every <EVERY>
          How long each step is held, e.g. 10s, 1m
          
          [default: 10s]

      --until <CONDITION>
          End the ramp once a step crosses this: 'p99 > 500ms', 'errors > 1%'

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe compare

```text
Hold a run's JSON report against an earlier one and say what moved

Usage: pepe compare [OPTIONS] <BEFORE> [AFTER]

Arguments:
  <BEFORE>
          The earlier report (`pepe --json`, `--snapshot`, or a ramp's), or the name of a saved test, whose last two recorded runs are compared

  [AFTER]
          The later one, of the same test

Options:
      --gate
          Exit 1 when the verdict is Slower or Worse, for CI

      --svg <FILE>
          Also write the verdict as a card, an SVG for a README or a page

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe api

```text
Load-test every endpoint of an OpenAPI spec

Usage: pepe api [OPTIONS] [SPEC]

Arguments:
  [SPEC]
          The OpenAPI spec: a file, a URL or the document itself, JSON or YAML (or `spec` in pepe.toml). Without it, the setup screen asks

Options:
      --auth <AUTH>
          Credentials: bearer:TOKEN, basic:USER:PASSWORD, apikey:VALUE, header:NAME=VALUE or query:NAME=VALUE

      --server <SERVER>
          Base URL to send requests to, instead of the spec's server

      --all
          Run every endpoint that has the values it needs. Without --all, --tag or --only, nothing runs until it's picked on the plan screen

      --tag <TAG>
          Run the endpoints with this tag, e.g. --tag Billing

      --only <ONLY>
          Run the endpoints matching this, e.g. 'GET /pets*' or '/pets/*'

      --skip <SKIP>
          Leave out endpoints matching this

      --set <NAME=VALUE[,VALUE]>
          A parameter's value(s), rotated through: --set id=1,2,3

      --include-writes
          Let --all, --tag and --only switch on POST, PUT, PATCH and DELETE too

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe init

```text
Write a saved test per endpoint of an OpenAPI spec into .pepe/tests/, to start a project's tests from

Usage: pepe init [OPTIONS] <SPEC>

Arguments:
  <SPEC>
          The OpenAPI spec: a file, a URL, or the app's base URL to look for it under, as in `pepe init http://localhost:8000`

Options:
      --server <SERVER>
          Base URL the tests send to, instead of the spec's server

      --tag <TAG>
          Only the endpoints with this tag, e.g. --tag Billing

      --only <ONLY>
          Only the endpoints matching this, e.g. 'GET /pets*' or '/pets/*'

      --skip <SKIP>
          Leave out endpoints matching this

      --set <NAME=VALUE>
          A parameter's value, written into the tests: --set id=42

      --include-writes
          Write tests for POST, PUT, PATCH and DELETE too, not only reads

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe flow

```text
Run a sequence of requests from a flow file, each step fed by the last

Usage: pepe flow [OPTIONS] <FILE>

Arguments:
  <FILE>
          The flow: a TOML file of [[step]]s (see the README)

Options:
  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe replay

```text
Send the URLs of an access log in their real proportions

Usage: pepe replay [OPTIONS] <LOG>

Arguments:
  <LOG>
          The log: nginx or Apache (common or combined), Caddy JSON, AWS ALB, or one URL or path per line

Options:
      --base-url <URL>
          Where to send the requests: put in front of paths, and in place of the host of full URLs, e.g. https://staging.example.com

      --include-writes
          Replay POST, PUT, PATCH and DELETE too; only GET, HEAD and OPTIONS without it

      --rows <N>
          URLs that get a row of their own on the dashboard, most frequent first; the rest share one
          
          [default: 20]

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe logs

```text
Read nginx logs: requests per second now, against each minute, hour and day

Usage: pepe logs [OPTIONS] [FILES]...

Arguments:
  [FILES]...
          Access and error logs, rotated ones too; `-` or nothing reads what is piped in, and with nothing at all nginx's own in /var/log/nginx

Options:
      --format <LOG_FORMAT>
          The access log's log_format as nginx.conf has it, on one line, when it isn't `combined`: '$remote_addr [$time_local] "$request" $status $request_time'

      --window <TIME>
          What "now" is measured over, e.g. 10s, 1m, 5m
          
          [default: 60s]

      --since <TIME>
          How far back to start, e.g. 90m, 24h, 7d. At a terminal a log that is being written is shown live, from five minutes back, without it

      --all
          Read all of the log before following it, however far back it goes

      --exact-paths
          Count /items/1 and /items/2 apart. Without it the numbers and ids in a path count as one, /items/*

      --rows <N>
          Rows in each table of the report
          
          [default: 10]

      --path <PATH>
          Count only the requests to these paths, with * for any run of characters: /api/*, /login; repeat for more. An error log line counts when its request does

      --status <CODES>
          Count only the requests that answered these: 404, 5xx, 4xx,503; repeat for more. Error log lines are still counted

      --host <HOST>
          Count only the requests to these hosts (the log's $host): shop.test exactly, .example.com for it and every host under it; repeat for more

      --until <TIME>
          Leave out what is newer than this, e.g. 1h for up to an hour ago; with --since, a stretch in the past. A log read up to a time in the past isn't followed

      --serve [<ADDR>]
          Serve the screen as a web page, live, at ADDR (127.0.0.1:7880 when none is given): the link printed carries the token that opens it. The page is the screen: the logs are followed until stopped

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe rerun

```text
Run a saved test again, record the run, and say what moved since the run before

Usage: pepe rerun [OPTIONS] <NAME>

Arguments:
  <NAME>
          The saved test, as `pepe history` lists them

Options:
      --gate
          Exit 1 when the verdict is Slower or Worse, for CI

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe history

```text
The saved tests and their recorded runs

Usage: pepe history [OPTIONS] [NAME]

Arguments:
  [NAME]
          One saved test: its recorded runs, the latest last. Without it, every saved test with its last run

Options:
  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe schema

```text
Print the JSON Schema of a report: run (the default), ramp, ping or compare

Usage: pepe schema [OPTIONS] [REPORT]

Arguments:
  [REPORT]
          Which report: run, ramp, ping or compare
          
          [default: run]

Options:
  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe mcp

```text
Serve pepe's modes as tools for an agent over stdio (the Model Context Protocol); the guardrail flags given here hold for every call

Usage: pepe mcp [OPTIONS]

Options:
  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe serve

```text
Serve pepe over HTTP: start, watch, steer and compare runs from a script, an agent or a browser; loopback and a token by default

Usage: pepe serve [OPTIONS]

Options:
      --listen <ADDR>
          Where to listen: 127.0.0.1:7878 by default. Any address but loopback needs --allow-host and the --max-requests, --max-rate and --max-concurrency caps

      --token-file <FILE>
          The tokens that may call the API, a line each: `name token`, or the token alone. Without one, a token is made and printed

      --max-runs <N>
          Runs going at once, on this machine and the workers together
          
          [default: 1]

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe worker

```text
Take a share of a `pepe serve`'s distributed runs from this machine, under its own guardrails

Usage: pepe worker [OPTIONS] --join <URL>

Options:
      --join <URL>
          The `pepe serve` to join: http://host:7878

      --name <NAME>
          What the server calls this worker: the host name by default

      --token-file <FILE>
          A file with the token to join with (the server's token file takes it); else $PEPE_TOKEN

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe self-update

```text
Update pepe to the latest release, or say what's new in it

Usage: pepe self-update [OPTIONS]

Options:
      --check
          Only say whether a newer release exists (exit code 1 if so) and what's in it; don't install it

      --verbose
          Show the installer's own output

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe completions

```text
Tab completion for your shell: print the script, or --install it

Usage: pepe completions [OPTIONS] [SHELL]

Arguments:
  [SHELL]
          bash, zsh, fish or powershell; the current shell when left out
          
          [possible values: bash, zsh, fish, powershell]

Options:
      --install
          Put the script and the man pages in place and add the line the shell's startup file needs, so tab completion works in the next shell

      --dry-run
          With --install: say what would be done, and do nothing

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe slack

```text
Connect pepe to Slack from here, so --slack keeps a message there up to date as a run goes

Usage: pepe slack [OPTIONS] [COMMAND]

Commands:
  connect   Make pepe's Slack app, take its token, pick a channel, post a test (the default)
  status    What is connected, checked with Slack
  test      Post a test message
  serve     Answer the buttons and /pepe: run this directory's saved tests for the people allowed, and stop them
  allow     Who may press the buttons and use /pepe: @names, Slack ids, or * for anyone in the channel
  forget    Remove the kept token
  manifest  Print the app's manifest, for Slack's "From a manifest"
  help      Print this message or the help of the given subcommand(s)

Options:
  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```

## pepe export

```text
Turn a JSON report into a page, a Markdown summary, text, CSV or JUnit XML

Usage: pepe export [OPTIONS] <REPORT>

Arguments:
  <REPORT>
          The JSON report: a run's (--json, --snapshot, a recorded run), a ramp's, a ping's, or pepe logs' (as .xml)

Options:
  -o, --out <FILE>
          Where it goes, its format from its extension; beside the report by default

      --to <FORMAT>
          The format when -o doesn't say: html (the default), json, md, txt, csv, xml (JUnit), or all

      --open
          Open it once written

  -h, --help
          Print help

  -n, --number <NUMBER>
          Number of requests to perform
          
          [default: 100]

  -c, --concurrency <CONCURRENCY>
          Number of concurrent requests at a time
          
          [default: "one per core"]

  -z, --duration <DURATION>
          Duration of the test, e.g. 10s, 3m, 2h (mutually exclusive with -n)

  -m, --method <METHOD>
          HTTP method, e.g. GET, POST, PUT, DELETE
          
          [default: GET]

  -H, --headers <HEADERS>
          HTTP headers, e.g. -H 'Accept: application/json'

  -t, --timeout <TIMEOUT>
          Time in seconds to wait for a response
          
          [default: 20]

      --warmup <TIME>
          Send for this long before measuring, e.g. 5s: connections open, caches fill and JITs settle without counting against the run

      --threads <N|auto>
          Threads sending requests (default 1), or "auto" to add one whenever those sending are all busy. One sends 100k requests a second or more; the dashboard says when it is the limit

      --rate <PER_SECOND>
          Start this many requests a second, spread evenly, instead of as many as the concurrency allows; -c is then the most in flight at once, and pepe says when it holds the rate back

      --distribution <MODE>
          Arrival spacing under `--rate`: `uniform` (evenly spaced, default) or `poisson` (exponential inter-arrival times)
          
          [default: uniform]

      --stages <STAGES>
          Multi-stage load profile: comma-separated `DURATION:TARGET` stages ramping concurrency (e.g. `30s:50,2m:50,30s:200,30s:0`) or arrival rate (e.g. `30s:100/s,2m:500/s`); repeat for more

  -d, --body <BODY>
          HTTP request body

  -u, --user-agent <USER_AGENT>
          User-Agent string, default is pepe/{version}

  -p, --proxy <PROXY>
          Proxy server URL: http://user:pass@host:port or socks5://host:port

  -k, --insecure
          Accept invalid TLS certificates (self-signed, expired, wrong host)

      --disable-compression
          Disable HTTP compression, e.g. gzip

      --disable-keepalive
          Disable HTTP keepalive, e.g. Connection: close

      --disable-redirects
          Prevent http redirects

      --sse
          Measure Server-Sent Events and streaming responses: reports time to first event (TTFE), inter-event latency, and events per second

      --http2
          Send requests over HTTP/2 (ALPN over TLS, prior-knowledge h2c over plain HTTP), multiplexing up to `--http2-max-streams` requests per connection

      --http2-max-streams <N>
          Maximum concurrent HTTP/2 streams multiplexed on one connection (default 100; implies `--http2`)

      --json
          Output results in JSON format

      --trace-header <NAME>
          Response header holding the request id to show for the slowest requests and in the inspector, so they can be found in the server's logs; without it, X-Request-Id, traceparent, CF-Ray, X-Amzn-Trace-Id and other common ones are looked for

      --vars <FILE>
          Fill the {{holes}} in the URL, headers and body from this CSV file, whose first line names them: each request takes the next row, and the rows go round again. In a flow, each chain starts with the next row's values

      --webhook <URL>
          Send the run's verdict to this URL when it ends: a Slack, Discord, Teams or Google Chat webhook gets a message laid out for it, anything else the JSON report; repeat for more. ${NAME} is taken from the environment. A [[webhook]] table in pepe.toml says more

      --webhook-on <EVENTS>
          When the --webhook URLs are sent: start, progress, anomaly, end, fail (the end when a --fail-if was crossed), comma-separated; end by default

      --slack[=<CHANNEL>]
          Keep a Slack message up to date as the run goes: posted at the start, edited with the numbers, anomalies in its thread, the verdict at the end. --slack alone posts in the channel `pepe slack connect` kept; --slack=#channel elsewhere

      --export <FILE>
          Write the report to FILE as well, in the format its extension says: .html a self-contained page (curves, thresholds, the last run), .json the report, .md a summary for a PR, .txt what pepe prints, .csv the run's numbers a row a second, .xml each threshold a test (JUnit, for CI); repeat for more

      --snapshot <FILE>
          Write the JSON report so far to this file every minute while the run goes, and once more when it ends, so a long run's numbers survive a crash or a lost terminal; it has a minute-by-minute timeline of the whole run

      --events <FILE>
          Write the run as it goes to FILE (- for stdout), a JSON line at a time: start, progress a second, anomalies, steering, and the report last

      --requests-csv <FILE>
          Write every request to FILE as the run goes, a CSV line each: when it went out, the endpoint or step, the status, the latency and its phases, the bytes, why it failed. For a spreadsheet or a notebook; --export .csv is a row a second

      --allow-host <HOST>
          Refuse to send anywhere but these hosts: api.example.com exactly, or .example.com for it and its subdomains; repeat for more. Every target is checked before anything is sent

      --max-requests <N>
          Refuse a run that would send more requests than this: -n above it, or -z without a --rate that bounds it

      --max-rate <PER_SECOND>
          Refuse a --rate above this, and a run with no --rate at all, which sends as fast as the target answers

      --max-concurrency <N>
          Refuse a concurrency above this

      --dry-run
          Say what would be sent, to where and how much, and send nothing; as JSON with --json

      --fail-if <CONDITION>
          End with exit code 4 when the run crosses this, for CI and scripts: 'p99 > 300ms', 'errors > 1%'; repeat for more. The report is still printed. pepe logs takes '5xx > 2%', '4xx > 20%' and 'rate < 5/s' too. (pepe ping has --slo for the same.)

      --assert <ASSERTION>
          Assert every response body matches this check, or count the request as a failure: 'contains:ok', 'regex:"status":"ok"', 'json:$.status == ok', or 'json:$.data.id'; repeat for more

      --metrics <ADDR>
          Serve the live numbers for Prometheus at http://ADDR/metrics while the run goes, e.g. :9100 or 127.0.0.1:9100, so a soak run or a long ping shows up in Grafana next to the server's own

  -i, --setup
          Open the setup screen to review or change the settings before starting (it opens by itself when no URL is given)

      --config <FILE>
          Read settings from this file instead of ./pepe.toml; flags on the command line win over it

      --write-config <FILE>
          Write the settings as they stand to this file, as a pepe.toml, and exit

      --load <NAME>
          Run a test saved on the setup screen (ctrl-s): ./.pepe/tests/NAME.toml; flags on the command line win over it

      --keep [<NAME>]
          Keep the settings as they stand as a saved test, ./.pepe/tests/NAME.toml, then run. With --load and no NAME, the loaded test is updated in place; with another NAME, it's copied

      --record
          Keep the run's report under its saved test when it ends, as ./.pepe/runs/NAME/<moment>.json; the run has to be a saved test (--load NAME, or --keep NAME)
```
