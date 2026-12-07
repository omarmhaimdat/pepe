//! The modes: one file per subcommand, each running its mode to the end
//! (with the screens, headless, or as `--json`) and leaving what it leaves
//! in the shell. What they share is here: starting the load, the report,
//! the verdict, `--dry-run`, `--fail-if`, and the update notice.

pub mod api;
pub mod compare;
pub mod flow;
pub mod history;
pub mod init;
pub mod logs;
pub mod ping;
pub mod ramp;
pub mod replay;
pub mod run;

use std::io::{stderr, stdin, stdout, IsTerminal};
use std::sync::Arc;
use std::time::Instant;

use crate::cli::{self, Cli};
use crate::load::{LoadHandle, Plan};
use crate::metrics::Metrics;
use crate::ramp::{Ramp, RampPlan, Tick};
use crate::store::{self, Store};
use crate::terminal::{CtrlCWatchdog, TerminalGuard};
use crate::{
    diagnose, exporter, guard, insights, json_report, load, metrics, request, timeline, ui, update,
    PepeError, SNAPSHOT_EVERY,
};

pub(crate) fn plan(args: &Cli) -> Plan {
    if let Some(stages) = args.parsed_stages() {
        return Plan::Duration(crate::stages::total_duration(&stages));
    }
    match args.run_duration() {
        Some(duration) => Plan::Duration(duration),
        None => Plan::Count(args.number as u64),
    }
}

/// Apply warmup, arrival distribution, rate, and multi-stage profiles to a load
pub(crate) fn apply_pacing(load: &LoadHandle, args: &Cli) {
    if let Some(warmup) = args.warmup() {
        load.set_warmup(warmup);
    }
    load.set_distribution(args.distribution);
    load.set_rate(args.rate);
    if let Some(stages) = args.parsed_stages() {
        load.set_stages(stages, args.concurrency, args.rate);
    }
}

/// Shard threads for a run: what `--threads` asked for, or one
pub(crate) fn shards(args: &Cli, concurrency: usize) -> load::Threads {
    load::shards(concurrency, args.threads)
}

/// One client per load shard, and where their connection times go
pub(crate) fn clients_for(
    request: &request::Request,
    args: &Cli,
    concurrency: usize,
) -> Result<(load::Senders, Arc<request::ConnectTimes>), PepeError> {
    request.build_clients(shards(args, concurrency))
}

/// `previews`: keep the start of each body, which only the dashboard shows
pub(crate) fn start_load(
    args: &Cli,
    previews: bool,
) -> Result<(LoadHandle, Arc<request::ConnectTimes>), PepeError> {
    let peak = args
        .parsed_stages()
        .and_then(|s| crate::stages::peak_concurrency(&s))
        .unwrap_or(args.concurrency)
        .max(args.concurrency) as usize;
    let (load, connects) =
        start_requests(args, peak, args.concurrency as usize, plan(args), previews)?;
    apply_pacing(&load, args);
    Ok((load, connects))
}

/// The load of a run or a ramp: its request, or with `--vars` one for
/// each row, sent in turn. `peak` is the most concurrency it will reach.
pub(crate) fn start_requests(
    args: &Cli,
    peak: usize,
    concurrency: usize,
    plan: Plan,
    previews: bool,
) -> Result<(LoadHandle, Arc<request::ConnectTimes>), PepeError> {
    let Some((vars, fill)) = args.rows()? else {
        let request = args.request()?;
        let (clients, connects) = clients_for(&request, args, peak)?;
        let mut load = load::start(clients, request, concurrency, plan, previews);
        log_requests(args, &mut load, Vec::new())?;
        return Ok((load, connects));
    };
    // The clients' shared headers are the first row's; each row keeps
    // only the ones with holes, which win over those name by name. A row
    // is a request kept ready, so it holds no more than it must.
    let (clients, connects) = clients_for(&args.row_request(&vars, &fill, 0)?, args, peak)?;
    let filled = fill.filled_headers();
    // Sized once: grown by doubling, a million rows would be there twice
    let mut targets = Vec::with_capacity(vars.rows.len());
    for index in 0..vars.rows.len() {
        let mut request = args.row_request(&vars, &fill, index)?;
        let mut headers = reqwest::header::HeaderMap::new();
        for (name, value) in std::mem::take(&mut request.headers).iter() {
            if filled.iter().any(|n| name.as_str().eq_ignore_ascii_case(n)) {
                headers.append(name, value.clone());
            }
        }
        targets.push(load::Target {
            headers,
            request,
            endpoint: 0,
            weight: 1,
        });
    }
    drop(vars);
    let mut load = load::start_targets(clients, targets, concurrency, plan, previews);
    log_requests(args, &mut load, Vec::new())?;
    Ok((load, connects))
}

