//! `pepe api`: every endpoint of an OpenAPI spec.

use super::*;

/// A dry run of a spec still to be looked for: the places it would be
/// looked for, none of them asked
pub(crate) fn probe_plan(guard: &guard::Guard, base: &str, mode: &'static str) -> guard::Plan {
    let probes = crate::openapi::probes(base);
    guard::Plan {
        mode,
        method: Some("GET".into()),
        load: format!(
            "up to {} GETs, one at a time, to find the spec; the first that is one ends it",
            probes.len()
        ),
        targets: probes,
        settings: vec!["timeout 5s each".into(), "redirects followed".into()],
        guard: guard.describe(),
        notes: vec![
            "the spec is looked for under this base URL; what it plans is said once it's found"
                .into(),
        ],
        ..Default::default()
    }
}

/// The endpoints an API run is to send to, or an error saying how to pick
/// some, since there is no plan screen to do it on
pub(crate) fn endpoints_or_exit(run: &crate::api::ApiRun) -> Vec<usize> {
    let which = run.enabled();
    if which.is_empty() {
        let tags: Vec<&str> = run
            .spec
            .tags
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        eprintln!(
            "error: no endpoint to run. Pick some with --all, --tag NAME or --only PATTERN \
             (tags: {}); --set gives parameters their values, --include-writes allows writes",
            tags.join(", ")
        );
        std::process::exit(1);
    }
    which
}

