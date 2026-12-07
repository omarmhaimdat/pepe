use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::metrics::{Histogram, Metrics, Phase, Slowest};
use crate::timeline::{Sample, Timeline};

#[derive(Serialize, Clone)]
pub struct JsonReport {
    /// The shape of this report; fields are added within a version and
    /// never renamed (see `pepe schema`)
    pub schema_version: u32,
    /// What was tested and with what load, so two reports can be told
    /// apart before their numbers are held against each other
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    pub summary: JsonSummary,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generator: Option<Generator>,
    /// One point per minute over the whole run; empty for runs under a
    /// minute, and left out then
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub timeline: Vec<TimelinePoint>,
    /// Present when the report was written by `--snapshot`, which writes
    /// it every minute while the run goes and once more when it ends
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Snapshot>,
    /// What the dashboard would have said: the level and its findings
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<VerdictJson>,
    /// The saved test this run is of (`.pepe/tests/NAME.toml`), when it is one
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<String>,
    /// The pepe command that reproduces the run, secrets in headers masked
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// `--otlp`: where the server's time went, from the service's spans
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spans: Option<crate::otlp::SpansJson>,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct VerdictJson {
    /// healthy, degraded or failing
    pub level: String,
    pub findings: Vec<FindingJson>,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct FindingJson {
    pub level: String,
    pub text: String,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Target {
    /// run, ramp, api, flow or replay
    pub mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// The URL, or the spec, flow file or log the requests came from
    pub url: String,
    pub concurrency: u32,
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub struct TimelinePoint {
    /// Seconds since the run started, at the end of the minute
    pub at_s: f64,
    pub requests_per_second: f64,
    /// Non-2xx responses and failed requests per second
    pub errors_per_second: f64,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p99_ms: f64,
}

impl From<&Sample> for TimelinePoint {
    fn from(s: &Sample) -> Self {
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        Self {
            at_s: round(s.at),
            requests_per_second: round(s.rps),
            errors_per_second: round(s.errors),
            p50_ms: round(s.p50_ms),
            p90_ms: round(s.p90_ms),
            p99_ms: round(s.p99_ms),
        }
    }
}

#[derive(Serialize, Clone, Copy, PartialEq, Debug)]
pub struct Snapshot {
    /// When it was written, in seconds since the Unix epoch
    pub unix_time: u64,
    /// The run was still going; false in the last one
    pub running: bool,
}

/// pepe's own load during the run: whether pepe, rather than the target,
/// was the limit
#[derive(Serialize, Clone, Copy)]
pub struct Generator {
    /// Threads that were sending (`--threads`)
    pub threads: usize,
    /// The busiest second of the busiest sending thread, in percent of a
    /// core. Near 100, the numbers are pepe's limit; `--threads` adds more.
    /// Absent where the platform can't measure it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub peak_busy_percent: Option<u8>,
    /// `--warmup`: how long was sent before measuring, and how many
    /// requests that was; they are in no other number of the report
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warmup_s: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warmup_requests: Option<u64>,
    /// `--rate`: the requests per second asked for
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_per_second: Option<f64>,
    /// Starts the rate called for that never happened, because every unit
    /// of concurrency was in flight for more than a second at a time
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_missed: Option<u64>,
}

#[derive(Serialize, Clone)]
pub struct JsonSummary {
    pub total_requests: u64,
    /// 2xx responses
    pub successful_requests: u64,
    /// Every request that did not get a 2xx response
    pub failed_requests: u64,
    /// Responses with a non-2xx status
    pub http_errors: u64,
    pub timeout_errors: u64,
    /// Requests that failed without a response (connect, TLS, ...)
    pub connection_errors: u64,
    /// True when the run was stopped early (Ctrl-C)
    pub interrupted: bool,
    pub duration_ms: f64,
    pub requests_per_second: f64,
    pub data_transfer_bytes: u64,
    pub latency: LatencyStats,
    pub status_codes: BTreeMap<u16, u64>,
    /// What the target's `Server-Timing` headers said; left out when it
    /// sent none
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_timing: Option<ServerTimingStats>,
    /// The slowest responses, slowest first, with the request ids their
    /// backend gave them (from `X-Request-Id`, `traceparent`, `CF-Ray`,
    /// … or `--trace-header`); left out when nothing was tracked
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slowest_requests: Vec<SlowRequest>,
    /// What changed during the run, as it was noticed; left out when nothing did
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub anomalies: Vec<AnomalyNote>,
    /// Failed requests by cause, most frequent first, each with the first
    /// response body seen for it; left out when nothing failed
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<FailureCause>,
    /// `--rate`: how far the requests kept to the schedule. `latency` is
    /// timed from when each request went out; a request that couldn't go
    /// out on its slot, every unit of concurrency being busy, kept a user
    /// waiting for longer, which `response_time_ms` counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Schedule>,
    /// `--sse`: streaming / Server-Sent Events timing and throughput
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streaming: Option<crate::sse::StreamingReport>,
}

#[derive(Serialize, Clone)]
pub struct Schedule {
    /// Requests sent on the schedule
    pub paced_requests: u64,
    /// Those that started a millisecond or more after their slot
    pub late_requests: u64,
    pub late_percent: f64,
    /// How long after their slot the requests started
    pub wait_ms: Spread,
    /// Each request's latency counted from its slot: what a user arriving
    /// on schedule saw
    pub response_time_ms: Spread,
}

#[derive(Serialize, Clone)]
pub struct Spread {
    pub median: f64,
    pub p90: f64,
    pub p99: f64,
    pub max: f64,
}

#[derive(Serialize, Clone)]
pub struct ServerTimingStats {
    /// Responses that carried the header
    pub responses: u64,
    /// The server's own time per response: its `dur`s added up
    pub total: TimingStats,
    /// Each named entry, in the order first seen
    pub segments: BTreeMap<String, TimingStats>,
}

#[derive(Serialize, Clone)]
pub struct TimingStats {
    /// Entries seen, with or without a duration
    pub count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub median_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p90_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p99_ms: Option<f64>,
}

impl TimingStats {
    fn of(count: u64, durations: &Histogram) -> Self {
        let q =
            |q| (durations.count() > 0).then(|| ms(Duration::from_micros(durations.percentile(q))));
        Self {
            count,
            median_ms: q(50.0),
            p90_ms: q(90.0),
            p99_ms: q(99.0),
        }
    }
}

#[derive(Serialize, Clone)]
pub struct SlowRequest {
    /// Seconds since the run started, when it finished
    pub at_s: f64,
    pub latency_ms: f64,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// The response header the id came from
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_header: Option<String>,
    /// `--otlp`: the trace id it was sent with, to look it up in a tracing
    /// backend
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    /// `--otlp`: the server's time for it, from its spans
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_ms: Option<f64>,
    /// `--otlp`: what the server's time went on, most first: each
    /// operation's own time, less what it called
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spent: Vec<SpentJson>,
}

#[derive(Serialize, Clone)]
pub struct SpentJson {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    pub ms: f64,
}

#[derive(Serialize, Clone)]
pub struct AnomalyNote {
    /// Seconds since the run started
    pub at_s: f64,
    pub kind: &'static str,
    pub text: String,
}

#[derive(Serialize, Clone)]
pub struct FailureCause {
    pub cause: String,
    pub count: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example_body: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct LatencyStats {
    pub min_ms: f64,
    pub max_ms: f64,
    pub avg_ms: f64,
    pub std_dev_ms: f64,
    pub median_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    /// Where the time went: opening connections, waiting for the headers,
    /// and reading the body
    pub phases: Phases,
    /// The latency at each of `QUANTILES`, for `pepe compare` to tell
    /// how far a percentile can wander in a run of this size
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub quantiles_ms: Vec<Quantile>,
    /// `--histogram`: every bucket, `[microseconds, count]`, so that
    /// reports from several machines add up exactly (`pepe serve`'s
    /// workers); the smallest and largest exactly, first and last
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub histogram_us: Vec<[u64; 2]>,
}

/// `--histogram`: reports keep their latency histogram whole
pub static KEEP_HISTOGRAM: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// A point of the latency's distribution: `q` percent of the requests
/// took `ms` or less
#[derive(Serialize, Clone, Copy)]
pub struct Quantile {
    pub q: f64,
    pub ms: f64,
}

/// Where the distribution is kept: finer where the tail is
pub const QUANTILES: [f64; 17] = [
    1.0, 5.0, 10.0, 25.0, 40.0, 50.0, 60.0, 75.0, 80.0, 90.0, 95.0, 97.0, 98.0, 99.0, 99.5, 99.8,
    99.9,
];

#[derive(Serialize, Clone)]
pub struct Phases {
    /// Opening a connection, TCP and TLS together; one entry per connection
    /// opened, so a keep-alive run has few. Absent when nothing measured it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connect: Option<PhaseStats>,
    /// From sending the request to the response headers
    pub first_byte: PhaseStats,
    /// From the headers to the end of the body
    pub download: PhaseStats,
    /// The DNS probe, sampled once a second
    pub dns_lookup_avg_ms: f64,
}

#[derive(Serialize, Clone)]
pub struct PhaseStats {
    pub count: u64,
    pub median_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
}

impl PhaseStats {
    fn of(hist: &crate::metrics::Histogram) -> Self {
        let ms = |us: u64| (us as f64) / 1000.0;
        Self {
            count: hist.count(),
            median_ms: ms(hist.percentile(50.0)),
            p99_ms: ms(hist.percentile(99.0)),
            max_ms: ms(hist.percentile(100.0)),
        }
    }
}

fn server_timing_stats(metrics: &Metrics) -> Option<ServerTimingStats> {
    let timing = metrics.server_timing();
    if timing.is_empty() {
        return None;
    }
    Some(ServerTimingStats {
        responses: timing.responses(),
        total: TimingStats::of(timing.total().count(), timing.total()),
        segments: timing
            .segments()
            .iter()
            .map(|s| (s.name.to_string(), TimingStats::of(s.count, &s.durations)))
            .collect(),
    })
}

fn ms(d: Duration) -> f64 {
    // Microsecond precision is plenty and keeps the output readable
    (d.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

impl JsonReport {
    /// What was tested: the URL for a run, else what the requests came from
    pub fn with_target(
        mut self,
        mode: &'static str,
        method: Option<&str>,
        url: &str,
        concurrency: u32,
    ) -> Self {
        self.target = Some(Target {
            mode,
            method: method.map(str::to_string),
            url: url.to_string(),
            concurrency,
        });
        self
    }

    /// `rate`: the `--rate` asked for and the starts it missed
    pub fn with_generator(
        mut self,
        threads: usize,
        peak_busy_percent: Option<u8>,
        rate: Option<(f64, u64)>,
    ) -> Self {
        self.generator = Some(Generator {
            threads,
            peak_busy_percent,
            warmup_s: None,
            warmup_requests: None,
            rate_per_second: rate.map(|(r, _)| r),
            rate_missed: rate.map(|(_, missed)| missed),
        });
        self
    }

    /// The warm-up that came before the measured run; after `with_generator`
    pub fn with_warmup(mut self, warmup: Option<Duration>, requests: u64) -> Self {
        if let (Some(generator), Some(warmup)) = (&mut self.generator, warmup) {
            generator.warmup_s = Some(warmup.as_secs_f64());
            generator.warmup_requests = Some(requests);
        }
        self
    }

    /// The verdict, as the dashboard would have said it
    pub fn with_verdict(mut self, verdict: &crate::insights::Verdict) -> Self {
        self.verdict = Some(VerdictJson {
            level: verdict.level.headline().to_lowercase(),
            findings: verdict
                .notes
                .iter()
                .map(|n| FindingJson {
                    level: n.level.headline().to_lowercase(),
                    text: n.text.clone(),
                })
                .collect(),
        });
        self
    }

    /// What the watch noticed during the run
    pub fn with_anomalies(mut self, anomalies: &[crate::insights::Anomaly]) -> Self {
        self.summary.anomalies = anomalies
            .iter()
            .map(|a| AnomalyNote {
                at_s: (a.at.as_secs_f64() * 1000.0).round() / 1000.0,
                kind: a.kind.name(),
                text: a.text.clone(),
            })
            .collect();
        self
    }

    /// How long the run's connections took to open
    pub fn with_connects(mut self, connects: &crate::request::ConnectTimes) -> Self {
        let hist = connects.histogram();
        if hist.count() > 0 {
            self.summary.latency.phases.connect = Some(PhaseStats::of(&hist));
        }
        self
    }

    /// The minute-by-minute series of a run
    pub fn with_timeline(mut self, timeline: &Timeline) -> Self {
        self.timeline = timeline.minutes().iter().map(TimelinePoint::from).collect();
        self
    }

    /// The run's test and the command that reproduces it, so a recorded
    /// run can be run again from the report alone
    pub fn with_test(mut self, cli: &crate::Cli) -> Self {
        self.test = crate::store::test_of(cli);
        self.command = Some(cli.command_line_masked());
        self
    }

    /// Mark the report as a snapshot of a run, still going or just over
    pub fn with_snapshot(mut self, running: bool) -> Self {
        self.snapshot = Some(Snapshot {
            unix_time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            running,
        });
        self
    }

    /// Write the report to `path`, whole or not at all: it goes to a file
    /// next to it first and is renamed into place, so a reader never sees
    /// half a report and a crash mid-write leaves the previous one
    pub fn write_to(&self, path: &Path) -> std::io::Result<()> {
        let json = self.to_json()?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)
    }

    /// `--otlp`: the spans' breakdown, the slowest requests' own, and what
    /// the verdict says of them. After `with_slowest` and `with_verdict`.
    pub fn with_spans(mut self, spans: &crate::otlp::Breakdown) -> Self {
        let run = spans.run;
        for slow in &mut self.summary.slowest_requests {
            let Some(trace) = slow.trace_id.as_deref().and_then(|id| {
                let (high, low) = id.split_at(16);
                (u64::from_str_radix(high, 16).ok() == Some(run))
                    .then(|| u64::from_str_radix(low, 16).ok())
                    .flatten()
            }) else {
                continue;
            };
            let Some(time) = spans.kept.get(&trace) else {
                continue;
            };
            slow.server_ms = Some(time.server_ns as f64 / 1e6);
            slow.spent = time
                .spent
                .iter()
                .take(3)
                .map(|(op, ns)| SpentJson {
                    name: op.name.to_string(),
                    service: op.service.as_deref().map(str::to_string),
                    ms: (*ns as f64 / 1e4).round() / 100.0,
                })
                .collect();
        }
        let median = Duration::from_secs_f64(self.summary.latency.median_ms / 1000.0);
        if let Some(verdict) = &mut self.verdict {
            verdict
                .findings
                .extend(spans.notes(median).into_iter().map(|n| FindingJson {
                    level: n.level.headline().to_lowercase(),
                    text: n.text,
                }));
        }
        self.spans = Some(spans.json());
        self
    }

    /// The traces of the slowest requests, to be broken down one by one
    pub fn slowest_traces(slowest: &Slowest) -> Vec<u64> {
        slowest.entries().iter().filter_map(|e| e.trace).collect()
    }

    /// The slowest responses and their request ids
    pub fn with_slowest(mut self, slowest: &Slowest) -> Self {
        self.summary.slowest_requests = slowest
            .entries()
            .iter()
            .map(|e| SlowRequest {
                at_s: (e.at.as_secs_f64() * 1000.0).round() / 1000.0,
                latency_ms: ms(e.latency),
                status: e.status,
                request_id: e.request_id.as_ref().map(|(_, id)| id.to_string()),
                id_header: e.request_id.as_ref().map(|(name, _)| name.to_string()),
                trace_id: e
                    .trace
                    .zip(crate::trace::propagating())
                    .map(|(trace, run)| crate::trace::trace_id_hex(run, trace)),
                server_ms: None,
                spent: Vec::new(),
            })
            .collect();
        self
    }

    pub fn generate(metrics: &Metrics, elapsed: Duration, interrupted: bool) -> Self {
        Self {
            schema_version: 1,
            verdict: None,
            target: None,
            generator: None,
            timeline: Vec::new(),
            snapshot: None,
            test: None,
            command: None,
            spans: None,
            summary: JsonSummary {
                total_requests: metrics.total,
                successful_requests: metrics.success,
                failed_requests: metrics.total - metrics.success,
                http_errors: metrics.failed,
                timeout_errors: metrics.timeouts,
                connection_errors: metrics.errors,
                interrupted,
                duration_ms: ms(elapsed),
                requests_per_second: metrics.rps(elapsed),
                data_transfer_bytes: metrics.bytes,
                latency: LatencyStats {
                    min_ms: ms(metrics.min()),
                    max_ms: ms(metrics.max()),
                    avg_ms: ms(metrics.mean()),
                    std_dev_ms: ms(metrics.std_dev()),
                    median_ms: ms(metrics.percentile(50.0)),
                    p90_ms: ms(metrics.percentile(90.0)),
                    p95_ms: ms(metrics.percentile(95.0)),
                    p99_ms: ms(metrics.percentile(99.0)),
                    phases: Phases {
                        connect: None,
                        first_byte: PhaseStats::of(metrics.phase(Phase::FirstByte)),
                        download: PhaseStats::of(metrics.phase(Phase::Download)),
                        dns_lookup_avg_ms: ms(metrics.avg_dns_lookup()),
                    },
                    quantiles_ms: QUANTILES
                        .iter()
                        .map(|&q| Quantile {
                            q,
                            ms: ms(metrics.percentile(q)),
                        })
                        .collect(),
                    histogram_us: match KEEP_HISTOGRAM.load(std::sync::atomic::Ordering::Relaxed) {
                        true => {
                            let hist = metrics.latency();
                            let (min, max) = hist.extremes();
                            let mut out: Vec<[u64; 2]> =
                                hist.buckets().map(|(v, n)| [v, n]).collect();
                            // The ends exactly, not their buckets' middles,
                            // as entries of no count
                            if hist.count() > 0 {
                                out.insert(0, [min, 0]);
                                out.push([max, 0]);
                            }
                            out
                        }
                        false => Vec::new(),
                    },
                },
                // Sorted, so output is stable between runs
                status_codes: metrics.status_codes.iter().map(|(k, v)| (*k, *v)).collect(),
                server_timing: server_timing_stats(metrics),
                streaming: metrics.sse.report(elapsed.as_secs_f64()),
                schedule: (metrics.paced > 0).then(|| {
                    let spread = |at: &dyn Fn(f64) -> Duration| Spread {
                        median: ms(at(50.0)),
                        p90: ms(at(90.0)),
                        p99: ms(at(99.0)),
                        max: ms(at(100.0)),
                    };
                    Schedule {
                        paced_requests: metrics.paced,
                        late_requests: metrics.late,
                        late_percent: (metrics.late as f64 / metrics.paced as f64 * 1000.0).round()
                            / 10.0,
                        wait_ms: spread(&|q| metrics.waited(q)),
                        response_time_ms: spread(&|q| metrics.response_time(q)),
                    }
                }),
                slowest_requests: Vec::new(),
                anomalies: Vec::new(),
                failures: metrics
                    .failures()
                    .top()
                    .into_iter()
                    .map(|(cause, c)| FailureCause {
                        cause: cause.to_string(),
                        count: c.count,
                        example_body: c.example.as_deref().map(str::to_string),
                    })
                    .collect(),
            },
        }
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::response::{ErrorKind, ResponseStats};

    #[test]
    fn snapshots_carry_the_minutes_and_land_whole() {
        let mut timeline = Timeline::default();
        for second in 0..130u64 {
            timeline.record(&ResponseStats {
                duration: Duration::from_millis(20),
                status_code: reqwest::StatusCode::from_u16(200).ok(),
                ..Default::default()
            });
            timeline.advance(Duration::from_secs(second + 1));
        }
        let report = JsonReport::generate(&Metrics::default(), Duration::from_secs(130), false)
            .with_timeline(&timeline)
            .with_snapshot(true);
        assert_eq!(report.timeline.len(), 2);
        assert_eq!(report.timeline[1].at_s, 120.0);
        assert!(report.snapshot.unwrap().running);
        let json = report.to_json().unwrap();
        assert!(json.contains("\"timeline\"") && json.contains("\"running\": true"));

        let dir = std::env::temp_dir().join(format!("pepe-snapshot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("soak.json");
        report.write_to(&path).unwrap();
        let again = JsonReport::generate(&Metrics::default(), Duration::from_secs(131), false)
            .with_snapshot(false);
        again.write_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"running\": false"),
            "the newer report replaced the older"
        );
        assert!(
            !dir.join("soak.json.tmp").exists(),
            "nothing left beside it"
        );
        // A report under a minute has no timeline key at all
        let short = JsonReport::generate(&Metrics::default(), Duration::from_secs(5), false);
        assert!(!short.to_json().unwrap().contains("timeline"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_covers_every_request() {
        let mut metrics = Metrics::default();
        for i in 0..250u64 {
            let (status, error) = match i % 5 {
                4 => (None, Some(ErrorKind::Timeout)),
                3 => (reqwest::StatusCode::from_u16(500).ok(), None),
                _ => (reqwest::StatusCode::from_u16(200).ok(), None),
            };
            metrics.record(&ResponseStats {
                duration: Duration::from_millis(10),
                status_code: status,
                body_bytes: 100,
                error,
                ..Default::default()
            });
        }

        let report = JsonReport::generate(&metrics, Duration::from_secs(2), false);
        let s = &report.summary;
        assert_eq!(s.total_requests, 250);
        assert_eq!(s.successful_requests, 150);
        assert_eq!(s.http_errors, 50);
        assert_eq!(s.timeout_errors, 50);
        assert_eq!(s.failed_requests, 100);
        assert_eq!(s.requests_per_second, 125.0);
        assert_eq!(s.data_transfer_bytes, 25_000);
        assert_eq!(s.status_codes.get(&200), Some(&150));

        let json: serde_json::Value = serde_json::from_str(&report.to_json().unwrap()).unwrap();
        assert_eq!(json["summary"]["latency"]["p99_ms"], 10.0);
        assert_eq!(json["summary"]["status_codes"]["500"], 50);
    }
}