/// `--requests-csv FILE`: every request of the load from now on, a line
/// each; `names` are its endpoints' or steps' names, by their number
pub(crate) fn log_requests(
    args: &Cli,
    load: &mut LoadHandle,
    names: Vec<String>,
) -> Result<(), PepeError> {
    let Some(path) = &args.requests_csv else {
        return Ok(());
    };
    load.log_requests(path, names).map_err(|e| {
        PepeError::IoError(std::io::Error::new(
            e.kind(),
            format!("--requests-csv {}: {e}", path.display()),
        ))
    })
}

/// How often the `--json` modes collect results (see `LoadHandle::drain`)
pub(crate) const PUMP: std::time::Duration = std::time::Duration::from_millis(25);

/// The report left in the shell, with the verdict in its colours when the
/// shell shows them
pub(crate) fn print_report(report: &str) {
    let color = stdout().is_terminal() && !ui::theme::no_color();
    print!("{}", ui::theme::color_report(report, color));
}

/// `--otlp`, after the text report: the breakdown and what it says
pub(crate) fn print_spans(spans: &crate::otlp::Breakdown, metrics: &Metrics) {
    let mut text = spans.text();
    for note in spans.notes(metrics.percentile(50.0)) {
        text.push_str(&format!("  · {}\n", note.text));
    }
    print_report(&text);
}

/// After the report: Pepe mentions a newer release, if the look that
/// started with the run found one
pub(crate) async fn say_if_newer(check: update::Check) {
    if let Some(latest) = check.finish().await {
        eprint!(
            "{}",
            update::notice(&latest, stderr().is_terminal() && !ui::theme::no_color())
        );
    }
}

/// What to print once the terminal is back to normal
#[derive(Default)]
pub(crate) struct Farewell {
    /// The end-of-run report
    report: Option<String>,
    /// What the run measured, for `--fail-if`
    metrics: Option<Metrics>,
    /// The command that reproduces settings chosen on the setup screen
    command: Option<String>,
    /// The end-of-run report as JSON, for `--record`, unless the screen
    /// recorded it already
    result: Option<String>,
    /// `--otlp`: what to ask of the spans
    spans: Option<crate::otlp::Query>,
}

/// `--record` asks for a saved test to record under, and a run or a ramp
pub(crate) fn check_record(args: &Cli) -> Result<(), String> {
    match &args.command {
        None | Some(cli::Command::Ramp(_)) | Some(cli::Command::Ping(_)) => {}
        Some(_) => {
            return Err(
                "--record keeps a run's, a ramp's or a ping's report, not this mode's".into(),
            )
        }
    }
    if store::test_of(args).is_none() {
        return Err(
            "--record needs a saved test to record under: run it with --load NAME, or add --keep NAME"
                .into(),
        );
    }
    Ok(())
}

/// `--record`: the run's report into the store under its test, said on
/// stderr. With `pepe rerun`, what moved since the run before, when there
/// was one.
pub(crate) fn record_result(
    args: &Cli,
    json: &str,
) -> Result<Option<crate::compare::Comparison>, Box<dyn std::error::Error>> {
    let Some(name) = store::test_of(args) else {
        return Ok(None);
    };
    let store = Store::local();
    let previous = store.last_run(&name);
    let path = store.record(&name, json)?;
    eprintln!("recorded {} · pepe history {name}", path.display());
    if args.rerun.is_none() {
        return Ok(None);
    }
    let Some(previous) = previous else {
        eprintln!("the first recorded run of `{name}`: nothing to compare with yet");
        return Ok(None);
    };
    let before = crate::compare::Side::read(&previous.path)?;
    let after = crate::compare::Side::read(&path)?;
    Ok(Some(crate::compare::compare(&before, &after)))
}

