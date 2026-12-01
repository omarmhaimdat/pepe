//! A run's report in the shape someone needs it: a page for people
//! (HTML), the report for scripts (JSON), a summary for a pull request or
//! an issue (Markdown), what pepe prints (text), the run's numbers a row at
//! a time (CSV), the thresholds as tests for CI (JUnit XML). The screens'
//! export page (F4), `--export FILE` and
//! `pepe export REPORT.json` all go through here.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::html::{Extras, Point};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Html,
    Json,
    Markdown,
    Text,
    Csv,
    /// JUnit XML
    Junit,
}

impl Format {
    pub const ALL: [Format; 6] = [
        Format::Html,
        Format::Json,
        Format::Markdown,
        Format::Text,
        Format::Csv,
        Format::Junit,
    ];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Html => "html",
            Format::Json => "json",
            Format::Markdown => "md",
            Format::Text => "txt",
            Format::Csv => "csv",
            Format::Junit => "xml",
        }
    }

    /// What it is, on the export page
    pub fn label(self) -> &'static str {
        match self {
            Format::Html => "Page",
            Format::Json => "Report",
            Format::Markdown => "Summary",
            Format::Text => "Text",
            Format::Csv => "Numbers",
            Format::Junit => "Tests",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Format::Html => "curves, thresholds, the last run: for people",
            Format::Json => "the whole report: for scripts and pepe compare",
            Format::Markdown => "the verdict and numbers: for a PR or an issue",
            Format::Text => "what pepe prints when you quit",
            Format::Csv => "a row a second (a step, a target): for a sheet",
            Format::Junit => "each threshold a test, JUnit XML: for CI",
        }
    }

    /// The format a file's extension asks for
    pub fn of_path(path: &Path) -> Result<Format, String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "html" | "htm" => Ok(Format::Html),
            "json" => Ok(Format::Json),
            "md" | "markdown" => Ok(Format::Markdown),
            "txt" | "text" => Ok(Format::Text),
            "csv" => Ok(Format::Csv),
            "xml" => Ok(Format::Junit),
            _ => Err(format!(
                "{}: the extension says the format: .html, .json, .md, .txt, .csv or .xml",
                path.display()
            )),
        }
    }

    pub fn parse(name: &str) -> Result<Format, String> {
        let ext = match name {
            "junit" => "xml",
            name => name,
        };
        Format::of_path(Path::new(&format!("x.{ext}")))
            .map_err(|_| format!("{name:?} isn't a format: html, json, md, txt, csv or xml"))
    }
}

/// A run as it stands, for exporting
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub report: Value,
    pub extras: Extras,
    /// What pepe prints at the end, when the screen has it
    pub text: Option<String>,
}

fn ms(value: f64) -> String {
    crate::ui::format::latency(Duration::from_secs_f64(value.max(0.0) / 1e3))
}

fn count(n: f64) -> String {
    crate::ui::format::count(n.max(0.0).round() as u64)
}

fn span(seconds: f64) -> String {
    crate::ui::format::span(Duration::from_secs_f64(seconds.max(0.0)))
}

/// What the report is of: the saved test, else what it sent
pub fn name_of(report: &Value) -> String {
    if let Some(test) = report["test"].as_str() {
        return test.to_string();
    }
    let target = &report["target"];
    let url = target["url"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| {
            // A ramp's report says its URL in its command; a ping's in its targets
            report["targets"][0]["target"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| {
                    report["command"]
                        .as_str()
                        .and_then(|c| c.split_whitespace().last())
                        .unwrap_or("")
                        .trim_matches('\'')
                        .to_string()
                })
        });
    url.replace("https://", "").replace("http://", "")
}

/// A file name for it, made of its name and now: `checkout-2026-10-18-1430`
pub fn stem(report: &Value) -> String {
    // The host and path of a URL, without its query
    let name = name_of(report);
    let name = name.split('?').next().unwrap_or("").trim_end_matches('/');
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    let name: String = name.chars().take(48).collect();
    let when = std::process::Command::new("date")
        .arg("+%Y-%m-%d-%H%M")
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    match (name.is_empty(), when.is_empty()) {
        (true, _) => format!("pepe-{when}"),
        (false, true) => name,
        (false, false) => format!("{name}-{when}"),
    }
}