/// API mode with `--json`: run the endpoints that are on, print one report
pub(crate) async fn run_api_json(
    args: &Cli,
    run: &crate::api::ApiRun,
) -> Result<(), Box<dyn std::error::Error>> {
    // Nobody to prompt here: say what's missing instead
    if let (Some(scheme), true) = (run.spec.auth.first(), run.credentials.is_empty()) {
        eprintln!(
            "note: this API declares {} and no credentials were given; pass {}",
            scheme.describe(),
            scheme.hint()
        );
    }
    let which = run.enabled();
    if which.is_empty() {
        let tags: Vec<&str> = run
            .spec
            .tags
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        eprintln!(
            "error: no endpoint to run. Pick some with --all, --tag NAME or --only PATTERN \
             (tags: {}); --set gives parameters their values, --include-writes allows writes",
            tags.join(", ")
        );
        std::process::exit(1);
    }
    let targets = run.targets(args, &which)?;
    let row_labels: Vec<String> = which
        .iter()
        .map(|&index| run.endpoints[index].label.clone())
        .collect();
    let timeline = timeline::Timeline::default();
    let (clients, connects) = run.clients(args, shards(args, args.concurrency as usize))?;
    let mut load = load::start_targets(
        clients,
        targets,
        args.concurrency as usize,
        plan(args),
        false,
    );
    log_requests(args, &mut load, row_labels.clone())?;
    load.set_rate(args.rate);
    if let Some(warmup) = args.warmup() {
        load.set_warmup(warmup);
    }
    crate::webhook::begin(hook_run(args), &args.hooks());
    let mut control = crate::control::listen();
    let mut started = Instant::now();
    let mut warming = load.warming();
    let mut warmup_requests = 0;
    let mut total = Metrics::default();
    let mut each = vec![Metrics::default(); which.len()];
    let mut interrupted = false;
    let mut pump = tokio::time::interval(PUMP);
    loop {
        tokio::select! {
            _ = pump.tick() => {
                if warming && !load.warming() {
                    warming = false;
                    started = Instant::now();
                }
                let over = !load.drain(|stat| {
                    if stat.warmup {
                        warmup_requests += 1;
                        return;
                    }
                    total.record(&stat);
                    if let Some(metrics) = each.get_mut(stat.endpoint as usize) {
                        metrics.record(&stat);
                    }
                });
                exporter::publish(|| {
                    let rows: Vec<(String, &Metrics)> =
                        row_labels.iter().cloned().zip(each.iter()).collect();
                    exporter::run_page(
                        &args.target_label(),
                        &total,
                        &timeline,
                        started.elapsed(),
                        args.concurrency as usize,
                        &rows,
                    )
                });
                if !warming {
                    crate::webhook::progress(|| hook_progress(&total, started.elapsed(), plan(args), None, 0));
                }
                if over {
                    break;
                }
            }
            _ = tokio::signal::ctrl_c(), if !interrupted => {
                interrupted = true;
                load.stop();
            }
            said = crate::control::next(&mut control) => {
                let asked = answer_ask(args, &said, || {
                    serde_json::to_value(json_report::JsonReport::generate(&total, started.elapsed(), interrupted)).unwrap_or_default()
                });
                if !asked && crate::control::apply(&said, &load) && !interrupted {
                    interrupted = true;
                    load.stop();
                }
            }
        }
    }
    let elapsed = started.elapsed();
    let report = json_report::JsonReport::generate(&total, elapsed, interrupted)
        .with_generator(
            load.threads(),
            load.peak_busy(),
            load.rate().map(|r| (r, load.missed())),
        )
        .with_target("api", None, &run.spec.base_url, args.concurrency)
        .with_warmup(args.warmup(), warmup_requests)
        .with_connects(&connects)
        .with_verdict(&verdict_of(
            args,
            &total,
            &[],
            interrupted,
            &connects,
            load.concurrency(),
        ));
    let mut report = serde_json::to_value(&report)?;
    let ms = |d: std::time::Duration| (d.as_secs_f64() * 1_000_000.0).round() / 1000.0;
    let endpoints: Vec<serde_json::Value> = which
        .iter()
        .zip(&each)
        .map(|(&index, m)| {
            serde_json::json!({
                "endpoint": run.endpoints[index].label,
                "requests": m.total,
                "failed_requests": m.total - m.success,
                "requests_per_second": m.rps(elapsed),
                "median_ms": ms(m.percentile(50.0)),
                "p99_ms": ms(m.percentile(99.0)),
                "status_codes": m.status_codes.iter().map(|(k, v)| (k.to_string(), *v)).collect::<std::collections::BTreeMap<_, _>>(),
            })
        })
        .collect();
    report["endpoints"] = serde_json::Value::Array(endpoints);
    if let Some(found) = &run.found {
        report["spec_found"] = serde_json::json!({
            "url": found.url,
            "framework": found.framework,
        });
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    hooks_end(args, &report, Some(&total), Vec::new(), None);
    exit_if_failed(args, &total).await;
    Ok(())
}

/// The plan screen, then the dashboard with one row per endpoint, and
/// back, until the user quits. Returns the report of the last run. The
/// terminal is already the dashboard's.
pub(crate) async fn api_session(
    args: &Cli,
    run: &mut crate::api::ApiRun,
) -> Result<(Option<String>, Option<Metrics>), Box<dyn std::error::Error>> {
    // The dashboard's title shows the API rather than one URL
    let mut shown = args.clone();
    shown.method = "API".into();
    shown.url = run.spec.base_url.clone();
    let mut planning = true;
    loop {
        if planning {
            match ui::PlanScreen::new(run, &mut shown).run().await? {
                ui::PlanOutcome::Start => planning = false,
                ui::PlanOutcome::Quit => return Ok((None, None)),
            }
            shown.url = run.spec.base_url.clone();
        }
        let which = run.enabled();
        let targets = run.targets(&shown, &which)?;
        let (clients, connects) =
            run.clients(&shown, shards(&shown, shown.concurrency as usize))?;
        let mut load = load::start_targets(
            clients,
            targets,
            shown.concurrency as usize,
            plan(&shown),
            true,
        );
        log_requests(&shown, &mut load, endpoint_names(run, &which))?;
        if let Some(warmup) = shown.warmup() {
            load.set_warmup(warmup);
        }
        load.set_rate(shown.rate);
        let mut dashboard = ui::Dashboard::new(shown.clone(), plan(&shown))
            .with_endpoints(run.views(&shown, &which))
            .with_connects(connects);
        let outcome = dashboard.run(&mut load).await?;
        shown.concurrency = load.concurrency() as u32;
        match outcome {
            ui::Outcome::Restart => {}
            ui::Outcome::Edit => planning = true,
            ui::Outcome::Quit => {
                return Ok((dashboard.report(), Some(dashboard.metrics().clone())))
            }
        }
    }
}

pub(crate) async fn run_api(
    args: &Cli,
    api: &cli::ApiArgs,
) -> Result<(), Box<dyn std::error::Error>> {
    let guard = guard::Guard::of(args);
    // Fetching the spec, or looking for it, is traffic too
    if let Err(e) = guard.check_spec(&api.spec) {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
    if args.dry_run && crate::openapi::is_base_url(&api.spec) {
        return print_plan(args, &probe_plan(&guard, &api.spec, "api"));
    }
    let mut run = match crate::api::ApiRun::load(api, &guard.hosts).await {
        Ok(run) => run,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    if let Some(found) = &run.found {
        eprintln!("found the spec at {}", found.describe());
    }
    // Every URL an endpoint can be sent to, not only the server's: a path
    // or a value can take a request somewhere the base URL doesn't say
    let every_url = || {
        (0..run.endpoints.len()).try_for_each(|index| {
            run.urls(index).iter().try_for_each(|url| {
                guard
                    .check_url(url)
                    .map_err(|e| format!("{}: {e}", run.endpoints[index].label))
            })
        })
    };
    if let Err(e) = guard
        .check_url(&run.spec.base_url)
        .and_then(|_| every_url())
        .and_then(|_| guard.check_run(args))
    {
        eprintln!("error: {e}");
        std::process::exit(2);
    }
    if args.dry_run {
        let which = run.enabled();
        let labels: Vec<String> = which
            .iter()
            .map(|&i| run.endpoints[i].label.clone())
            .collect();
        let plan = guard::Plan {
            mode: "api",
            targets: std::iter::once(run.spec.base_url.clone())
                .chain(labels.iter().take(20).cloned())
                .collect(),
            more_targets: labels.len().saturating_sub(20),
            headers: guard::Plan::headers_of(&args.headers),
            load: format!(
                "{} endpoint{} on; {}",
                labels.len(),
                if labels.len() == 1 { "" } else { "s" },
                guard::Plan::load_of(args, "requests")
            ),
            settings: guard::Plan::settings_of(args),
            guard: guard.describe(),
            notes: if labels.is_empty() {
                vec!["no endpoint is on: --all, --tag or --only pick some".into()]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        return print_plan(args, &plan);
    }
    if args.json {
        return run_api_json(args, &run).await;
    }
    if headless(args) {
        let which = endpoints_or_exit(&run);
        let targets = run.targets(args, &which)?;
        let (clients, connects) = run.clients(args, shards(args, args.concurrency as usize))?;
        let mut load = load::start_targets(
            clients,
            targets,
            args.concurrency as usize,
            plan(args),
            false,
        );
        log_requests(args, &mut load, endpoint_names(&run, &which))?;
        load.set_rate(args.rate);
        if let Some(warmup) = args.warmup() {
            load.set_warmup(warmup);
        }
        let mut shown = args.clone();
        shown.method = "API".into();
        shown.url = run.spec.base_url.clone();
        let dashboard = ui::Dashboard::new(shown, plan(args))
            .with_endpoints(run.views(args, &which))
            .with_connects(connects);
        return headless_dashboard(args, dashboard, load).await;
    }

    let check = update::Check::start();
    let (report, metrics) = {
        let _watchdog = CtrlCWatchdog::arm();
        let _terminal = TerminalGuard::enter()?;
        api_session(args, &mut run).await?
    };
    if let Some(report) = report {
        print_report(&report);
    }
    say_if_newer(check).await;
    if let Some(metrics) = metrics {
        exit_if_failed(args, &metrics).await;
    }
    Ok(())
}

/// The endpoints' names by their number in the run, for `--requests-csv`
fn endpoint_names(run: &crate::api::ApiRun, which: &[usize]) -> Vec<String> {
    which
        .iter()
        .map(|&index| run.endpoints[index].label.clone())
        .collect()
}