/// After a `pepe rerun`: the comparison as text (JSON took the report's
/// place already), and exit 1 under `--gate` on a regression
pub(crate) fn finish_rerun(args: &Cli, comparison: Option<&crate::compare::Comparison>) {
    let Some(comparison) = comparison else { return };
    if !args.json {
        print_report(&comparison.report());
    }
    if args.rerun.as_ref().is_some_and(|r| r.gate) && comparison.regression {
        std::process::exit(1);
    }
}

/// A ramp's load has no end of its own: the ramp stops it
pub(crate) const UNTIL_STOPPED: std::time::Duration =
    std::time::Duration::from_secs(365 * 24 * 60 * 60);

/// What the dashboard would have said of a run, for its JSON report:
/// the findings, with where the time went
pub(crate) fn verdict_of(
    args: &Cli,
    metrics: &Metrics,
    samples: &[timeline::Sample],
    interrupted: bool,
    connects: &request::ConnectTimes,
    concurrency: usize,
) -> insights::Verdict {
    let mut verdict = insights::verdict(metrics, samples, interrupted);
    let hist = connects.histogram();
    for note in insights::phase_notes(metrics, Some(&hist), !args.disable_keepalive, concurrency) {
        verdict.level = verdict.level.max(note.level);
        verdict.notes.push(note);
    }
    verdict
}

/// `--dry-run`: the plan, as text or as JSON, and nothing sent
pub(crate) fn print_plan(args: &Cli, plan: &guard::Plan) -> Result<(), Box<dyn std::error::Error>> {
    if args.json {
        println!("{}", serde_json::to_string_pretty(&plan.json())?);
    } else {
        print!("{}", plan.text());
    }
    Ok(())
}

/// No terminal to draw on, and no `--json`: the run goes to its end and
/// the report the dashboard would have left is printed, so a forgotten
/// flag in a script costs nothing
pub(crate) fn headless(args: &Cli) -> bool {
    !(args.json || (stdin().is_terminal() && stdout().is_terminal()))
}

/// A dashboard mode without the dashboard: to the end, then the report
pub(crate) async fn headless_dashboard(
    args: &Cli,
    mut dashboard: ui::Dashboard,
    mut load: LoadHandle,
) -> Result<(), Box<dyn std::error::Error>> {
    let check = update::Check::start();
    dashboard.run_headless(&mut load).await?;
    let spans = match dashboard.spans() {
        Some(query) => query.answer().await,
        None => None,
    };
    if let Some(report) = dashboard.report() {
        print_report(&report);
    }
    if let Some(spans) = &spans {
        print_spans(spans, dashboard.metrics());
    }
    let comparison = if args.record {
        let mut json = dashboard.report_json(&load);
        if let Some(spans) = &spans {
            json = json.with_spans(spans);
        }
        record_result(args, &json.to_json()?)?
    } else {
        None
    };
    say_if_newer(check).await;
    exit_if_failed(args, dashboard.metrics()).await;
    finish_rerun(args, comparison.as_ref());
    Ok(())
}

/// A plain run or a ramp with no terminal
pub(crate) async fn run_headless(
    args: &Cli,
    ramp: Option<cli::RampArgs>,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(ramp) = ramp {
        let plan = match RampPlan::from_args(&ramp) {
            Ok(plan) => plan,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        };
        let check = update::Check::start();
        let (ramp, _load) = ramp::climb(args, plan).await?;
        print_report(&crate::ramp::report(args, &ramp));
        let comparison = if args.record {
            let mut report = crate::ramp::json(&ramp);
            store::stamp_test(&mut report, args);
            record_result(args, &serde_json::to_string_pretty(&report)?)?
        } else {
            None
        };
        say_if_newer(check).await;
        exit_if_failed(args, &ramp.total).await;
        finish_rerun(args, comparison.as_ref());
        return Ok(());
    }
    let (load, connects) = start_load(args, false)?;
    let dashboard = ui::Dashboard::new(args.clone(), plan(args)).with_connects(connects);
    headless_dashboard(args, dashboard, load).await
}