/// The report in `format`
pub fn render(format: Format, snap: &Snapshot) -> String {
    match format {
        Format::Html => crate::html::render(&snap.report, &snap.extras),
        Format::Json => serde_json::to_string_pretty(&snap.report).unwrap_or_default() + "\n",
        Format::Markdown => markdown(snap),
        Format::Text => snap.text.clone().unwrap_or_else(|| plain(snap)),
        Format::Csv => csv(snap),
        Format::Junit => junit(snap),
    }
}

/// Write it to `path`; the path written
pub fn save(format: Format, snap: &Snapshot, path: &Path) -> Result<PathBuf, String> {
    if format == Format::Html && snap.report["mode"] == "ping" {
        return Err("a ping has no page yet: its .json, .md, .txt, .csv or .xml".into());
    }
    if is_logs(&snap.report) && !matches!(format, Format::Json | Format::Junit) {
        return Err("a report of nginx's logs comes as .json or .xml".into());
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    }
    std::fs::write(path, render(format, snap))
        .map_err(|e| format!("couldn't write {}: {e}", path.display()))?;
    Ok(path.to_path_buf())
}

/// How the run went, in a word and a mark
fn verdict(snap: &Snapshot) -> (String, &'static str) {
    let crossed: Vec<String> = snap
        .extras
        .checks
        .iter()
        .filter(|c| !c.held)
        .map(|c| c.text.clone())
        .chain(snap.extras.failed.iter().cloned())
        .collect();
    let r = &snap.report;
    let level = r["verdict"]["level"]
        .as_str()
        .unwrap_or(match r["findings"].as_array() {
            Some(f) if f.iter().any(|f| f["level"] == "failing") => "failing",
            Some(f) if f.iter().any(|f| f["level"] == "degraded") => "degraded",
            _ => "healthy",
        });
    let stopped = r["summary"]["interrupted"] == true
        || r["ended"].as_str().is_some_and(|e| e != "completed");
    match (crossed.first(), level, stopped) {
        (Some(first), _, _) => (format!("Failed · {first}"), "❌"),
        (None, "failing", _) => ("Failing".into(), "❌"),
        (None, _, true) => ("Stopped".into(), "⏹️"),
        (None, "degraded", _) => ("Passed, with a warning".into(), "⚠️"),
        _ => ("Passed".into(), "✅"),
    }
}

