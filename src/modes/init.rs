//! `pepe init`: a saved test per endpoint of an OpenAPI spec, written
//! into `.pepe/tests/` to start a project's tests from. Nothing is sent
//! to the API; only the spec is read, or looked for under a base URL.

use clap::parser::{ArgMatches, ValueSource};
use clap::Parser;

use super::*;
use crate::config::Config;
use crate::openapi::{self, Credentials, Endpoint, PlanOptions, Spec};

/// One test `init` writes, or would
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Planned {
    /// Its name in the store: `get-pets-id`
    pub name: String,
    /// "GET /pets/{id}"
    pub endpoint: String,
    pub url: String,
    /// Required parameters whose value is made up, since the spec gives none
    pub guessed: Vec<String>,
    /// The file's text
    pub text: String,
}

/// A test's name for an endpoint: its method and path, `get-pets-id`
pub(crate) fn name_of(endpoint: &Endpoint) -> String {
    let mut name = endpoint.method.to_ascii_lowercase();
    for c in endpoint.path.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '_' {
            c.to_ascii_lowercase()
        } else {
            '-'
        };
        if c == '-' && name.ends_with('-') {
            continue;
        }
        name.push(c);
    }
    let name: String = name.trim_end_matches('-').chars().take(56).collect();
    let name = name.trim_end_matches('-').to_string();
    if store::validate_name(&name).is_ok() {
        name
    } else {
        "test".into()
    }
}

/// The flag was typed on the command line, before the subcommand or after
fn typed(matches: &ArgMatches, id: &str) -> bool {
    let sub = matches.subcommand().map(|(_, m)| m);
    [Some(matches), sub].into_iter().flatten().any(|m| {
        m.try_contains_id(id).unwrap_or(false)
            && m.value_source(id) == Some(ValueSource::CommandLine)
    })
}

/// The settings each test starts from: `-H` and the load flags, only
/// when typed, so a pepe.toml's or the machine's own stay theirs
pub(crate) fn base_of(args: &Cli, matches: &ArgMatches) -> Cli {
    let typed = |id: &str| typed(matches, id);
    let mut base = Cli::parse_from(["pepe", "x"]);
    base.url.clear();
    if typed("headers") {
        base.headers = args.headers.clone();
    }
    if typed("number") {
        base.number = args.number;
    }
    if typed("duration") {
        base.duration = args.duration.clone();
    }
    if typed("concurrency") {
        base.concurrency = args.concurrency;
    }
    if typed("rate") {
        base.rate = args.rate;
    }
    if typed("timeout") {
        base.timeout = args.timeout;
    }
    if typed("warmup") {
        base.warmup = args.warmup.clone();
    }
    base
}

/// The tests for these endpoints: one each, named after it, a name
/// taken twice gets `-2`. `concurrency`: whether -c was given, else the
/// file leaves it to the machine.
pub(crate) fn plan_tests(
    spec: &Spec,
    endpoints: &[Endpoint],
    base: &Cli,
    concurrency: bool,
    source: &str,
) -> Vec<Planned> {
    let mut taken = std::collections::HashSet::new();
    let mut planned = Vec::new();
    for endpoint in endpoints {
        let stem = name_of(endpoint);
        let mut name = stem.clone();
        let mut n = 2;
        while !taken.insert(name.clone()) {
            name = format!("{stem}-{n}");
            n += 1;
        }
        let url = endpoint
            .urls(&spec.base_url, &Credentials::default())
            .into_iter()
            .next()
            .unwrap_or_default();
        let guessed: Vec<String> = endpoint
            .fields
            .iter()
            .filter(|f| f.guessed && !f.values.is_empty())
            .map(|f| f.name.clone())
            .collect();
        let mut cli = base.clone();
        cli.url = url.clone();
        cli.method = endpoint.method.clone();
        cli.headers.extend(
            endpoint
                .headers()
                .into_iter()
                .map(|(name, value)| format!("{name}: {value}")),
        );
        cli.body = endpoint
            .body
            .as_ref()
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned());
        let mut config = Config::from_cli(&cli);
        if !concurrency {
            config.concurrency = None;
        }
        let mut heading = format!(
            "# pepe load test `{name}` · run it with `pepe --load {name}` in this directory\n\
             # from {} in {}",
            endpoint.label,
            shown_source(source)
        );
        if !guessed.is_empty() {
            heading.push_str(&format!(
                "\n# made up, as the spec gives no value: {}; put a real one in the url",
                guessed.join(", ")
            ));
        }
        planned.push(Planned {
            text: config.to_toml_with(&heading),
            name,
            endpoint: endpoint.label.clone(),
            url,
            guessed,
        });
    }
    planned
}