/// Each `--fail-if` the run crossed, and what the measure was:
/// "p99 > 300ms: p99 was 412ms"
pub(crate) fn crossed(args: &Cli, metrics: &Metrics) -> Vec<String> {
    let mut out = Vec::new();
    for text in &args.fail_if {
        let Ok(condition) = crate::ramp::Condition::parse(text) else {
            continue;
        };
        if !condition.crossed(metrics) {
            continue;
        }
        let was = match condition.measure {
            crate::ramp::Measure::Latency(p) => {
                format!("p{p} was {}", ui::format::latency(metrics.percentile(p)))
            }
            crate::ramp::Measure::Errors => format!("errors were {:.1}%", metrics.error_rate()),
        };
        out.push(format!("{}: {was}", condition.text));
    }
    out
}

/// `--fail-if`: say which conditions the run crossed and end with exit
/// code 4; nothing happens when none was, or none was given. The
/// webhooks' last messages go out first.
pub(crate) async fn exit_if_failed(args: &Cli, metrics: &Metrics) {
    crate::webhook::flush().await;
    let crossed = crossed(args, metrics);
    for text in &crossed {
        eprintln!("✖ --fail-if {text}");
    }
    if !crossed.is_empty() {
        std::process::exit(4);
    }
}

/// What the webhooks call this run
pub(crate) fn hook_run(args: &Cli) -> crate::webhook::Run {
    let mut shown = args.clone();
    // A flow's dashboard shows FLOW for its method; the command has none
    let flow = args.method == "FLOW";
    if flow {
        shown.method = "GET".into();
    }
    let (mode, load) = match &args.command {
        Some(cli::Command::Ramp(r)) => (
            "ramp",
            format!(
                "concurrency {} to {} by {}, each step held {}",
                r.from, r.to, r.step, r.every
            ),
        ),
        Some(cli::Command::Ping(p)) => ("ping", format!("a ping every {}", p.every)),
        Some(cli::Command::Api(_)) => ("api", guard::Plan::load_of(args, "requests")),
        Some(cli::Command::Replay(_)) => ("replay", guard::Plan::load_of(args, "requests")),
        Some(cli::Command::Flow(_)) => ("flow", guard::Plan::load_of(args, "chains")),
        _ => ("run", guard::Plan::load_of(args, "requests")),
    };
    let target = match &args.command {
        Some(cli::Command::Ping(p)) => p.targets.join(", "),
        _ if flow => args.url.clone(),
        _ => args.target_label(),
    };
    let planned = match &args.command {
        Some(cli::Command::Ramp(_)) => RampPlan::from_args(match &args.command {
            Some(cli::Command::Ramp(r)) => r,
            _ => unreachable!(),
        })
        .ok()
        .map(|plan| plan.every * plan.levels.len() as u32),
        Some(cli::Command::Ping(_)) => args.run_duration(),
        _ => args.run_duration(),
    };
    crate::webhook::Run {
        mode: mode.into(),
        target,
        test: store::test_of(args),
        command: shown.command_line_masked(),
        load,
        host: gethostname::gethostname().to_string_lossy().into_owned(),
        who: std::env::var("USER")
            .or_else(|_| std::env::var("USERNAME"))
            .unwrap_or_default(),
        planned,
        rate: args.rate,
        concurrency: args.concurrency as usize,
        served: std::env::var(crate::slack::RUN_ENV).ok(),
        by: std::env::var(crate::slack::BY_ENV)
            .ok()
            .filter(|b| !b.is_empty()),
        buttons: crate::slack::app_token().is_some(),
    }
}