/// For a pull request or an issue: the verdict, the numbers, what held
/// and what didn't, how it compares, what pepe found, and the command
pub fn markdown(snap: &Snapshot) -> String {
    let r = &snap.report;
    let (word, mark) = verdict(snap);
    let mut out = format!("### {mark} {word} · {}\n\n", name_of(r));
    let s = &r["summary"];
    if s.is_object() {
        let total = s["total_requests"].as_f64().unwrap_or(0.0);
        let failed = s["failed_requests"].as_f64().unwrap_or(0.0);
        let lat = &s["latency"];
        out.push_str("| Requests | Throughput | p50 | p95 | p99 | max | Errors | Duration |\n");
        out.push_str("| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");
        let _ = writeln!(
            out,
            "| {} | {} req/s | {} | {} | {} | {} | {:.2}% | {} |",
            count(total),
            count(s["requests_per_second"].as_f64().unwrap_or(0.0)),
            ms(lat["median_ms"].as_f64().unwrap_or(0.0)),
            ms(lat["p95_ms"].as_f64().unwrap_or(0.0)),
            ms(lat["p99_ms"].as_f64().unwrap_or(0.0)),
            ms(lat["max_ms"].as_f64().unwrap_or(0.0)),
            if total > 0.0 {
                failed * 100.0 / total
            } else {
                0.0
            },
            span(s["duration_ms"].as_f64().unwrap_or(0.0) / 1e3)
        );
        if let Some(failures) = s["failures"].as_array().filter(|f| !f.is_empty()) {
            out.push_str("\n**Failures**\n\n");
            for f in failures.iter().take(5) {
                let _ = write!(
                    out,
                    "- `{}` ×{}",
                    f["cause"].as_str().unwrap_or("?"),
                    count(f["count"].as_f64().unwrap_or(0.0))
                );
                if let Some(body) = f["example_body"].as_str().filter(|b| !b.trim().is_empty()) {
                    let body: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
                    let _ = write!(
                        out,
                        ": `{}`",
                        crate::webhook::layout_cut(&body, 120).replace('`', "'")
                    );
                }
                out.push('\n');
            }
        }
    } else if let Some(steps) = r["steps"].as_array() {
        let _ = writeln!(
            out,
            "Held **{}**{}.\n",
            r["holds_concurrency"]
                .as_u64()
                .map(|c| format!("{c} at a time"))
                .unwrap_or_else(|| "no step".into()),
            r["capacity"]["requests_per_second"]
                .as_f64()
                .map(|c| format!(" · capacity about **{} req/s**", count(c)))
                .unwrap_or_default()
        );
        out.push_str(
            "| Concurrency | req/s | p50 | p99 | Errors |\n| ---: | ---: | ---: | ---: | ---: |\n",
        );
        for st in steps {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {:.2}% |",
                st["concurrency"].as_u64().unwrap_or(0),
                count(st["requests_per_second"].as_f64().unwrap_or(0.0)),
                ms(st["median_ms"].as_f64().unwrap_or(0.0)),
                ms(st["p99_ms"].as_f64().unwrap_or(0.0)),
                st["error_rate_percent"].as_f64().unwrap_or(0.0)
            );
        }
    } else if let Some(targets) = r["targets"].as_array() {
        out.push_str("| Target | Sent | Loss | p50 | p99 |\n| --- | ---: | ---: | ---: | ---: |\n");
        for t in targets {
            let lat = &t["latency_ms"];
            let _ = writeln!(
                out,
                "| `{}` | {} | {:.1}% | {} | {} |",
                t["name"].as_str().or(t["target"].as_str()).unwrap_or("?"),
                count(t["sent"].as_f64().unwrap_or(0.0)),
                t["loss"].as_f64().unwrap_or(0.0) * 100.0,
                ms(lat["p50"].as_f64().unwrap_or(0.0)),
                ms(lat["p99"].as_f64().unwrap_or(0.0))
            );
        }
    }
    if !snap.extras.checks.is_empty() || !snap.extras.failed.is_empty() {
        out.push_str("\n**Thresholds**\n\n");
        for c in &snap.extras.checks {
            let _ = writeln!(
                out,
                "- {} fail if `{}` · {}",
                if c.held { "✅" } else { "❌" },
                c.text,
                c.measured
            );
        }
        for f in &snap.extras.failed {
            let _ = writeln!(out, "- ❌ {f}");
        }
    }
    if let Some((comparison, when)) = &snap.extras.compared {
        let _ = writeln!(
            out,
            "\n**Against the last run** ({when}): {}\n",
            comparison.verdict.headline()
        );
        out.push_str("| | before | now | |\n| --- | ---: | ---: | ---: |\n");
        for c in &comparison.changes {
            let fmt = |v: f64| {
                if c.metric.ends_with("_ms") {
                    ms(v)
                } else if c.metric.contains("per_second") {
                    count(v)
                } else {
                    format!("{v:.2}")
                }
            };
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} |",
                crate::compare::short_name(c.metric),
                fmt(c.before),
                fmt(c.after),
                c.change_percent
                    .map(|p| format!("{}{:.0}%", if p >= 0.0 { "+" } else { "−" }, p.abs()))
                    .unwrap_or_default()
            );
        }
    }
    let findings: Vec<(String, String)> = r["verdict"]["findings"]
        .as_array()
        .or(r["findings"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let text = f["text"].as_str().or(f["title"].as_str())?;
            Some((
                f["level"].as_str().unwrap_or("").to_string(),
                text.to_string(),
            ))
        })
        .collect();
    if !findings.is_empty() {
        out.push_str("\n**What pepe found**\n\n");
        for (level, text) in findings {
            let dot = match level.as_str() {
                "failing" | "bad" => "🔴",
                "degraded" | "warn" => "🟡",
                _ => "🟢",
            };
            let _ = writeln!(out, "- {dot} {text}");
        }
    }
    if let Some(command) = r["command"].as_str() {
        let _ = write!(out, "\n```\n{command}\n```\n");
    }
    let _ = writeln!(out, "\n<sub>pepe {}</sub>", crate::utils::version());
    out
}

