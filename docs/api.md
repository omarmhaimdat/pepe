# OpenAPI: load-testing a spec

![API mode: the endpoints of a spec picked on screen, then a dashboard with a row per endpoint](assets/api.gif)

`pepe api` reads an OpenAPI 3 (or Swagger 2) spec, from a file or a URL, in JSON or YAML, and turns its operations into requests. With nothing after it, it opens the setup screen and asks for the spec: type a path or a URL, or paste the whole document.

```bash
pepe api
pepe api openapi.yaml
pepe api https://api.example.com/openapi.json --auth bearer:$TOKEN -c 20 -z 1m
pepe api openapi.yaml --tag Billing --set customer_id=1,2,3 --json > billing.json
pepe api http://localhost:8000 --all -n 500                # the spec is looked for
```

## Finding the spec

Give `pepe api` the app's base URL, and it looks for the spec where frameworks serve it, one GET at a time, and takes the first answer that is an OpenAPI or Swagger document:

| Where | Who serves it there |
| --- | --- |
| the URL itself | anything that serves it at the root |
| `/openapi.json` | FastAPI |
| `/api-json`, `/docs-json`, `/swagger-json` | NestJS |
| `/v3/api-docs`, `/v3/api-docs.yaml` | Spring (springdoc) |
| `/v2/api-docs` | Spring (springfox) |
| `/swagger/v1/swagger.json`, `/openapi/v1.json` | ASP.NET Core (Swashbuckle, Microsoft.AspNetCore.OpenApi) |
| `/api/schema/` | Django (drf-spectacular) |
| `/swagger.json`, `/swagger/?format=openapi` | Django (drf-yasg), and others |
| `/openapi.yaml` | a usual place |

A URL is a base URL when it has no query and its path ends neither in a file name (`openapi.json`) nor in one of the places above; anything else is read as the spec itself. It says where it found it on stderr (`found the spec at http://localhost:8000/openapi.json (FastAPI)`), and `--json` puts the same in `spec_found`. When the spec names no server, requests go to the base URL given. Each place has 5 seconds to answer; nothing answering at all ends the search at once, and not finding it lists every place tried and what it said. `--dry-run` lists the places and asks none of them.

The spec's URL, or the base URL, is held to `--allow-host` like any target, and so is every redirect on the way to it.

## Tests from a spec

`pepe init` writes a [saved test](config.md#saved-tests) per endpoint into `.pepe/tests/`, to start a project's tests from. It reads the spec, or finds it the same way, and sends nothing to the API:

```bash
pepe init http://localhost:8000                    # a test per GET endpoint
pepe init openapi.yaml --tag Pets --set id=42 -n 1000 -c 10
pepe --load get-pets-id                            # run one
```

- Each test is named after its endpoint, `GET /pets/{id}` becoming `get-pets-id` (`-2` when a name is taken twice), and is a plain run: the endpoint's URL, method, headers and body, with a comment naming the endpoint it came from.
- A required parameter the spec gives no value for gets a made-up one, and the file says which; `--set NAME=VALUE` gives the real one.
- Only reads, unless `--include-writes`. `--tag`, `--only` and `--skip` pick the endpoints, `--server` where they're sent.
- `-H` and the load flags (`-n`, `-z`, `-c`, `--rate`, `-t`, `--warmup`) go into every test when typed; the rest is left to the machine's settings.
- A test that is already there is left as it is, and said so. `--dry-run` says what would be written; `--json` gives the list (`tests[]`, each with `name`, `path`, `endpoint`, `url`, `guessed` and `status`).

## The plan screen

Once the spec is loaded, it opens on a plan screen. Nothing is sent, and no endpoint is switched on, until you say so.

- Endpoints are listed under the spec's tags. `space` switches an endpoint on or off, or a whole tag; `/` filters the list.
- `enter` on an endpoint goes to its parameters: path, query, header and cookie parameters with their type, description and the values the spec allows, then the body and the endpoint's share of the traffic. `enter` edits one, `space` steps through the spec's values, `del` leaves it out. Several values (`a, b`) are sent in turn, or together for array parameters.
- The request is shown as it will go out, and `t` sends it once and shows the answer.
- If the spec declares authentication and none was given, pepe asks for it, checks it with one request, and shows credentials masked from then on.
- `c`, `n`, `z` change concurrency, requests and duration; `u` the server; `a` the credentials; `g` starts the run.
- Endpoints that still need a value, and writes (POST, PUT, PATCH, DELETE), are never switched on in bulk: you switch those on one by one.
- `?` lists the keys; `esc` goes back a level, then quits.

## The run

The run is the usual dashboard, with an **Endpoints** view in front: requests, throughput, p50, p99, errors and status codes for each endpoint. `enter` on one shows its requests, and `e` goes back to the plan. Bodies for writes come from the spec's examples and schemas; parameters rotate through the values given.

## Flags

Everything on the plan screen has a flag, so a run can be scripted:

| Flag | What it does |
| --- | --- |
| `--auth` | Credentials: `bearer:TOKEN`, `basic:USER:PASSWORD`, `apikey:VALUE`, `header:NAME=VALUE` or `query:NAME=VALUE`; repeat for several |
| `--server` | Send requests here instead of the spec's server |
| `--all` | Switch on every endpoint that has the values it needs |
| `--tag`, `--only` | Switch on the endpoints with this tag, or matching a pattern such as `'GET /pets*'` or `'/pets/*'` |
| `--skip` | Leave out endpoints matching a pattern |
| `--set` | Give a parameter its value(s) wherever it appears: `--set id=1,2,3` |
| `--include-writes` | Let `--all`, `--tag` and `--only` switch on writes too |

With `--json`, or piped, there is no screen, so name what to run with `--all`, `--tag` or `--only`; the report has a section per endpoint (`endpoints[]`, with requests, failures, throughput, median, p99 and status codes each). The `[api]` table of `pepe.toml` gives the same defaults ([Config file](load-test.md#config-file)). `--metrics` serves a row per endpoint ([Output](output.md#prometheus-metrics)).