/// The spec as a heading names it: a pasted document by what it is
fn shown_source(source: &str) -> String {
    if openapi::is_document(source) {
        "the spec given".into()
    } else {
        source.trim().to_string()
    }
}

/// `pepe init SPEC`
pub(crate) async fn run_init(
    args: &Cli,
    init: &cli::InitArgs,
    matches: &ArgMatches,
) -> Result<(), Box<dyn std::error::Error>> {
    let guard = guard::Guard::of(args);
    // Reading the spec, or looking for it, is traffic too
    if let Err(e) = guard.check_spec(&init.spec) {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
    if args.dry_run && openapi::is_base_url(&init.spec) {
        return print_plan(args, &api::probe_plan(&guard, &init.spec, "init"));
    }
    let (spec, found) =
        match crate::api::read_spec(&init.spec, init.server.as_deref(), &guard.hosts).await {
            Ok(read) => read,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        };
    if let Some(found) = &found {
        eprintln!("found the spec at {}", found.describe());
    }
    if !spec.base_url.contains("://") {
        eprintln!("error: the spec names no server to send to; pass --server https://...");
        std::process::exit(2);
    }
    let options = PlanOptions {
        only: init.only.clone(),
        tags: init.tag.clone(),
        skip: init.skip.clone(),
        set: match PlanOptions::parse_set(&init.set) {
            Ok(set) => set,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(2);
            }
        },
        all: true,
        include_writes: init.include_writes,
    };
    let (endpoints, writes): (Vec<Endpoint>, Vec<Endpoint>) = openapi::plan(&spec, &options)
        .into_iter()
        .partition(|e| init.include_writes || !e.is_write());
    if endpoints.is_empty() {
        eprintln!(
            "error: no endpoint to write a test for{}",
            if writes.is_empty() {
                "; --tag, --only and --skip left none"
            } else {
                "; the spec's are all writes, which --include-writes takes"
            }
        );
        std::process::exit(1);
    }
    let base = base_of(args, matches);
    let concurrency = typed(matches, "concurrency");
    let planned = plan_tests(&spec, &endpoints, &base, concurrency, &init.spec);

    let store = Store::local();
    let mut rows = Vec::new();
    for test in &planned {
        let path = store.path(&test.name);
        let status = if args.dry_run {
            if store.has(&test.name) {
                "exists"
            } else {
                "would write"
            }
        } else {
            match store.create(&test.name, &test.text) {
                Ok(Some(_)) => "written",
                Ok(None) => "exists",
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(1);
                }
            }
        };
        rows.push((test, path, status));
    }

    if args.json {
        let tests: Vec<serde_json::Value> = rows
            .iter()
            .map(|(test, path, status)| {
                serde_json::json!({
                    "name": test.name,
                    "path": path.display().to_string(),
                    "endpoint": test.endpoint,
                    "url": test.url,
                    "guessed": test.guessed,
                    "status": status,
                })
            })
            .collect();
        let mut report = serde_json::json!({
            "dry_run": args.dry_run,
            "spec": shown_source(&init.spec),
            "tests": tests,
            "writes_left_out": writes.len(),
        });
        if let Some(found) = &found {
            report["spec_found"] = serde_json::json!({
                "url": found.url,
                "framework": found.framework,
            });
        }
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let width = rows.iter().map(|(t, _, _)| t.name.len()).max().unwrap_or(0);
    let wide = rows
        .iter()
        .map(|(t, _, _)| t.endpoint.len())
        .max()
        .unwrap_or(0);
    for (test, path, status) in &rows {
        let note = match *status {
            "exists" => " (already there, left as it is)".to_string(),
            "would write" => String::new(),
            _ if !test.guessed.is_empty() => {
                format!(" (made-up {}: edit the url)", test.guessed.join(", "))
            }
            _ => String::new(),
        };
        println!(
            "{:<12} {:<width$}  {:<wide$}  {}{note}",
            status,
            test.name,
            test.endpoint,
            path.display()
        );
    }
    let written = rows.iter().filter(|(_, _, s)| *s == "written").count();
    let kept = rows.iter().filter(|(_, _, s)| *s == "exists").count();
    if args.dry_run {
        println!(
            "\nnothing written: --dry-run. {} test(s) to write, {kept} already there",
            rows.len() - kept
        );
    } else {
        println!("\nwrote {written} test(s), left {kept} already there");
    }
    if !writes.is_empty() {
        println!(
            "{} write endpoint(s) left out; --include-writes writes them too",
            writes.len()
        );
    }
    if let Some((test, _, _)) = rows.first() {
        println!(
            "run one with `pepe --load {}`; `pepe history` lists them",
            test.name
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        let doc = serde_json::json!({
            "openapi": "3.0.0", "servers": [{"url": "https://api.demo.io"}],
            "paths": {
                "/pets": {
                    "get": {},
                    "post": {"requestBody": {"content": {"application/json": {
                        "example": {"name": "rex"}}}}}
                },
                "/pets/{id}": {"get": {"parameters": [
                    {"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}
                ]}},
                "/pets/{id}/": {"get": {"parameters": [
                    {"name": "id", "in": "path", "required": true, "schema": {"type": "integer"}}
                ]}}
            }
        });
        Spec::parse(&doc, None, None).unwrap()
    }

    fn options(set: &[&str]) -> PlanOptions {
        PlanOptions {
            set: PlanOptions::parse_set(&set.iter().map(|s| s.to_string()).collect::<Vec<_>>())
                .unwrap(),
            all: true,
            ..Default::default()
        }
    }

    fn base() -> Cli {
        let mut base = Cli::parse_from(["pepe", "x"]);
        base.url.clear();
        base
    }

    #[test]
    fn names_are_the_method_and_path_and_never_taken_twice() {
        let spec = spec();
        let endpoints = openapi::plan(&spec, &options(&[]));
        let planned = plan_tests(&spec, &endpoints, &base(), false, "openapi.json");
        let names: Vec<&str> = planned.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["get-pets", "post-pets", "get-pets-id", "get-pets-id-2"]
        );
    }

    #[test]
    fn a_test_reads_back_as_the_endpoints_request() {
        let spec = spec();
        let endpoints = openapi::plan(&spec, &options(&["id=42"]));
        let mut base = base();
        base.headers = vec!["X-Team: core".into()];
        let planned = plan_tests(&spec, &endpoints, &base, false, "openapi.json");
        let post = &planned[1];
        let config = crate::config::parse(&post.text).unwrap();
        assert_eq!(config.url.as_deref(), Some("https://api.demo.io/pets"));
        assert_eq!(config.method.as_deref(), Some("POST"));
        assert_eq!(config.body.as_deref(), Some(r#"{"name":"rex"}"#));
        let headers = config.headers.unwrap();
        assert!(headers.contains(&"X-Team: core".to_string()));
        assert!(headers.contains(&"Content-Type: application/json".to_string()));
        assert_eq!(config.concurrency, None, "-c wasn't given");
        assert!(post.text.contains("# from POST /pets in openapi.json"));

        let by_id = &planned[2];
        assert_eq!(by_id.url, "https://api.demo.io/pets/42");
        assert!(by_id.guessed.is_empty());
    }

    #[test]
    fn a_made_up_value_is_said_in_the_file() {
        let spec = spec();
        let endpoints = openapi::plan(&spec, &options(&[]));
        let planned = plan_tests(&spec, &endpoints, &base(), true, "openapi.json");
        let by_id = &planned[2];
        assert_eq!(by_id.guessed, ["id"]);
        assert!(by_id
            .text
            .contains("made up, as the spec gives no value: id"));
        let config = crate::config::parse(&by_id.text).unwrap();
        assert!(config.concurrency.is_some(), "-c was given");
    }

    #[test]
    fn typed_load_flags_are_kept_and_the_rest_left_out() {
        use clap::{CommandFactory, FromArgMatches};
        let matches = Cli::command().get_matches_from(["pepe", "-n", "500", "init", "spec.yaml"]);
        let args = Cli::from_arg_matches(&matches).unwrap();
        let base = base_of(&args, &matches);
        assert_eq!(base.number, 500);
        assert_eq!(base.duration, None);
        let config = Config::from_cli(&base);
        assert_eq!(config.requests, Some(500));
        assert_eq!(config.rate, None);
    }
}