/// The summary without its markup, when there's no text report to give
fn plain(snap: &Snapshot) -> String {
    markdown(snap)
        .lines()
        .filter(|l| !l.starts_with("| ---") && !l.starts_with("```") && !l.starts_with("<sub>"))
        .map(|l| {
            l.trim_start_matches("### ")
                .replace("**", "")
                .replace('`', "")
                .trim_matches('|')
                .replace(" | ", "  ")
                .trim()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

/// The run's numbers a row at a time: a second (or a minute) for a run, a
/// step for a ramp, a target for a ping
pub fn csv(snap: &Snapshot) -> String {
    let r = &snap.report;
    let mut out = String::new();
    if let Some(steps) = r["steps"].as_array().filter(|_| r.get("summary").is_none()) {
        out.push_str("concurrency,seconds,requests,failed_requests,requests_per_second,error_rate_percent,median_ms,p99_ms\n");
        for s in steps {
            let _ = writeln!(
                out,
                "{},{},{},{},{:.3},{:.3},{:.3},{:.3}",
                s["concurrency"].as_u64().unwrap_or(0),
                s["seconds"].as_f64().unwrap_or(0.0),
                s["requests"].as_u64().unwrap_or(0),
                s["failed_requests"].as_u64().unwrap_or(0),
                s["requests_per_second"].as_f64().unwrap_or(0.0),
                s["error_rate_percent"].as_f64().unwrap_or(0.0),
                s["median_ms"].as_f64().unwrap_or(0.0),
                s["p99_ms"].as_f64().unwrap_or(0.0)
            );
        }
        return out;
    }
    if let Some(targets) = r["targets"].as_array() {
        out.push_str("target,sent,answered,lost,loss,p50_ms,p99_ms,max_ms\n");
        for t in targets {
            let lat = &t["latency_ms"];
            let name = t["target"].as_str().unwrap_or("").replace('"', "\"\"");
            let _ = writeln!(
                out,
                "\"{name}\",{},{},{},{:.4},{:.3},{:.3},{:.3}",
                t["sent"].as_u64().unwrap_or(0),
                t["answered"].as_u64().unwrap_or(0),
                t["lost"].as_u64().unwrap_or(0),
                t["loss"].as_f64().unwrap_or(0.0),
                lat["p50"].as_f64().unwrap_or(0.0),
                lat["p99"].as_f64().unwrap_or(0.0),
                lat["max"].as_f64().unwrap_or(0.0)
            );
        }
        return out;
    }
    let points: Vec<Point> = if snap.extras.seconds.is_empty() {
        r["timeline"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Point {
                at: p["at_s"].as_f64().unwrap_or(0.0),
                rps: p["requests_per_second"].as_f64().unwrap_or(0.0),
                p50: p["p50_ms"].as_f64().unwrap_or(0.0),
                p99: p["p99_ms"].as_f64().unwrap_or(0.0),
                errors: p["errors_per_second"].as_f64().unwrap_or(0.0),
            })
            .collect()
    } else {
        snap.extras.seconds.clone()
    };
    out.push_str("at_s,requests_per_second,errors_per_second,p50_ms,p99_ms\n");
    for p in points {
        let _ = writeln!(
            out,
            "{:.3},{:.3},{:.3},{:.3},{:.3}",
            p.at, p.rps, p.errors, p.p50, p.p99
        );
    }
    out
}

/// A report of `pepe logs`: its verdict and its limits, no requests sent
pub fn is_logs(report: &Value) -> bool {
    report.get("fail_if").is_some()
        && report.get("summary").is_none()
        && report.get("steps").is_none()
        && report.get("targets").is_none()
}

/// A test of the JUnit suite
struct Case {
    class: &'static str,
    name: String,
    seconds: f64,
    /// Why it failed: its kind, a line, and the whole of it
    failure: Option<(&'static str, String, String)>,
    /// What was measured, when it held
    out: Option<String>,
}

impl Case {
    fn new(class: &'static str, name: impl Into<String>) -> Self {
        Self {
            class,
            name: name.into(),
            seconds: 0.0,
            failure: None,
            out: None,
        }
    }
}

/// Text as XML takes it, in an attribute or between tags: the five marks
/// escaped, and the characters XML 1.0 has no place for left out
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

/// Each `--fail-if`: those the run was held against when there are, else
/// the report's own (`pepe logs` keeps them in it)
fn fail_ifs(snap: &Snapshot, class: &'static str) -> Vec<Case> {
    let checks: Vec<(String, bool, String)> = if snap.extras.checks.is_empty() {
        snap.report["fail_if"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| {
                Some((
                    c["condition"].as_str()?.to_string(),
                    c["held"].as_bool().unwrap_or(false),
                    c["measured"].as_str().unwrap_or("").to_string(),
                ))
            })
            .collect()
    } else {
        snap.extras
            .checks
            .iter()
            .map(|c| (c.text.clone(), c.held, c.measured.clone()))
            .collect()
    };
    checks
        .into_iter()
        .map(|(text, held, measured)| {
            let mut case = Case::new(class, format!("fail if {text}"));
            if held {
                case.out = Some(measured).filter(|m| !m.is_empty());
            } else {
                let message = match measured.is_empty() {
                    true => format!("crossed {text}"),
                    false => measured,
                };
                let whole = format!("--fail-if '{text}': {message}");
                case.failure = Some(("fail-if", message, whole));
            }
            case
        })
        .collect()
}

/// The run itself: failed when nothing answered. Of `sent` requests,
/// `reached` had a response, of any status; `said` is how it went.
fn answered(class: &'static str, sent: u64, reached: u64, seconds: f64, said: String) -> Case {
    let mut case = Case::new(class, "answered");
    case.seconds = seconds;
    if reached == 0 {
        let message = match sent {
            0 => "nothing was sent".to_string(),
            1 => "nothing answered: the one request got no response".to_string(),
            n => format!(
                "nothing answered: {} requests, none got a response",
                count(n as f64)
            ),
        };
        case.failure = Some(("answered", message.clone(), message));
    } else {
        case.out = Some(said);
    }
    case
}

/// A ping's tests: a target answered, and each `--slo` limit held
fn ping_cases(r: &Value, targets: &[Value], seconds: f64) -> Vec<Case> {
    let mut cases = Vec::new();
    for t in targets {
        let name = t["name"]
            .as_str()
            .or(t["target"].as_str())
            .unwrap_or("?")
            .to_string();
        let sent = t["sent"].as_u64().unwrap_or(0);
        let lat = &t["latency_ms"];
        let mut case = answered(
            "pepe.ping",
            sent,
            t["answered"].as_u64().unwrap_or(0),
            seconds,
            format!(
                "{} pings, {:.1}% lost, p50 {}, p99 {}",
                count(sent as f64),
                t["loss"].as_f64().unwrap_or(0.0) * 100.0,
                ms(lat["p50"].as_f64().unwrap_or(0.0)),
                ms(lat["p99"].as_f64().unwrap_or(0.0))
            ),
        );
        case.name = format!("{name} answered");
        cases.push(case);
        for (key, limit) in r["slo"].as_object().into_iter().flatten() {
            let limit = limit.as_f64().unwrap_or(0.0);
            let mut case = Case::new("pepe.ping", format!("{name} slo {key} under {}", ms(limit)));
            match t["slo"]["worst_ms"][key.as_str()].as_f64() {
                Some(worst) => {
                    let message = format!("{key} was {}, over {}", ms(worst), ms(limit));
                    let whole = format!(
                        "--slo {key}={}: the worst {key} was {}; the target broke its limits {} times",
                        ms(limit),
                        ms(worst),
                        count(t["slo"]["violations"].as_f64().unwrap_or(0.0))
                    );
                    case.failure = Some(("slo", message, whole));
                }
                None => case.out = Some(format!("{key} stayed under {}", ms(limit))),
            }
            cases.push(case);
        }
    }
    cases
}

/// A ramp's tests: it answered, and the `--until` that stopped it
fn ramp_cases(r: &Value, steps: &[Value], seconds: f64) -> Vec<Case> {
    let sent: u64 = steps
        .iter()
        .map(|s| s["requests"].as_u64().unwrap_or(0))
        .sum();
    let lost: u64 = steps
        .iter()
        .map(|s| s["timeouts"].as_u64().unwrap_or(0) + s["connection_errors"].as_u64().unwrap_or(0))
        .sum();
    let mut cases = vec![answered(
        "pepe.ramp",
        sent,
        sent.saturating_sub(lost),
        seconds,
        format!(
            "{} requests over {} steps, held {}",
            count(sent as f64),
            steps.len(),
            r["holds_concurrency"]
                .as_u64()
                .map(|c| format!("{c} at a time"))
                .unwrap_or_else(|| "no step".into())
        ),
    )];
    if let Some(condition) = r["ended"]
        .as_str()
        .and_then(|e| e.strip_prefix("stopped: "))
    {
        // Reaching its condition is what a ramp is for: it passes, and
        // says where
        let mut case = Case::new("pepe.ramp", format!("until {condition}"));
        case.out = Some(format!(
            "stopped the ramp at concurrency {}",
            steps
                .last()
                .and_then(|s| s["concurrency"].as_u64())
                .unwrap_or(0)
        ));
        cases.push(case);
    }
    cases
}

/// For CI: the report as a JUnit XML suite, so thresholds show as test
/// results. A test for the run itself, failed when nothing answered;
/// one for each `--fail-if`, failed when crossed, with what was measured;
/// a ping's `--slo` limits, target by target; the `--until` that stopped a
/// ramp; the `--fail-if` limits of nginx's logs. The same report gives
/// the same file, byte for byte: no clock, no host.
pub fn junit(snap: &Snapshot) -> String {
    let r = &snap.report;
    let mut cases = Vec::new();
    let seconds;
    if is_logs(r) {
        seconds = 0.0;
        let mut read = Case::new("pepe.logs", "read");
        read.out = r["verdict"]["level"]
            .as_str()
            .map(|l| format!("the verdict: {l}"));
        cases.push(read);
        cases.extend(fail_ifs(snap, "pepe.logs"));
    } else if let Some(targets) = r["targets"].as_array() {
        seconds = r["elapsed_s"].as_f64().unwrap_or(0.0);
        cases = ping_cases(r, targets, seconds);
    } else if let Some(steps) = r["steps"].as_array().filter(|_| r.get("summary").is_none()) {
        seconds = r["seconds"].as_f64().unwrap_or(0.0);
        cases = ramp_cases(r, steps, seconds);
        cases.extend(fail_ifs(snap, "pepe.ramp"));
    } else {
        let s = &r["summary"];
        seconds = s["duration_ms"].as_f64().unwrap_or(0.0) / 1e3;
        let sent = s["total_requests"].as_u64().unwrap_or(0);
        // A response of any status is an answer; a timeout or a
        // connection that failed isn't
        let reached = sent.saturating_sub(
            s["timeout_errors"].as_u64().unwrap_or(0)
                + s["connection_errors"].as_u64().unwrap_or(0),
        );
        let lat = &s["latency"];
        let mut case = answered(
            "pepe.run",
            sent,
            reached,
            seconds,
            format!(
                "{} requests, {} req/s, p50 {}, p99 {}, {} failed",
                count(sent as f64),
                count(s["requests_per_second"].as_f64().unwrap_or(0.0)),
                ms(lat["median_ms"].as_f64().unwrap_or(0.0)),
                ms(lat["p99_ms"].as_f64().unwrap_or(0.0)),
                count(s["failed_requests"].as_f64().unwrap_or(0.0))
            ),
        );
        // What else failed the run, as whoever ran it says
        if !snap.extras.failed.is_empty() {
            let more = snap.extras.failed.join("; ");
            case.failure = Some(match case.failure.take() {
                Some((kind, message, whole)) => (
                    kind,
                    format!("{message}; {more}"),
                    format!("{whole}; {more}"),
                ),
                None => ("run", more.clone(), more),
            });
            case.out = None;
        }
        cases.push(case);
        cases.extend(fail_ifs(snap, "pepe.run"));
    }
    let failures = cases.iter().filter(|c| c.failure.is_some()).count();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<testsuites name=\"pepe\" tests=\"{}\" failures=\"{failures}\" errors=\"0\" time=\"{seconds:.3}\">",
        cases.len()
    );
    let _ = writeln!(
        out,
        "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{failures}\" errors=\"0\" skipped=\"0\" time=\"{seconds:.3}\">",
        xml(&Some(name_of(r))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| cases.first().map_or("pepe", |c| c.class).replace('.', " "))),
        cases.len()
    );
    for case in &cases {
        let _ = write!(
            out,
            "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.3}\"",
            case.class,
            xml(&case.name),
            case.seconds
        );
        if case.failure.is_none() && case.out.is_none() {
            out.push_str("/>\n");
            continue;
        }
        out.push_str(">\n");
        if let Some((kind, message, whole)) = &case.failure {
            let _ = writeln!(
                out,
                "      <failure message=\"{}\" type=\"{kind}\">{}</failure>",
                xml(message),
                xml(whole)
            );
        }
        if let Some(said) = &case.out {
            let _ = writeln!(out, "      <system-out>{}</system-out>", xml(said));
        }
        out.push_str("    </testcase>\n");
    }
    out.push_str("  </testsuite>\n</testsuites>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snap() -> Snapshot {
        Snapshot {
            report: json!({
                "test": "checkout", "command": "pepe --load checkout",
                "target": {"mode": "run", "method": "GET", "url": "https://a.io/x", "concurrency": 8},
                "summary": {"total_requests": 1000, "failed_requests": 10, "requests_per_second": 250.0, "duration_ms": 4000.0,
                    "latency": {"median_ms": 12.0, "p95_ms": 40.0, "p99_ms": 80.0, "max_ms": 200.0},
                    "failures": [{"cause": "HTTP 503", "count": 10, "example_body": "no `upstream`"}]},
                "verdict": {"level": "degraded", "findings": [{"level": "degraded", "text": "1% of requests failed"}]}
            }),
            extras: Extras {
                checks: vec![crate::webhook::Check {
                    text: "p99 > 50ms".into(),
                    held: false,
                    measured: "p99 was 80ms".into(),
                }],
                seconds: vec![Point {
                    at: 1.0,
                    rps: 250.0,
                    p50: 12.0,
                    p99: 80.0,
                    errors: 2.5,
                }],
                ..Extras::default()
            },
            text: None,
        }
    }

    #[test]
    fn formats_are_told_by_their_extension() {
        assert_eq!(Format::of_path(Path::new("r.HTML")), Ok(Format::Html));
        assert_eq!(
            Format::of_path(Path::new("x/summary.md")),
            Ok(Format::Markdown)
        );
        assert_eq!(Format::parse("csv"), Ok(Format::Csv));
        assert!(Format::of_path(Path::new("r.pdf"))
            .unwrap_err()
            .contains(".html, .json"));
    }

    #[test]
    fn the_summary_is_ready_to_paste() {
        let md = markdown(&snap());
        assert!(
            md.starts_with("### ❌ Failed · p99 > 50ms · checkout"),
            "{md}"
        );
        assert!(md.contains("| 1,000 | 250 req/s | 12.00ms |"), "{md}");
        assert!(
            md.contains("- ❌ fail if `p99 > 50ms` · p99 was 80ms"),
            "{md}"
        );
        assert!(
            md.contains("`HTTP 503` ×10: `no 'upstream'`"),
            "backticks in a body can't break the code: {md}"
        );
        assert!(md.contains("- 🟡 1% of requests failed"));
        assert!(md.contains("```\npepe --load checkout\n```"));
        let text = render(Format::Text, &snap());
        assert!(
            !text.contains("**") && !text.contains("| ---") && text.contains("Failed"),
            "{text}"
        );
    }

    #[test]
    fn numbers_go_a_row_at_a_time() {
        let csv = csv(&snap());
        assert_eq!(
            csv,
            "at_s,requests_per_second,errors_per_second,p50_ms,p99_ms\n1.000,250.000,2.500,12.000,80.000\n"
        );
        assert!(stem(&snap().report).starts_with("checkout-"));
        let url = serde_json::json!({"target": {"url": "http://127.0.0.1:8089/slow?ms=2"}});
        assert!(
            stem(&url).starts_with("127.0.0.1-8089-slow-"),
            "{}",
            stem(&url)
        );
    }

    #[test]
    fn thresholds_are_tests_for_ci() {
        assert_eq!(Format::of_path(Path::new("r.xml")), Ok(Format::Junit));
        assert_eq!(Format::parse("junit"), Ok(Format::Junit));
        let mut snap = snap();
        snap.extras.checks.push(crate::webhook::Check {
            text: "errors > 5%".into(),
            held: true,
            measured: "errors were 1.0%".into(),
        });
        let xml = junit(&snap);
        assert_eq!(xml, junit(&snap), "the same report, the same file");
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"pepe\" tests=\"3\" failures=\"1\" errors=\"0\" time=\"4.000\">\n"), "{xml}");
        assert!(xml.contains("<testsuite name=\"checkout\" tests=\"3\" failures=\"1\""));
        assert!(xml.contains("<testcase classname=\"pepe.run\" name=\"answered\" time=\"4.000\">\n      <system-out>1,000 requests, 250 req/s, p50 12.00ms, p99 80.00ms, 10 failed</system-out>"), "{xml}");
        assert!(
            xml.contains("<testcase classname=\"pepe.run\" name=\"fail if p99 &gt; 50ms\" time=\"0.000\">\n      <failure message=\"p99 was 80ms\" type=\"fail-if\">--fail-if &apos;p99 &gt; 50ms&apos;: p99 was 80ms</failure>"),
            "{xml}"
        );
        assert!(xml.contains("name=\"fail if errors &gt; 5%\" time=\"0.000\">\n      <system-out>errors were 1.0%</system-out>"));
        assert!(xml.ends_with("  </testsuite>\n</testsuites>\n"));
        // Nothing answered is a failure of the run itself
        let mut down = snap.clone();
        down.extras.checks.clear();
        down.report["summary"]["timeout_errors"] = json!(400);
        down.report["summary"]["connection_errors"] = json!(600);
        let xml = junit(&down);
        assert!(xml.contains("<failure message=\"nothing answered: 1,000 requests, none got a response\" type=\"answered\">"), "{xml}");
        assert!(xml.contains("tests=\"1\" failures=\"1\""));
    }

    #[test]
    fn a_ping_tests_its_limits_target_by_target() {
        let snap = Snapshot {
            report: json!({
                "mode": "ping", "elapsed_s": 10.0, "slo": {"total": 500.0, "ttfb": 200.0},
                "targets": [
                    {"target": "https://a.io/<x>", "sent": 10, "answered": 10, "loss": 0.0,
                     "latency_ms": {"p50": 120.0, "p99": 640.0},
                     "slo": {"pass": false, "violations": 2, "worst_ms": {"total": 640.0}}},
                    {"target": "https://b.io/", "sent": 10, "answered": 0, "loss": 1.0,
                     "latency_ms": {}, "slo": {"pass": true, "violations": 0, "worst_ms": {}}}
                ]
            }),
            ..Snapshot::default()
        };
        let xml = junit(&snap);
        assert!(xml.contains("tests=\"6\" failures=\"2\""), "{xml}");
        assert!(xml.contains("name=\"https://a.io/&lt;x&gt; slo total under 500.0ms\" time=\"0.000\">\n      <failure message=\"total was 640.0ms, over 500.0ms\" type=\"slo\">"), "{xml}");
        assert!(xml.contains("name=\"https://a.io/&lt;x&gt; slo ttfb under 200.0ms\" time=\"0.000\">\n      <system-out>ttfb stayed under 200.0ms</system-out>"), "{xml}");
        assert!(xml.contains("name=\"https://b.io/ answered\" time=\"10.000\">\n      <failure message=\"nothing answered: 10 requests, none got a response\""), "{xml}");
    }

    #[test]
    fn a_ramp_and_the_logs_have_their_tests_too() {
        let ramp = Snapshot {
            report: json!({
                "ended": "stopped: p99 > 500ms", "seconds": 20.0, "holds_concurrency": 40,
                "steps": [
                    {"concurrency": 20, "requests": 100, "timeouts": 0, "connection_errors": 0},
                    {"concurrency": 40, "requests": 90, "timeouts": 1, "connection_errors": 0}
                ]
            }),
            ..Snapshot::default()
        };
        let xml = junit(&ramp);
        assert!(xml.contains("<testcase classname=\"pepe.ramp\" name=\"until p99 &gt; 500ms\" time=\"0.000\">\n      <system-out>stopped the ramp at concurrency 40</system-out>"), "{xml}");
        assert!(xml.contains("failures=\"0\""), "{xml}");
        let logs = Snapshot {
            report: json!({
                "verdict": {"level": "failing", "findings": []},
                "fail_if": [{"condition": "5xx > 2%", "held": false, "measured": "5xx were 7.1% \u{1}"}]
            }),
            ..Snapshot::default()
        };
        let xml = junit(&logs);
        assert!(xml.contains("<testsuite name=\"pepe logs\""), "{xml}");
        assert!(xml.contains("<testcase classname=\"pepe.logs\" name=\"fail if 5xx &gt; 2%\" time=\"0.000\">\n      <failure message=\"5xx were 7.1% \" type=\"fail-if\">"), "no control characters: {xml}");
        assert!(
            save(Format::Markdown, &logs, Path::new("/nonexistent/x.md"))
                .unwrap_err()
                .contains(".json or .xml")
        );
    }
}