/// The run's numbers so far, for a webhook's progress: with the seconds
/// of `timeline` for its sparklines, when the mode keeps one
pub(crate) fn hook_progress(
    metrics: &Metrics,
    elapsed: std::time::Duration,
    plan: Plan,
    timeline: Option<&timeline::Timeline>,
    anomalies: usize,
) -> crate::webhook::Progress {
    let done = match plan {
        Plan::Count(0) => None,
        Plan::Count(n) => Some(metrics.total as f64 / n as f64),
        Plan::Duration(d) if d.is_zero() || d >= UNTIL_STOPPED => None,
        Plan::Duration(d) => Some(elapsed.as_secs_f64() / d.as_secs_f64()),
    };
    let series = timeline
        .map(|t| {
            let samples = t.samples();
            samples
                .iter()
                .skip(samples.len().saturating_sub(60))
                .map(|s| (s.rps, s.p99_ms))
                .collect()
        })
        .unwrap_or_default();
    // What failed, by cause, most first, with the first body of the first
    let top = metrics.failures().top();
    let failures: Vec<(String, u64)> = top
        .iter()
        .map(|(cause, c)| (cause.to_string(), c.count))
        .collect();
    let first_body = top
        .first()
        .and_then(|(_, c)| c.example.as_deref())
        .map(|b| b.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|b| !b.is_empty());
    let median_ms = |h: &metrics::Histogram| {
        if h.count() == 0 {
            0.0
        } else {
            h.percentile(50.0) as f64 / 1e3
        }
    };
    crate::webhook::Progress {
        elapsed,
        done: done.map(|d| d.clamp(0.0, 1.0)),
        requests: metrics.total,
        failed: metrics.total - metrics.success,
        rps: metrics.total as f64 / elapsed.as_secs_f64().max(0.001),
        p50: metrics.percentile(50.0),
        p99: metrics.percentile(99.0),
        series,
        failures,
        anomalies,
        p95: metrics.percentile(95.0),
        bytes: metrics.bytes,
        wait_ms: median_ms(metrics.phase(metrics::Phase::FirstByte)),
        read_ms: median_ms(metrics.phase(metrics::Phase::Download)),
        first_body,
        second: timeline.and_then(|t| t.samples().back().map(Into::into)),
        ..crate::webhook::Progress::default()
    }
}

/// A ramp's numbers so far: all its steps' requests, through its length
pub(crate) fn ramp_progress(ramp: &Ramp, now: Instant) -> crate::webhook::Progress {
    let length = ramp.plan.every * ramp.plan.levels.len() as u32;
    hook_progress(
        &ramp.total,
        ramp.elapsed(now),
        Plan::Duration(length),
        None,
        0,
    )
}

/// The run's end: its report to the webhooks, and with `--html` to a page.
/// Each `--fail-if` is held against `metrics`, `failed` says what else
/// failed it, `timeline` gives the page its seconds, and for a saved test
/// the run is held against the test's last recorded one.
pub(crate) fn hooks_end(
    args: &Cli,
    report: &impl serde::Serialize,
    metrics: Option<&Metrics>,
    failed: Vec<String>,
    timeline: Option<&timeline::Timeline>,
) {
    if !crate::webhook::live() && args.export.is_empty() {
        return;
    }
    let Ok(report) = serde_json::to_value(report) else {
        return;
    };
    let checks = metrics.map(|m| checks(args, m)).unwrap_or_default();
    let last = last_comparison(args, &report);
    if crate::webhook::live() {
        let compared = last
            .as_ref()
            .map(|(comparison, when)| crate::webhook::Compared {
                verdict: comparison.verdict.headline().to_string(),
                regression: comparison.regression,
                summary: moved(comparison),
                when: format!("against the run {when}"),
            });
        crate::webhook::end(
            &report,
            &crate::webhook::Ending {
                checks: checks.clone(),
                failed: failed.clone(),
                compared,
            },
        );
    }
    if !args.export.is_empty() {
        let snap = snapshot(report, checks, failed, last, timeline);
        for path in &args.export {
            let saved = crate::export::Format::of_path(path)
                .and_then(|format| crate::export::save(format, &snap, path));
            match saved {
                Ok(path) => eprintln!("exported {}", path.display()),
                Err(e) => eprintln!("couldn't export: {e}"),
            }
        }
    }
}

/// What an export of a run is made from
pub(crate) fn snapshot(
    report: serde_json::Value,
    checks: Vec<crate::webhook::Check>,
    failed: Vec<String>,
    compared: Option<(crate::compare::Comparison, String)>,
    timeline: Option<&timeline::Timeline>,
) -> crate::export::Snapshot {
    let seconds = timeline
        .map(|t| {
            t.whole_run()
                .iter()
                .map(|s| crate::html::Point {
                    at: s.at,
                    rps: s.rps,
                    p50: s.p50_ms,
                    p99: s.p99_ms,
                    errors: s.errors,
                })
                .collect()
        })
        .unwrap_or_default();
    crate::export::Snapshot {
        report,
        extras: crate::html::Extras {
            seconds,
            checks,
            failed,
            compared,
            host: gethostname::gethostname().to_string_lossy().into_owned(),
            when: now_said(),
        },
        text: None,
    }
}

/// Now, as a page says when a run was: "Oct 18, 2026 14:00"
pub(crate) fn now_said() -> String {
    std::process::Command::new("date")
        .arg("+%b %d, %Y %H:%M")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// `pepe export REPORT.json`: the report in another shape, beside it or
/// where `-o` says, in the format its extension or `--to` says
pub(crate) fn export_report(what: &cli::ExportArgs) -> Result<(), String> {
    use crate::export::{Format, Snapshot};
    let text = std::fs::read_to_string(&what.report)
        .map_err(|e| format!("couldn't read {}: {e}", what.report.display()))?;
    let report: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("{} isn't a JSON report: {e}", what.report.display()))?;
    if report.get("summary").is_none()
        && report.get("steps").is_none()
        && report.get("targets").is_none()
        && !crate::export::is_logs(&report)
    {
        return Err(format!(
            "{} is no run's, ramp's, ping's or logs' report",
            what.report.display()
        ));
    }
    // nginx's logs have their tests, and nothing else to export
    let logs = crate::export::is_logs(&report);
    let formats: Vec<Format> = match (what.to.as_deref(), &what.out) {
        (Some("all") | None, None) if logs => vec![Format::Junit],
        (Some("all"), _) => Format::ALL
            .into_iter()
            .filter(|f| *f != Format::Json && !(*f == Format::Html && report["mode"] == "ping"))
            .collect(),
        (Some(to), _) => vec![Format::parse(to)?],
        (None, Some(out)) => vec![Format::of_path(out)?],
        (None, None) => vec![Format::Html],
    };
    let snap = Snapshot {
        report,
        ..Snapshot::default()
    };
    for format in formats {
        let path = match &what.out {
            Some(out) => out.with_extension(format.ext()),
            None => what.report.with_extension(format.ext()),
        };
        let path = crate::export::save(format, &snap, &path)?;
        eprintln!("exported {}", path.display());
        if what.open {
            crate::slack::open_browser(&path.display().to_string());
        }
    }
    Ok(())
}

/// Each `--fail-if`, whether the run held it off, and what it measured
pub(crate) fn checks(args: &Cli, metrics: &Metrics) -> Vec<crate::webhook::Check> {
    args.fail_if
        .iter()
        .filter_map(|text| crate::ramp::Condition::parse(text).ok())
        .map(|condition| {
            let measured = match condition.measure {
                crate::ramp::Measure::Latency(p) => {
                    format!("p{p} was {}", ui::format::latency(metrics.percentile(p)))
                }
                crate::ramp::Measure::Errors => {
                    format!("errors were {:.1}%", metrics.error_rate())
                }
            };
            crate::webhook::Check {
                held: !condition.crossed(metrics),
                text: condition.text.clone(),
                measured,
            }
        })
        .collect()
}

/// What moved, the significant changes a few at a time: "p99 +38% · req/s
/// −6%", and a warning when the two runs weren't alike
fn moved(comparison: &crate::compare::Comparison) -> String {
    let mut parts: Vec<String> = comparison
        .changes
        .iter()
        .filter(|c| c.significant)
        .filter_map(|c| {
            let pct = c.change_percent?;
            let sign = if pct >= 0.0 { "+" } else { "−" };
            Some(format!(
                "{} {sign}{:.0}%",
                crate::compare::short_name(c.metric),
                pct.abs()
            ))
        })
        .take(3)
        .collect();
    if parts.is_empty() {
        parts.push("nothing moved past the noise".into());
    }
    let mut out = parts.join(" · ");
    if let Some(unlike) = comparison
        .findings
        .iter()
        .find(|f| f.text.starts_with("Different"))
    {
        out.push_str(&format!("\n⚠️ {}", unlike.text));
    }
    out
}

/// A question asked in the run's Slack thread, answered there from the
/// run's report as it stands; true when it was one
pub(crate) fn answer_ask(
    args: &Cli,
    said: &crate::control::Said,
    report: impl FnOnce() -> serde_json::Value,
) -> bool {
    let (crate::control::Command::Ask(question), by) = said else {
        return false;
    };
    let report = report();
    let compared = last_comparison(args, &report);
    let text = crate::slack::answer::answer(question, &report, compared.as_ref());
    crate::webhook::reply_in_thread(match by {
        Some(by) => format!("<@{by}> {text}"),
        None => text,
    });
    true
}

/// A saved test's run against its last recorded one, and when that was
pub(crate) fn last_comparison(
    args: &Cli,
    report: &serde_json::Value,
) -> Option<(crate::compare::Comparison, String)> {
    let name = store::test_of(args)?;
    let last = Store::local().last_run(&name)?;
    let before = crate::compare::Side::read(&last.path).ok()?;
    let after = crate::compare::Side::of_report("this run".into(), report).ok()?;
    let comparison = crate::compare::compare(&before, &after);
    let ago = last.when.elapsed().unwrap_or_default();
    Some((comparison, format!("{} ago", ui::format::span(ago))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A server that answers every request on a kept connection and
    /// keeps each one's head
    async fn heads() -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let kept = kept.clone();
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 4096];
                    loop {
                        let Ok(n) = sock.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        raw.extend_from_slice(&buf[..n]);
                        while let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&raw[..end]).into_owned();
                            let length = head
                                .to_lowercase()
                                .lines()
                                .find_map(|l| {
                                    l.strip_prefix("content-length: ").map(str::to_string)
                                })
                                .map_or(0, |v| v.trim().parse().unwrap());
                            if raw.len() < end + 4 + length {
                                break;
                            }
                            let body = String::from_utf8_lossy(&raw[end + 4..end + 4 + length]);
                            kept.lock().unwrap().push(format!("{head}\r\n\r\n{body}"));
                            raw.drain(..end + 4 + length);
                            let _ = sock
                                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
                                .await;
                        }
                    }
                });
            }
        });
        (url, seen)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_request_takes_the_next_row() {
        let (url, seen) = heads().await;
        let dir = std::env::temp_dir().join(format!("pepe-vars-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("users.csv");
        std::fs::write(&file, "id,token\n1,aaa\n2,bbb\n3,ccc\n").unwrap();
        let mut args = Cli::parse_from([
            "pepe",
            "-n",
            "4",
            "-c",
            "1",
            "-m",
            "POST",
            "-H",
            "Authorization: Bearer {{token}}",
            "-H",
            "X-Static: kept",
            "-d",
            "id={{id}}",
            "--vars",
            file.to_str().unwrap(),
            &format!("{url}/users/{{{{id}}}}"),
        ]);
        args.validate().unwrap();
        let (mut load, _) = start_requests(&args, 1, 1, plan(&args), false).unwrap();
        while load.recv().await.is_some() {}
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 4, "{seen:?}");
        for (head, (id, token)) in
            seen.iter()
                .zip([("1", "aaa"), ("2", "bbb"), ("3", "ccc"), ("1", "aaa")])
        {
            let lower = head.to_lowercase();
            assert!(
                head.starts_with(&format!("POST /users/{id} HTTP/1.1")),
                "{head}"
            );
            assert!(
                lower.contains(&format!("authorization: bearer {token}")),
                "{head}"
            );
            assert!(lower.contains("x-static: kept"), "{head}");
            assert!(head.ends_with(&format!("id={id}")), "{head}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn vars_are_checked_before_anything_is_sent() {
        let dir = std::env::temp_dir().join(format!("pepe-vars-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ids.csv");
        std::fs::write(&file, "id\n1\n").unwrap();
        let file = file.to_str().unwrap();
        let check = |argv: &[&str]| {
            let mut args = Cli::parse_from(argv);
            if let Some(cli::Command::Ramp(ramp)) = &args.command {
                args.url = ramp.url.clone();
            }
            args.validate().map_err(|e| e.to_string())
        };
        let n = ["pepe", "-n", "2", "-c", "1", "--vars", file];
        assert!(check(&[&n[..], &["https://x.io/{{id}}"]].concat()).is_ok());
        let missing = check(&[&n[..], &["https://x.io/{{uid}}"]].concat()).unwrap_err();
        assert!(missing.contains("{{uid}} isn't a column"), "{missing}");
        let none = check(&[&n[..], &["https://x.io/"]].concat()).unwrap_err();
        assert!(none.contains("no {{holes}}"), "{none}");
        // The host itself may be a value
        assert!(check(&[&n[..], &["https://{{id}}.x.io/"]].concat()).is_ok());
        assert!(check(&["pepe", "ramp", "--vars", file, "https://x.io/{{id}}"]).is_ok());
        let api = check(&["pepe", "api", "spec.yaml", "--vars", file]).unwrap_err();
        assert!(api.contains("a run, a ramp or a flow"), "{api}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
