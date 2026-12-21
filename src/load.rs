//! The load engine: sends a run's requests and reports every result.
//!
//! Requests go out from a few shard threads. Each shard has its own
//! single-threaded tokio runtime, its own `reqwest::Client` (so its own
//! connection pool and timer wheel) and long-lived worker tasks, one per unit
//! of concurrency. Nothing on the hot path is shared between shards except a
//! handful of counters, so there is no lock for threads to queue on, which
//! is where a shared multi-threaded runtime spent most of its CPU.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, Notify};
use tokio::task::JoinSet;

use crate::direct;
use crate::flow::Flow;
use crate::request::{Request, Sender};
use crate::response::ResponseStats;
use crate::response::{Answer, Failure, Preview};
use crate::utils::{resolve_dns, thread_cpu_time};

/// Upper bound for live concurrency changes from the dashboard
pub const MAX_CONCURRENCY: usize = 100_000;
/// DNS is probed at most this often. Probing on every request put a blocking
/// `getaddrinfo` call in front of each one, which cost more than many of the
/// requests themselves.
const DNS_PROBE_INTERVAL: Duration = Duration::from_secs(1);

/// Full responses the inspector keeps per second, for successes and for
/// failures separately. Below this rate every response is kept; above it,
/// copying every one would cost real throughput, so they're sampled evenly.
const DETAILS_PER_SECOND: u32 = 1_000;

/// Results taken off the channel at a time (see `LoadHandle::drain`): a
/// few hundred milliseconds' worth at the fastest a thread sends
pub const DRAIN_AT_ONCE: usize = 65_536;

/// How often a shard measures how busy its thread is
const BUSY_SAMPLE: Duration = Duration::from_secs(1);
/// A `--rate` schedule more than this far behind is moved up to now; the
/// slots skipped are counted as missed (see `Control::pace`)
const RATE_BACKLOG: Duration = Duration::from_secs(1);
/// `Control::busy` entry of a shard that hasn't measured yet
const BUSY_UNKNOWN: u8 = u8::MAX;

/// How `--rate` spaces arrivals: evenly (`uniform`) or with exponential
/// inter-arrival times (`poisson`)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Distribution {
    #[default]
    Uniform,
    Poisson,
}

impl std::str::FromStr for Distribution {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "uniform" => Ok(Self::Uniform),
            "poisson" => Ok(Self::Poisson),
            other => Err(format!(
                "{other:?} is not a distribution: expected \"uniform\" or \"poisson\""
            )),
        }
    }
}

impl std::fmt::Display for Distribution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Uniform => f.write_str("uniform"),
            Self::Poisson => f.write_str("poisson"),
        }
    }
}

/// How long a run lasts
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plan {
    /// Send exactly this many requests
    Count(u64),
    /// Keep sending until this much time has passed
    Duration(Duration),
}

/// A thread this busy (percent of a core) is holding the run back:
/// `--threads auto` adds another, and without it the dashboard says so
pub const SATURATED: u8 = 90;

/// What a thread `--threads auto` adds has to raise the rate by, to stay:
/// a third of what one more thread on `threads` is worth at best. Less,
/// and what holds the run back is the machine (a target on the same
/// cores, say), which another thread only crowds. A third, not a few
/// percent: the rate over one second moves by more than that on its own.
fn worth_a_thread(threads: usize) -> f64 {
    1.0 / (3.0 * threads.max(1) as f64)
}

/// Why `--threads auto` stopped adding threads
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadLimit {
    /// There is one on every core
    Cores,
    /// The last one added sent no more requests, and was taken back
    NoGain,
}

/// What `--threads` asks for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadCount {
    /// Start with one, and add one whenever every sending thread is
    /// `SATURATED`, up to the machine's cores
    Auto,
    Fixed(u32),
}

impl std::str::FromStr for ThreadCount {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text.trim() {
            "auto" => Ok(Self::Auto),
            number => match number.parse::<u32>() {
                Ok(n) if n >= 1 => Ok(Self::Fixed(n)),
                _ => Err(format!(
                    "{text:?} is neither a number of threads nor \"auto\""
                )),
            },
        }
    }
}

impl std::fmt::Display for ThreadCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Auto => f.write_str("auto"),
            Self::Fixed(n) => write!(f, "{n}"),
        }
    }
}

impl serde::Serialize for ThreadCount {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Auto => serializer.serialize_str("auto"),
            Self::Fixed(n) => serializer.serialize_u32(*n),
        }
    }
}

impl<'de> serde::Deserialize<'de> for ThreadCount {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        /// `threads = 2` or `threads = "auto"`
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Written {
            Number(u32),
            Word(String),
        }
        match Written::deserialize(deserializer)? {
            Written::Number(n) => n.to_string().parse(),
            Written::Word(word) => word.parse(),
        }
        .map_err(serde::de::Error::custom)
    }
}

/// The shard threads of a run: how many send from the start, and how many
/// there may come to be
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threads {
    pub start: usize,
    pub most: usize,
}

impl From<usize> for Threads {
    fn from(fixed: usize) -> Self {
        Self {
            start: fixed.max(1),
            most: fixed.max(1),
        }
    }
}

/// Shard threads for a run: what `--threads` asked for, otherwise one. One
/// thread sends a hundred thousand plain requests a second or more, or ten
/// thousand TLS handshakes, at the lowest CPU per request; more raise the
/// peak against a target that can take it. The dashboard says when that's
/// the case (see `LoadHandle::busy`), and `--threads auto` acts on it.
/// Never more than the concurrency: a shard with no worker would have
/// nothing to do.
pub fn shards(concurrency: usize, requested: Option<ThreadCount>) -> Threads {
    let workers = concurrency.clamp(1, MAX_CONCURRENCY);
    match requested {
        None => 1.into(),
        Some(ThreadCount::Fixed(n)) => (n as usize).clamp(1, workers).into(),
        Some(ThreadCount::Auto) => Threads {
            start: 1,
            most: std::thread::available_parallelism()
                .map_or(1, |cores| cores.get())
                .min(workers),
        },
    }
}

/// What a run sends with: a sender for every shard thread it may come to
/// have, and how many of them send from the start
pub struct Senders {
    pub list: Vec<Sender>,
    pub start: usize,
}

impl From<Sender> for Senders {
    fn from(one: Sender) -> Self {
        Self {
            list: vec![one],
            start: 1,
        }
    }
}

/// A running load test. Results arrive on `rx`; the channel closes once every
/// request has finished (or the run was stopped). Dropping the handle stops it.
pub struct LoadHandle {
    rx: mpsc::UnboundedReceiver<Report>,
    control: Arc<Control>,
    /// `--requests-csv`: every result taken is written here too
    log: Option<Box<crate::request_log::RequestLog>>,
}

impl LoadHandle {
    /// Take every result waiting on the channel; false once the run is over
    /// and the last result was taken. Polling this on a timer costs less
    /// than awaiting each result: a send to a waiting receiver has to wake it
    /// up through the kernel, which at a hundred thousand results a second
    /// was a fifth of a run's CPU.
    ///
    /// At most `DRAIN_AT_ONCE` are taken a call, so that whatever else
    /// waits on the same thread (a stop, a snapshot, the screen) gets its
    /// turn even if results come faster than they're recorded.
    pub fn drain(&mut self, mut each: impl FnMut(ResponseStats)) -> bool {
        if self.log.is_some() {
            return self.drain_logged(each);
        }
        for _ in 0..DRAIN_AT_ONCE {
            match self.rx.try_recv() {
                Ok(report) => each(report.into()),
                Err(mpsc::error::TryRecvError::Empty) => return true,
                Err(mpsc::error::TryRecvError::Disconnected) => return false,
            }
        }
        true
    }

    /// `drain`, each result written to the `--requests-csv` log as well
    fn drain_logged(&mut self, mut each: impl FnMut(ResponseStats)) -> bool {
        let at = self.control.clock.elapsed();
        for _ in 0..DRAIN_AT_ONCE {
            let taken = self.rx.try_recv();
            match self.logged(taken, at) {
                Ok(stats) => each(stats),
                Err(mpsc::error::TryRecvError::Empty) => return true,
                Err(mpsc::error::TryRecvError::Disconnected) => return false,
            }
        }
        true
    }

    /// A result taken, written to the log when there is one, `at` on the
    /// load's clock; the log is flushed once the last was taken
    fn logged<E>(&mut self, taken: Result<Report, E>, at: Duration) -> Result<ResponseStats, E> {
        let Some(log) = &mut self.log else {
            return taken.map(ResponseStats::from);
        };
        match taken {
            Ok(report) => {
                let started = report.started();
                let stats = ResponseStats::from(report);
                log.write(
                    &stats,
                    started.unwrap_or_else(|| at.saturating_sub(stats.duration)),
                );
                Ok(stats)
            }
            Err(e) => {
                log.flush();
                Err(e)
            }
        }
    }

    /// The next result, when it comes; None once the run is over and the
    /// last result was taken
    pub async fn recv(&mut self) -> Option<ResponseStats> {
        let taken = self.rx.recv().await.ok_or(());
        let at = self.control.clock.elapsed();
        self.logged(taken, at).ok()
    }

    /// The next result if one is waiting
    pub fn try_recv(&mut self) -> Result<ResponseStats, mpsc::error::TryRecvError> {
        let taken = self.rx.try_recv();
        let at = self.control.clock.elapsed();
        self.logged(taken, at)
    }

    /// `--requests-csv`: write every request from now on to `path`, a
    /// line each, `names` naming the endpoints or steps by their number.
    /// Workers then say when each request went out.
    pub fn log_requests(
        &mut self,
        path: &std::path::Path,
        names: Vec<String>,
    ) -> std::io::Result<()> {
        let log =
            crate::request_log::RequestLog::create(path, self.control.clock.elapsed(), names)?;
        self.log = Some(Box::new(log));
        self.control.stamp.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Stop sending and cancel in-flight requests
    pub fn stop(&self) {
        self.control.stopped.store(true, Ordering::Release);
        self.control.changed.notify_waiters();
    }

    /// Requests started so far
    pub fn sent(&self) -> u64 {
        self.control.sent.load(Ordering::Relaxed)
    }

    pub fn concurrency(&self) -> usize {
        self.control.concurrency.load(Ordering::Relaxed)
    }

    /// Shard threads sending
    pub fn threads(&self) -> usize {
        self.control.active.load(Ordering::Relaxed)
    }

    /// Whether another thread is added when these are all busy: `--threads
    /// auto`, until it finds its limit
    pub fn can_grow(&self) -> bool {
        self.control.auto && self.thread_limit().is_none()
    }

    /// Why `--threads auto` adds no more threads, once it doesn't
    pub fn thread_limit(&self) -> Option<ThreadLimit> {
        match self.control.thread_limit.load(Ordering::Relaxed) {
            LIMIT_CORES => Some(ThreadLimit::Cores),
            LIMIT_NO_GAIN => Some(ThreadLimit::NoGain),
            _ => None,
        }
    }

    /// The busiest second of the busiest sending thread, in percent of a
    /// core, since the run last gained a thread: what limits the numbers
    /// is the threads the run ended with, not the fewer it began with
    pub fn peak_busy(&self) -> Option<u8> {
        match self.control.peak_busy.load(Ordering::Relaxed) {
            BUSY_UNKNOWN => None,
            peak => Some(peak),
        }
    }

    /// How busy the busiest sending thread was over its last second, in
    /// percent of a core. Near 100, pepe is the bottleneck rather than the
    /// target, and more threads would send more. None until measured, or
    /// where the platform can't say.
    pub fn busy(&self) -> Option<u8> {
        self.control
            .busy
            .iter()
            .map(|b| b.load(Ordering::Relaxed))
            .filter(|&b| b != BUSY_UNKNOWN)
            .max()
    }

    /// Change how many requests may be in flight, while the run is going.
    /// Returns the new value, clamped to `1..=MAX_CONCURRENCY` and to
    /// `--max-concurrency`. Lowering it takes effect as the surplus
    /// requests finish.
    pub fn set_concurrency(&self, target: usize) -> usize {
        let most = crate::guard::held()
            .and_then(|g| g.max_concurrency)
            .map_or(MAX_CONCURRENCY, |max| {
                (max as usize).clamp(1, MAX_CONCURRENCY)
            });
        let target = target.clamp(1, most);
        self.control.concurrency.store(target, Ordering::Relaxed);
        self.control.changed.notify_waiters();
        target
    }

    /// Hold off starting new requests; in-flight ones still complete. A
    /// timed run's clock stops while paused.
    pub fn set_paused(&self, paused: bool) {
        let c = &self.control;
        if c.paused.swap(paused, Ordering::AcqRel) == paused {
            return;
        }
        let now = c.now_ns();
        if paused {
            c.paused_at_ns.store(now, Ordering::Relaxed);
        } else {
            // A paced run resumes on schedule from now, not with a burst
            c.next_slot_ns.store(now, Ordering::Relaxed);
            let pause = now - c.paused_at_ns.load(Ordering::Relaxed);
            // A warm-up still going gets its full length too
            let _ = c
                .warmup_end_ns
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |end| {
                    (end > c.paused_at_ns.load(Ordering::Relaxed)).then(|| end + pause)
                });
            // Push the deadline back by the pause, so a duration run gets
            // its full length of sending
            let _ = c
                .deadline_ns
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |d| {
                    (d != NO_DEADLINE).then(|| d + pause)
                });
        }
        c.changed.notify_waiters();
    }

    pub fn is_paused(&self) -> bool {
        self.control.paused.load(Ordering::Relaxed)
    }

    /// `--warmup`: for this long from now, requests are sent but marked
    /// `warmup` and not counted against a Count plan; a Duration plan's
    /// clock starts after it. Set before the first request.
    pub fn set_warmup(&self, warmup: Duration) {
        let c = &self.control;
        let ns = warmup.as_nanos() as u64;
        c.warmup_end_ns.store(c.now_ns() + ns, Ordering::Relaxed);
        let _ = c
            .deadline_ns
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |d| {
                (d != NO_DEADLINE).then(|| d + ns)
            });
    }

    /// Still in the warm-up
    pub fn warming(&self) -> bool {
        self.control.warming()
    }

    /// What's left of the warm-up, while there is one
    pub fn warmup_left(&self) -> Option<Duration> {
        let c = &self.control;
        let end = c.warmup_end_ns.load(Ordering::Relaxed);
        let now = c.now_ns();
        (end > now).then(|| Duration::from_nanos(end - now))
    }

    /// `--rate`: start this many requests a second, spread evenly, instead
    /// of as many as the concurrency allows; None lifts it. The schedule
    /// starts now, so a change doesn't owe a burst.
    ///
    /// Held to `--max-rate`, and to no slower than `guard::MIN_RATE`: a
    /// rate so small that its interval overflows would be no pacing at all.
    pub fn set_rate(&self, per_second: Option<f64>) {
        let c = &self.control;
        let most = crate::guard::held().and_then(|g| g.max_rate);
        let per_second = match (per_second, most) {
            (Some(rate), Some(max)) => Some(rate.min(max)),
            (None, Some(max)) => Some(max),
            (rate, None) => rate,
        };
        let interval = per_second
            .filter(|r| r.is_finite())
            .map_or(0, |r| (1e9 / r.max(crate::guard::MIN_RATE)).max(1.0) as u64);
        c.next_slot_ns.store(c.now_ns(), Ordering::Relaxed);
        c.interval_ns.store(interval, Ordering::Relaxed);
    }

    /// `--distribution`: uniform (evenly spaced) or poisson (exponential
    /// inter-arrival times) for `--rate` pacing
    pub fn set_distribution(&self, dist: Distribution) {
        self.control
            .poisson
            .store(matches!(dist, Distribution::Poisson), Ordering::Relaxed);
    }

    /// `--stages`: drive concurrency or arrival rate along a multi-stage
    /// profile until the run ends
    pub fn set_stages(
        &self,
        stages: Vec<crate::stages::Stage>,
        initial_concurrency: u32,
        initial_rate: Option<f64>,
    ) {
        if stages.is_empty() {
            return;
        }
        let is_rate = crate::stages::is_rate_profile(&stages);
        let initial = if is_rate {
            initial_rate.unwrap_or(0.0)
        } else {
            initial_concurrency as f64
        };
        let control = self.control.clone();
        std::thread::Builder::new()
            .name("pepe-stages".into())
            .spawn(move || {
                let mut elapsed = Duration::ZERO;
                let mut last = Instant::now();
                let tick = Duration::from_millis(200);
                while !control.over() {
                    let now = Instant::now();
                    let dt = now.saturating_duration_since(last);
                    last = now;
                    if !control.paused.load(Ordering::Relaxed) && !control.warming() {
                        elapsed += dt;
                        let val = crate::stages::target_at(&stages, initial, elapsed);
                        if is_rate {
                            let rate = if val <= 0.0 {
                                Some(crate::guard::MIN_RATE)
                            } else {
                                Some(val)
                            };
                            let most = crate::guard::held().and_then(|g| g.max_rate);
                            let capped = match (rate, most) {
                                (Some(r), Some(max)) => Some(r.min(max)),
                                (r, _) => r,
                            };
                            let interval = capped.filter(|r| r.is_finite()).map_or(0, |r| {
                                (1e9 / r.max(crate::guard::MIN_RATE)).max(1.0) as u64
                            });
                            control.interval_ns.store(interval, Ordering::Relaxed);
                        } else {
                            let target = (val.round() as usize).max(1);
                            let most = crate::guard::held()
                                .and_then(|g| g.max_concurrency)
                                .map_or(MAX_CONCURRENCY, |max| {
                                    (max as usize).clamp(1, MAX_CONCURRENCY)
                                });
                            control
                                .concurrency
                                .store(target.clamp(1, most), Ordering::Relaxed);
                            control.changed.notify_waiters();
                        }
                    }
                    std::thread::sleep(tick);
                }
            })
            .ok();
    }

    /// The rate asked for, in requests per second
    pub fn rate(&self) -> Option<f64> {
        match self.control.interval_ns.load(Ordering::Relaxed) {
            0 => None,
            ns => Some(1e9 / ns as f64),
        }
    }

    /// Requests the rate called for that were never started, because the
    /// concurrency was all in flight for more than a second at a time
    pub fn missed(&self) -> u64 {
        self.control.missed.load(Ordering::Relaxed)
    }
}

impl Drop for LoadHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

const NO_DEADLINE: u64 = u64::MAX;

/// `Control::thread_limit`: `--threads auto` may still add a shard, or why not
const LIMIT_NONE: u8 = 0;
const LIMIT_CORES: u8 = 1;
const LIMIT_NO_GAIN: u8 = 2;

/// What `--threads auto` keeps between one second and the next
#[derive(Default)]
struct Growth {
    /// Shards not started yet
    dormant: Vec<Arc<Shard>>,
    /// When requests were last counted, and how many had started by then
    counted: Option<(Instant, u64)>,
    /// The rate before the shard added last, until that shard has had a
    /// second to show what it is worth
    before: Option<f64>,
}

/// A result on its way from a shard to whoever counts them. Results wait
/// in a queue between two collections (see `LoadHandle::drain`), a few
/// thousand of them at a time when a run is fast, and nearly all of them
/// are a status, two times and a size: those travel as that, a sixth of
/// the size of the whole record.
enum Report {
    Plain {
        /// Nanoseconds
        duration: u64,
        ttfb: u64,
        body_bytes: u64,
        status: u16,
        endpoint: u16,
        warmup: bool,
        cache: Option<crate::cache::CacheStatus>,
        /// `--otlp`: the request's half of its trace id; 0 when it had none
        trace: u64,
        /// `--rate`: microseconds it started after its slot; `u32::MAX`
        /// when the run isn't paced
        waited_us: u32,
    },
    Full(Box<ResponseStats>),
    /// `--requests-csv`: the whole record, and when its request went out
    /// on the load's clock
    Timed(Box<ResponseStats>, Duration),
}

impl Report {
    /// A result of a run that keeps every request (`--requests-csv`), and
    /// when its request went out; the plain record otherwise
    fn of(stats: ResponseStats, control: &Control) -> Self {
        // A load of a flag no one set, and nothing more, on the hot path
        if !control.stamp.load(Ordering::Relaxed) {
            return stats.into();
        }
        let started = control.clock.elapsed().saturating_sub(stats.duration);
        Self::Timed(Box::new(stats), started)
    }

    /// When its request went out, if it says
    fn started(&self) -> Option<Duration> {
        match self {
            Self::Timed(_, started) => Some(*started),
            _ => None,
        }
    }
}

impl From<ResponseStats> for Report {
    fn from(stats: ResponseStats) -> Self {
        let plain = stats.preview.is_none()
            && stats.dns_times.is_none()
            && stats.error.is_none()
            && stats.error_message.is_none()
            && stats.detail.is_none()
            && stats.request_id.is_none()
            && stats.server_timing.is_none()
            && stats.sse.is_none();
        match (plain, stats.status_code, stats.ttfb) {
            (true, Some(status), Some(ttfb)) => Self::Plain {
                duration: stats.duration.as_nanos() as u64,
                ttfb: ttfb.as_nanos() as u64,
                body_bytes: stats.body_bytes,
                status: status.as_u16(),
                endpoint: stats.endpoint,
                warmup: stats.warmup,
                cache: stats.cache_status,
                trace: stats.trace.unwrap_or(0),
                waited_us: stats
                    .waited
                    .map_or(u32::MAX, |w| w.as_micros().min(u32::MAX as u128 - 1) as u32),
            },
            _ => Self::Full(Box::new(stats)),
        }
    }
}

impl From<Report> for ResponseStats {
    fn from(report: Report) -> Self {
        match report {
            Report::Full(stats) | Report::Timed(stats, _) => *stats,
            Report::Plain {
                duration,
                ttfb,
                body_bytes,
                status,
                endpoint,
                warmup,
                cache,
                trace,
                waited_us,
            } => ResponseStats {
                duration: Duration::from_nanos(duration),
                ttfb: Some(Duration::from_nanos(ttfb)),
                body_bytes,
                status_code: reqwest::StatusCode::from_u16(status).ok(),
                endpoint,
                warmup,
                cache_status: cache,
                trace: (trace != 0).then_some(trace),
                waited: (waited_us != u32::MAX)
                    .then(|| Duration::from_micros(u64::from(waited_us))),
                ..Default::default()
            },
        }
    }
}

/// What the dashboard can change while a run is going, and how far along
/// the plan is. Workers read it before every request; every change is
/// announced on `changed`.
struct Control {
    /// Workers that may send at once, over all shards
    concurrency: AtomicUsize,
    paused: AtomicBool,
    /// The plan has ended: start nothing new, let in-flight requests finish
    draining: AtomicBool,
    /// Cancel everything, in-flight requests included
    stopped: AtomicBool,
    /// Requests started so far. A Count plan's limit is claimed from here,
    /// so it can't be overshot.
    sent: AtomicU64,
    limit: u64,
    /// Nanoseconds on `clock` when a Duration plan ends; `NO_DEADLINE` otherwise
    deadline_ns: AtomicU64,
    paused_at_ns: AtomicU64,
    clock: Instant,
    changed: Notify,
    /// Each shard's latest busy percentage (see `LoadHandle::busy`); one
    /// for every shard there may come to be
    busy: Vec<AtomicU8>,
    /// The highest of them since the last shard was added
    peak_busy: AtomicU8,
    /// Shards sending now; the concurrency is shared out between them
    active: AtomicUsize,
    /// `--threads auto`: shards may be added while the run goes
    auto: bool,
    /// Why no more are (`LIMIT_*`)
    thread_limit: AtomicU8,
    growth: std::sync::Mutex<Growth>,
    /// Requests started during the warm-up, which `sent` leaves out: the
    /// two together are what `--threads auto` reads the rate from
    warmed: AtomicU64,
    /// Nanoseconds on `clock` when the warm-up ends; 0 when there is none
    warmup_end_ns: AtomicU64,
    /// `--rate` as nanoseconds between starts; 0 when unpaced
    interval_ns: AtomicU64,
    /// Nanoseconds on `clock` of the next start the schedule allows
    next_slot_ns: AtomicU64,
    /// Scheduled starts skipped because the run fell too far behind
    missed: AtomicU64,
    /// `--distribution poisson`: exponential inter-arrival times under `--rate`
    poisson: AtomicBool,
    /// Lock-free xorshift64* state for Poisson inter-arrival sampling
    rng: AtomicU64,
    /// `--requests-csv`: each result says when its request went out
    stamp: AtomicBool,
}

impl Control {
    fn new(concurrency: usize, plan: Plan, threads: Threads) -> Self {
        let (limit, deadline_ns) = match plan {
            Plan::Count(n) => (n, NO_DEADLINE),
            Plan::Duration(d) => (u64::MAX, d.as_nanos() as u64),
        };
        Self {
            concurrency: AtomicUsize::new(concurrency),
            paused: AtomicBool::new(false),
            draining: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
            sent: AtomicU64::new(0),
            limit,
            deadline_ns: AtomicU64::new(deadline_ns),
            paused_at_ns: AtomicU64::new(0),
            clock: Instant::now(),
            changed: Notify::new(),
            busy: (0..threads.most)
                .map(|_| AtomicU8::new(BUSY_UNKNOWN))
                .collect(),
            peak_busy: AtomicU8::new(BUSY_UNKNOWN),
            active: AtomicUsize::new(threads.start),
            auto: threads.most > threads.start,
            thread_limit: AtomicU8::new(LIMIT_NONE),
            growth: std::sync::Mutex::new(Growth {
                // Counting from the start, so the first second already
                // has a rate to hold a new thread against
                counted: Some((Instant::now(), 0)),
                ..Default::default()
            }),
            warmed: AtomicU64::new(0),
            warmup_end_ns: AtomicU64::new(0),
            interval_ns: AtomicU64::new(0),
            next_slot_ns: AtomicU64::new(0),
            missed: AtomicU64::new(0),
            poisson: AtomicBool::new(false),
            rng: AtomicU64::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(0x9e37_79b9_7f4a_7c15)
                    | 1,
            ),
            stamp: AtomicBool::new(false),
        }
    }

    /// A shard measured how busy its thread was over the last second
    fn measured(&self, shard: usize, busy: u8) {
        self.busy[shard].store(busy, Ordering::Relaxed);
        // BUSY_UNKNOWN is the highest value there is, so it can't be a max
        let _ = self
            .peak_busy
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |peak| {
                (peak == BUSY_UNKNOWN || busy > peak).then_some(busy)
            });
        self.grow_if_saturated();
    }

    /// `--threads auto`, once a second: when every sending thread is busy
    /// the target can take more than they send, so start another, and a
    /// second later see what it was worth
    fn grow_if_saturated(&self) {
        let Ok(mut growth) = self.growth.lock() else {
            return;
        };
        if !self.auto || self.thread_limit.load(Ordering::Relaxed) != LIMIT_NONE || self.over() {
            return;
        }
        // A pause says nothing about what a thread is worth
        if self.paused.load(Ordering::Relaxed) {
            growth.counted = None;
            return;
        }
        let now = Instant::now();
        let started = self.sent.load(Ordering::Relaxed) + self.warmed.load(Ordering::Relaxed);
        let rate = match growth.counted {
            // Every shard asks once a second; one answer a second is enough
            Some((at, _)) if now.duration_since(at) < BUSY_SAMPLE.mul_f32(0.9) => return,
            Some((at, before)) => {
                started.saturating_sub(before) as f64 / now.duration_since(at).as_secs_f64()
            }
            None => {
                growth.counted = Some((now, started));
                return;
            }
        };
        growth.counted = Some((now, started));
        self.consider(&mut growth, rate);
    }

    /// One step of `--threads auto`, given the rate over the last second
    fn consider(&self, growth: &mut Growth, rate: f64) {
        let active = self.active.load(Ordering::Relaxed);
        if let Some(before) = growth.before.take() {
            if rate < before * (1.0 + worth_a_thread(active - 1)) {
                // Back to what it was. The shard added last keeps its
                // thread and gets no share (see `Shard::share`).
                self.active.store(active - 1, Ordering::Relaxed);
                self.settle(growth, LIMIT_NO_GAIN);
                return;
            }
            if growth.dormant.is_empty() {
                self.settle(growth, LIMIT_CORES);
                return;
            }
        }
        // A shard just added has no measurement yet, and holds the next
        // one back until it has
        let all_busy = self.busy[..active].iter().all(|busy| {
            let busy = busy.load(Ordering::Relaxed);
            busy != BUSY_UNKNOWN && busy >= SATURATED
        });
        if !all_busy || growth.dormant.is_empty() {
            return;
        }
        let shard = growth.dormant.remove(0);
        growth.before = Some(rate);
        self.active.store(active + 1, Ordering::Relaxed);
        self.peak_busy.store(BUSY_UNKNOWN, Ordering::Relaxed);
        shard.spawn();
        // Every shard's share just changed
        self.changed.notify_waiters();
    }

    /// `--threads auto` has its answer: no shard is added from here on
    fn settle(&self, growth: &mut Growth, limit: u8) {
        growth.dormant.clear();
        self.thread_limit.store(limit, Ordering::Relaxed);
        self.peak_busy.store(BUSY_UNKNOWN, Ordering::Relaxed);
        self.changed.notify_waiters();
    }

    /// The run is over: shards that never started hold a sender on the
    /// results channel, which closes only when they are gone
    fn retire_dormant(&self) {
        if let Ok(mut growth) = self.growth.lock() {
            growth.dormant.clear();
        }
    }

    fn warming(&self) -> bool {
        let end = self.warmup_end_ns.load(Ordering::Relaxed);
        end != 0 && self.now_ns() < end
    }

    /// `--rate`: take the next start on the schedule and say how long until
    /// it; None right away when unpaced or the start is already due. One
    /// atomic add per request, and sleeps that round up to a millisecond
    /// only add jitter: the schedule itself keeps the long-run rate true.
    /// A schedule more than `RATE_BACKLOG` behind is moved up to now and
    /// the starts in between counted as missed: the concurrency couldn't
    /// carry the rate, and a burst of the backlog would say nothing true.
    /// The slot taken comes back as how long to wait for it and how late
    /// it already is, one of them zero.
    fn next_step(&self, mean_ns: u64) -> u64 {
        if !self.poisson.load(Ordering::Relaxed) {
            return mean_ns;
        }
        // Lock-free xorshift64* mapped to U in (0, 1] -> -ln(U) * mean_ns
        let mut x = self.rng.load(Ordering::Relaxed);
        loop {
            let mut next = x;
            next ^= next >> 12;
            next ^= next << 25;
            next ^= next >> 27;
            match self
                .rng
                .compare_exchange_weak(x, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => {
                    let bits = next.wrapping_mul(0x2545_f491_4f6c_dd1d);
                    // Map top 53 bits to (0.0, 1.0] so ln() is always finite
                    let u = ((bits >> 11) as f64 + 1.0) / ((1u64 << 53) as f64 + 1.0);
                    let exp = (-u.ln() * mean_ns as f64).round() as u64;
                    return exp.clamp(1, mean_ns.saturating_mul(20).max(1));
                }
                Err(cur) => x = cur,
            }
        }
    }

    fn pace(&self) -> Option<Slot> {
        let interval = self.interval_ns.load(Ordering::Relaxed);
        if interval == 0 {
            return None;
        }
        let now = self.now_ns();
        let step = self.next_step(interval);
        let slot = self.next_slot_ns.fetch_add(step, Ordering::Relaxed);
        if slot > now {
            return Some(Slot {
                wait: Duration::from_nanos(slot - now),
                late: Duration::ZERO,
            });
        }
        // Too far behind: the schedule moves up to now, once, whichever
        // worker sees it first; the starts skipped are counted as missed
        let backlog = RATE_BACKLOG.as_nanos() as u64;
        if now - slot > backlog {
            if let Ok(was) =
                self.next_slot_ns
                    .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |next| {
                        (next + backlog < now).then_some(now + interval)
                    })
            {
                self.missed
                    .fetch_add((now - was) / interval, Ordering::Relaxed);
            }
        }
        Some(Slot {
            wait: Duration::ZERO,
            late: Duration::from_nanos(now - slot),
        })
    }

    /// Wait out a `--rate` slot for a request already taken from the plan.
    /// False when it isn't to be sent after all: the run was stopped, or a
    /// timed one reached its deadline. A worker asleep on a slot past the
    /// end doesn't hold the run open.
    async fn wait_for(&self, wait: Duration) -> bool {
        tokio::select! {
            _ = tokio::time::sleep(wait) => !self.cut_short(),
            _ = self.cut() => false,
        }
    }

    /// Requests taken but not yet sent are to stay unsent. A counted plan
    /// that has handed out its last request still sends those taken.
    fn cut_short(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
            || (self.draining.load(Ordering::Acquire)
                && self.deadline_ns.load(Ordering::Relaxed) != NO_DEADLINE)
    }

    /// Resolves once `cut_short`
    async fn cut(&self) {
        loop {
            let changed = self.changed.notified();
            if self.cut_short() {
                return;
            }
            changed.await;
        }
    }

    /// A request claimed in the warm-up that waited for its slot past the
    /// end of it is the plan's, not the warm-up's: whether it still is the
    /// warm-up's, or None when the plan has none left to give it
    fn recheck(&self, warmup: bool) -> Option<bool> {
        if !warmup || self.warming() {
            return Some(warmup);
        }
        self.warmed.fetch_sub(1, Ordering::Relaxed);
        self.sent
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < self.limit).then_some(n + 1)
            })
            .ok()
            .map(|_| false)
    }

    /// Give back a request `claim` took and that never went out
    fn unclaim(&self, warmup: bool) {
        match warmup {
            true => self.warmed.fetch_sub(1, Ordering::Relaxed),
            false => self.sent.fetch_sub(1, Ordering::Relaxed),
        };
    }

    fn now_ns(&self) -> u64 {
        self.clock.elapsed().as_nanos() as u64
    }

    /// When sending ends, if the plan is timed
    fn deadline(&self) -> Option<tokio::time::Instant> {
        match self.deadline_ns.load(Ordering::Relaxed) {
            NO_DEADLINE => None,
            ns => Some((self.clock + Duration::from_nanos(ns)).into()),
        }
    }

    /// Take one of the plan's requests: whether it is a warm-up one, or
    /// None once they're all started. Warm-up requests aren't the plan's:
    /// they're always allowed.
    fn claim(&self) -> Option<bool> {
        if self.warming() {
            self.warmed.fetch_add(1, Ordering::Relaxed);
            return Some(true);
        }
        self.sent
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < self.limit).then_some(n + 1)
            })
            .ok()
            .map(|_| false)
    }

    fn drain(&self) {
        self.draining.store(true, Ordering::Release);
        self.changed.notify_waiters();
    }

    /// No more requests are to be started
    fn over(&self) -> bool {
        self.draining.load(Ordering::Acquire) || self.stopped.load(Ordering::Acquire)
    }

    /// Resolves once the run is stopped
    async fn stopped(&self) {
        loop {
            // Registered before the check, so a stop in between isn't missed
            let changed = self.changed.notified();
            if self.stopped.load(Ordering::Acquire) {
                return;
            }
            changed.await;
        }
    }
}

/// A start on the `--rate` schedule
#[derive(Debug, Clone, Copy)]
struct Slot {
    /// Until it comes
    wait: Duration,
    /// How long ago it came, when every unit of concurrency was busy then
    late: Duration,
}

/// Lets one request per interval measure DNS, without any locking
struct DnsSampler {
    epoch: Instant,
    /// Milliseconds since `epoch` when the next probe is due
    next_ms: AtomicU64,
}

impl DnsSampler {
    fn new() -> Self {
        Self {
            epoch: Instant::now(),
            next_ms: AtomicU64::new(0),
        }
    }

    /// True for exactly one caller per interval
    fn claim(&self) -> bool {
        let now = self.epoch.elapsed().as_millis() as u64;
        let next = self.next_ms.load(Ordering::Relaxed);
        now >= next
            && self
                .next_ms
                .compare_exchange(
                    next,
                    now + DNS_PROBE_INTERVAL.as_millis() as u64,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                )
                .is_ok()
    }
}

/// Picks which responses to keep in full: every one while the rate is low,
/// otherwise one in N spread evenly over each second (N from the previous
/// second's rate), up to `DETAILS_PER_SECOND`
struct DetailBudget {
    epoch: Instant,
    /// Second (since `epoch`) the counts below belong to
    second: AtomicU64,
    ok: Sampler,
    failed: Sampler,
}

#[derive(Default)]
struct Sampler {
    /// Responses seen and kept this second
    seen: std::sync::atomic::AtomicU32,
    kept: std::sync::atomic::AtomicU32,
    /// Keep one in this many
    stride: std::sync::atomic::AtomicU32,
}

impl Sampler {
    /// Start a new second, sampling so the last second's rate would fit
    fn roll(&self) {
        let seen = self.seen.swap(0, Ordering::Relaxed);
        self.kept.store(0, Ordering::Relaxed);
        self.stride
            .store(seen.div_ceil(DETAILS_PER_SECOND).max(1), Ordering::Relaxed);
    }

    fn claim(&self) -> bool {
        let n = self.seen.fetch_add(1, Ordering::Relaxed);
        let stride = self.stride.load(Ordering::Relaxed).max(1);
        n % stride == 0 && self.kept.fetch_add(1, Ordering::Relaxed) < DETAILS_PER_SECOND
    }
}

impl DetailBudget {
    fn new() -> Self {
        Self {
            epoch: Instant::now(),
            second: AtomicU64::new(0),
            ok: Sampler::default(),
            failed: Sampler::default(),
        }
    }

    /// Whether this response may be kept in full
    fn claim(&self, failed: bool) -> bool {
        let now = self.epoch.elapsed().as_secs();
        let second = self.second.load(Ordering::Relaxed);
        if now != second
            && self
                .second
                .compare_exchange(second, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
        {
            self.ok.roll();
            self.failed.roll();
        }
        if failed { &self.failed } else { &self.ok }.claim()
    }
}

/// One request in the mix a run sends
pub struct Target {
    pub request: Request,
    /// Headers for this request only; those every request shares are the
    /// client's defaults
    pub headers: reqwest::header::HeaderMap,
    /// Which endpoint the results count toward
    pub endpoint: u16,
    /// Share of the traffic relative to the other targets
    pub weight: u32,
}

/// Longest repeating sequence used to mix targets by weight
const MAX_SCHEDULE: usize = 4_096;

/// The order targets are sent in: each in proportion to its weight,
/// spread out rather than in runs
enum Schedule {
    /// A sequence of target indexes, cycled through: every target in
    /// turn when they weigh the same, or exactly by weight when the
    /// weights add up to no more than `MAX_SCHEDULE`
    Cycle(Vec<u32>),
    /// Weights too many or too large to cycle through exactly (a replayed
    /// log with thousands of URLs): each turn lands on a point of a
    /// low-discrepancy sequence over the weights added up, so every target
    /// gets its share however rare, with nothing rounded up to a slot of
    /// its own. Ends of each target's range, in order.
    Spread(Vec<u64>),
}

impl Schedule {
    fn new(targets: &[Target]) -> Self {
        // Weighted alike (a `--vars` file's rows): each in turn, which the
        // round-robin below would come to at a cost that grows as their square
        if targets.iter().all(|t| t.weight == targets[0].weight) {
            return Self::Cycle((0..targets.len() as u32).collect());
        }
        let total: u64 = targets.iter().map(|t| t.weight.max(1) as u64).sum();
        if total > MAX_SCHEDULE as u64 {
            let ends = targets
                .iter()
                .scan(0u64, |sum, t| {
                    *sum += t.weight.max(1) as u64;
                    Some(*sum)
                })
                .collect();
            return Self::Spread(ends);
        }
        // Smooth weighted round-robin: always send the target furthest behind
        let len = total as usize;
        let mut credit = vec![0i64; targets.len()];
        let mut order = Vec::with_capacity(len);
        for _ in 0..len {
            for (c, t) in credit.iter_mut().zip(targets) {
                *c += t.weight.max(1) as i64;
            }
            let next = (0..targets.len()).max_by_key(|&i| credit[i]).unwrap_or(0);
            credit[next] -= len as i64;
            order.push(next as u32);
        }
        Self::Cycle(order)
    }

    /// The target of the `turn`th request
    fn pick(&self, turn: usize) -> usize {
        match self {
            Self::Cycle(order) => order[turn % order.len()] as usize,
            Self::Spread(ends) => {
                let total = *ends.last().expect("a run has a target");
                // Turn times the golden ratio, mod 1, scaled to the total:
                // consecutive turns land far apart and fill it evenly
                let point = (turn as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let at = ((point as u128 * total as u128) >> 64) as u64;
                ends.partition_point(|&end| end <= at)
            }
        }
    }
}

/// Bodies of failed responses a worker keeps for each status it meets
const FAILURE_BODIES: u8 = 4;

/// Which failed responses a worker has kept the body of, by status
#[derive(Default)]
struct FailureBodies(Vec<(reqwest::StatusCode, u8)>);

impl FailureBodies {
    /// Whether to keep the body of one more response with this status
    fn wants(&mut self, status: reqwest::StatusCode) -> bool {
        let at = match self.0.iter().position(|(seen, _)| *seen == status) {
            Some(at) => at,
            None => {
                self.0.push((status, 0));
                self.0.len() - 1
            }
        };
        let kept = &mut self.0[at].1;
        *kept = kept.saturating_add(1);
        *kept <= FAILURE_BODIES
    }
}

/// What every shard shares: the targets and the run-wide samplers
struct Shared {
    targets: Vec<Target>,
    /// Which target each request goes to
    schedule: Schedule,
    next: AtomicUsize,
    dns: DnsSampler,
    /// Keep the start of each body for the dashboard's preview column, and
    /// some responses in full for its inspector
    previews: bool,
    details: DetailBudget,
    /// A flow instead of targets: workers walk its steps in order
    flow: Option<Flow>,
    /// The targets the direct path sends, made ready for it
    routes: direct::Routes,
    /// `--sse`: measure SSE / streaming event timing
    sse: bool,
    /// `--assert`: response body assertions checked on every completed response
    assertions: Arc<Vec<crate::assert::Assertion>>,
}

/// Load one request
pub fn start(
    clients: impl Into<Senders>,
    request: Request,
    concurrency: usize,
    plan: Plan,
    previews: bool,
) -> LoadHandle {
    let target = Target {
        request,
        headers: Default::default(),
        endpoint: 0,
        weight: 1,
    };
    start_targets(clients, vec![target], concurrency, plan, previews)
}

/// Load a mix of requests, each in proportion to its weight. One shard
/// thread is started per client; `shards` says how many to build.
pub fn start_targets(
    clients: impl Into<Senders>,
    targets: Vec<Target>,
    concurrency: usize,
    plan: Plan,
    previews: bool,
) -> LoadHandle {
    assert!(!targets.is_empty(), "a run needs at least one target");
    start_shared(clients, targets, None, concurrency, plan, previews)
}

/// Load a flow: each worker walks its steps in order, with its own
/// values, and starts over when the chain ends or a step fails. A Count
/// plan counts chains, not requests.
pub fn start_flow(
    clients: impl Into<Senders>,
    flow: Flow,
    concurrency: usize,
    plan: Plan,
    previews: bool,
) -> LoadHandle {
    assert!(!flow.steps.is_empty(), "a flow needs at least one step");
    start_shared(clients, Vec::new(), Some(flow), concurrency, plan, previews)
}

fn start_shared(
    clients: impl Into<Senders>,
    targets: Vec<Target>,
    flow: Option<Flow>,
    concurrency: usize,
    plan: Plan,
    previews: bool,
) -> LoadHandle {
    let Senders {
        list: clients,
        start,
    } = clients.into();
    assert!(!clients.is_empty(), "a run needs at least one client");
    let (tx, rx) = mpsc::unbounded_channel();
    let concurrency = concurrency.clamp(1, MAX_CONCURRENCY);
    let threads = Threads {
        start: start.clamp(1, clients.len()),
        most: clients.len(),
    };
    let control = Arc::new(Control::new(concurrency, plan, threads));
    // The same for every shard: they were built from one request
    let routes = match &clients[0].direct {
        Some(setup) => direct::Routes::new(setup, targets.iter().map(|t| (&t.request, &t.headers))),
        None => direct::Routes::none(targets.len()),
    };
    let sse = clients[0].sse();
    let assertions = clients[0].assertions();
    let shared = Arc::new(Shared {
        routes,
        schedule: Schedule::new(&targets),
        targets,
        next: AtomicUsize::new(0),
        dns: DnsSampler::new(),
        previews,
        details: DetailBudget::new(),
        flow,
        sse,
        assertions,
    });
    let mut dormant = Vec::new();
    for (index, sender) in clients.into_iter().enumerate() {
        let shard = Arc::new(Shard {
            index,
            sender,
            shared: shared.clone(),
            control: control.clone(),
            tx: tx.clone(),
            wake: Notify::new(),
        });
        if index < threads.start {
            shard.spawn();
        } else {
            dormant.push(shard);
        }
    }
    if let Ok(mut growth) = control.growth.lock() {
        growth.dormant = dormant;
    }
    // Only the shards hold senders now, so the channel closes when they end
    drop(tx);
    LoadHandle {
        rx,
        control,
        log: None,
    }
}

/// One load thread: its client and its share of the workers
struct Shard {
    index: usize,
    /// The direct path's setup when the run can use it, and reqwest for
    /// what the direct path leaves to it
    sender: Sender,
    shared: Arc<Shared>,
    control: Arc<Control>,
    tx: mpsc::UnboundedSender<Report>,
    /// Woken whenever `control` changed, so parked workers look again
    wake: Notify,
}

/// Shard `index` of `count`'s part of `total`; a remainder goes to the first
/// shards
fn share_of(total: usize, index: usize, count: usize) -> usize {
    total / count + usize::from(index < total % count)
}

impl Shard {
    /// Start this shard's thread
    fn spawn(self: Arc<Self>) {
        std::thread::Builder::new()
            .name(format!("pepe-load-{}", self.index))
            .spawn(move || run_shard(self))
            .expect("spawn a load thread");
    }

    /// This shard's part of the concurrency right now; none for a shard
    /// that `--threads auto` added and took back
    fn share(&self) -> usize {
        let active = self.control.active.load(Ordering::Relaxed);
        if self.index >= active {
            return 0;
        }
        share_of(
            self.control.concurrency.load(Ordering::Relaxed),
            self.index,
            active,
        )
    }

    /// Between a chain's steps: wait out a pause; false once the run is
    /// stopped outright (a plan that merely ended lets the chain finish)
    async fn between_steps(&self) -> bool {
        loop {
            let wake = self.wake.notified();
            if self.control.stopped.load(Ordering::Acquire) {
                return false;
            }
            if !self.control.paused.load(Ordering::Relaxed) {
                return true;
            }
            wake.await;
        }
    }

    /// Wait until worker `slot` may send; false once the run is over.
    /// `surplus` is called when the worker is one more than this shard's
    /// share (the concurrency was lowered, or a shard was added): it has
    /// nothing to send until that changes.
    async fn turn(&self, slot: usize, mut surplus: impl FnMut()) -> bool {
        loop {
            // Registered before the checks, so a change in between isn't missed
            let wake = self.wake.notified();
            if self.control.over() {
                return false;
            }
            let mine = slot < self.share();
            if mine && !self.control.paused.load(Ordering::Relaxed) {
                return true;
            }
            if !mine {
                surplus();
            }
            wake.await;
        }
    }
}

fn run_shard(shard: Arc<Shard>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build a tokio runtime");
    runtime.block_on(async {
        tokio::select! {
            _ = supervise(&shard) => {}
            // A stop cancels in-flight requests: the runtime is dropped
            // with them still in it
            _ = shard.control.stopped() => {}
        }
    });
    shard.control.retire_dormant();
}

/// Keeps the shard's workers matching its share of the concurrency, ends
/// the sending when a timed plan reaches its deadline, and measures how
/// busy the thread is
async fn supervise(shard: &Arc<Shard>) {
    let control = &shard.control;
    let mut workers = JoinSet::new();
    let mut meter = BusyMeter::start();
    // The first sample after a full interval: an interval's first tick is
    // immediate, and a reading over no time at all says nothing
    let mut sample =
        tokio::time::interval_at(tokio::time::Instant::now() + BUSY_SAMPLE, BUSY_SAMPLE);
    sample.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let changed = control.changed.notified();
        // Workers are only ever added; surplus ones park themselves
        while workers.len() < shard.share() {
            workers.spawn(worker(shard.clone(), workers.len()));
        }
        shard.wake.notify_waiters();
        if control.over() {
            break;
        }
        // A paused run's clock is stopped, so its deadline waits too
        let deadline = async {
            match control.deadline() {
                Some(at) if !control.paused.load(Ordering::Relaxed) => {
                    tokio::time::sleep_until(at).await
                }
                _ => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = changed => {}
            _ = deadline => control.drain(),
            _ = sample.tick() => {
                if let Some(busy) = meter.sample() {
                    control.measured(shard.index, busy);
                }
            }
        }
    }
    // Let in-flight requests finish and be reported
    while workers.join_next().await.is_some() {}
}

/// Measures the share of wall time this thread spends on the CPU
struct BusyMeter {
    cpu: Option<Duration>,
    at: Instant,
}

impl BusyMeter {
    fn start() -> Self {
        Self {
            cpu: thread_cpu_time(),
            at: Instant::now(),
        }
    }

    /// Percent of the time since the last sample spent on the CPU
    fn sample(&mut self) -> Option<u8> {
        let (cpu, now) = (thread_cpu_time()?, Instant::now());
        let used = cpu.saturating_sub(self.cpu?).as_secs_f64();
        let passed = now.duration_since(self.at).as_secs_f64();
        self.cpu = Some(cpu);
        self.at = now;
        Some(
            (used / passed.max(f64::EPSILON) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8,
        )
    }
}

/// Sends requests one after another, whenever it has a turn
async fn worker(shard: Arc<Shard>, slot: usize) {
    if shard.shared.flow.is_some() {
        return Box::pin(flow_worker(shard, slot)).await;
    }
    let mut lines = shard.shared.routes.lines();
    let mut failure_bodies = FailureBodies::default();
    // A worker with no turn coming holds no connection open
    while shard.turn(slot, || lines.close()).await {
        // The request is taken from the plan before a slot on the
        // schedule: a worker with none left to send doesn't wait for one
        let Some(warmup) = shard.control.claim() else {
            // The last request of the plan is out: tell every shard
            shard.control.drain();
            break;
        };
        let slot = shard.control.pace();
        if let Some(slot) = slot.filter(|s| !s.wait.is_zero()) {
            if !shard.control.wait_for(slot.wait).await {
                shard.control.unclaim(warmup);
                break;
            }
        }
        let Some(warmup) = shard.control.recheck(warmup) else {
            shard.control.drain();
            break;
        };
        let mut stats = send_one(&shard, &mut lines, &mut failure_bodies).await;
        stats.warmup = warmup;
        stats.waited = slot.map(|s| s.late);
        if shard.tx.send(Report::of(stats, &shard.control)).is_err() {
            break;
        }
    }
}

/// One user of a flow: the steps in order with its own values, over and
/// over. A step that fails (no response, a status other than expected, a
/// capture that finds nothing) ends the chain; the next starts clean.
async fn flow_worker(shard: Arc<Shard>, slot: usize) {
    let flow = shard
        .shared
        .flow
        .as_ref()
        .expect("a flow worker has a flow");
    let mut vars = std::collections::HashMap::new();
    // The steps' connections, one per origin met, kept from step to step
    // and chain to chain
    let mut lines = direct::Lines::growing();
    let mut origins = Vec::new();
    'chains: while shard.turn(slot, || lines.close()).await {
        let Some(mut warmup) = shard.control.claim() else {
            shard.control.drain();
            break;
        };
        vars.clear();
        vars.extend(flow.vars.iter().cloned());
        // `--vars`: the next row, over the flow's own values
        if let Some(rows) = &flow.rows {
            let turn = shard.shared.next.fetch_add(1, Ordering::Relaxed);
            vars.extend(rows.row(turn).map(|(n, v)| (n.to_string(), v.to_string())));
        }
        for (index, step) in flow.steps.iter().enumerate() {
            // A chain that has started gets to finish when the plan ends;
            // a pause holds it between steps, a stop ends it
            if index > 0 && !shard.between_steps().await {
                break 'chains;
            }
            // `--rate` paces every request, steps included. A chain not
            // yet begun when the run ends gives its turn back.
            let slot = shard.control.pace();
            if let Some(wait) = slot.map(|s| s.wait).filter(|w| !w.is_zero()) {
                match index {
                    0 if !shard.control.wait_for(wait).await => {
                        shard.control.unclaim(warmup);
                        break 'chains;
                    }
                    0 => {}
                    _ => tokio::time::sleep(wait).await,
                }
            }
            if index == 0 {
                let Some(now) = shard.control.recheck(warmup) else {
                    shard.control.drain();
                    break 'chains;
                };
                warmup = now;
            }
            let (mut stats, ok) = send_step(
                &shard,
                step,
                index as u16,
                &mut vars,
                &mut lines,
                &mut origins,
            )
            .await;
            // A chain begun in the warm-up is the warm-up's, every step of it
            stats.warmup = warmup;
            stats.waited = slot.map(|s| s.late);
            if shard.tx.send(Report::of(stats, &shard.control)).is_err() {
                break 'chains;
            }
            if !ok {
                break;
            }
        }
    }
}

/// One step of a chain; false when the chain can't go on. It goes on
/// the direct path when it can, over the worker's connection to its
/// origin, as a plain run's requests do.
async fn send_step(
    shard: &Shard,
    step: &crate::flow::Step,
    index: u16,
    vars: &mut std::collections::HashMap<String, String>,
    lines: &mut direct::Lines,
    origins: &mut Vec<Arc<direct::Origin>>,
) -> (ResponseStats, bool) {
    let shared = &shard.shared;
    let request = match step.build(vars) {
        Ok(request) => request,
        Err(why) => {
            let mut stats = ResponseStats {
                endpoint: index,
                ..Default::default()
            };
            stats.fail_step(format!("couldn't build the request: {why}"));
            return (stats, false);
        }
    };
    // A value captured at run time can change where a step goes, so
    // `--allow-host` is held at every step, not only before the run
    if let Err(why) = shard.sender.check_host(request.url()) {
        let mut stats = ResponseStats {
            endpoint: index,
            ..Default::default()
        };
        stats.fail_step(why.message);
        return (stats, false);
    }
    let body_cap =
        if step.captures.is_empty() && step.assertions.is_empty() && shared.assertions.is_empty() {
            0
        } else {
            crate::flow::BODY_CAP
        };
    let start = Instant::now();
    let direct = shard.sender.direct.as_deref().and_then(|setup| {
        let body = request
            .body()
            .and_then(|b| b.as_bytes())
            .unwrap_or_default();
        let route = direct::Route::of(
            setup,
            request.method(),
            request.url(),
            request.headers(),
            body,
            origins,
        )?;
        Some((setup, route))
    });
    let (mut stats, kept) = if let Some(pool) = shard.sender.h2.as_deref() {
        let body = request
            .body()
            .and_then(|b| b.as_bytes())
            .map(bytes::Bytes::copy_from_slice);
        // Boxed: a flow's worker is as large as everything it might wait on
        match Box::pin(pool.send(
            request.method(),
            request.url(),
            request.headers(),
            body.clone(),
            start,
            None,
        ))
        .await
        {
            Ok(crate::h2_load::Sent::Redirected { status, location }) => {
                let hop = Hop {
                    status,
                    location,
                    start,
                };
                let response = match follow(
                    request.method(),
                    request.url(),
                    body,
                    request.headers(),
                    pool.headers(),
                    &hop,
                ) {
                    Ok(next) => send_hop(shard, next).await,
                    Err(failure) => Err(failure),
                };
                let ttfb = start.elapsed();
                let capture = shared.previews
                    && matches!(&response, Ok(r) if shared.details.claim(!r.status().is_success()));
                let response = response.map(Answer::from);
                ResponseStats::with_body(response, start, ttfb, shared.preview(), capture, body_cap)
                    .await
            }
            sent => {
                let ttfb = start.elapsed();
                let response = sent.map(|sent| match sent {
                    crate::h2_load::Sent::Answered(response) => response,
                    crate::h2_load::Sent::Redirected { .. } => unreachable!("taken above"),
                });
                let capture = shared.previews
                    && matches!(&response, Ok(r) if shared.details.claim(!r.status.is_success()));
                let response = response.map(|r| Answer::H2(Box::new(r), request.url()));
                ResponseStats::with_body(response, start, ttfb, shared.preview(), capture, body_cap)
                    .await
            }
        }
    } else {
        match direct {
            Some((setup, route)) => match lines.send(setup, &route, start, None).await {
                Ok(direct::Sent::Redirected { status, location }) => {
                    let hop = Hop {
                        status,
                        location,
                        start,
                    };
                    let body = request
                        .body()
                        .and_then(|b| b.as_bytes())
                        .map(bytes::Bytes::copy_from_slice);
                    let response = match follow(
                        request.method(),
                        request.url(),
                        body,
                        request.headers(),
                        setup.headers(),
                        &hop,
                    ) {
                        Ok(next) => send_hop(shard, next).await,
                        Err(failure) => Err(failure),
                    };
                    let ttfb = start.elapsed();
                    let capture = shared.previews
                        && matches!(&response, Ok(r) if shared.details.claim(!r.status().is_success()));
                    let response = response.map(Answer::from);
                    ResponseStats::with_body(
                        response,
                        start,
                        ttfb,
                        shared.preview(),
                        capture,
                        body_cap,
                    )
                    .await
                }
                sent => {
                    let ttfb = start.elapsed();
                    let response = sent.map(|sent| match sent {
                        direct::Sent::Answered(response) => response,
                        direct::Sent::Redirected { .. } => unreachable!("taken above"),
                    });
                    let capture = shared.previews
                        && matches!(&response, Ok(r) if shared.details.claim(!r.status.is_success()));
                    let response = response.map(|r| Answer::Direct(r, request.url()));
                    let read = ResponseStats::with_body(
                        response,
                        start,
                        ttfb,
                        shared.preview(),
                        capture,
                        body_cap,
                    )
                    .await;
                    lines.done(setup, &route, read.0.error.is_some());
                    read
                }
            },
            None => {
                let response = match shard.sender.client() {
                    Ok(client) => client.execute(request).await.map_err(|e| Failure::from(&e)),
                    Err(failure) => Err(failure),
                };
                let ttfb = start.elapsed();
                let capture = shared.previews
                    && matches!(&response, Ok(r) if shared.details.claim(!r.status().is_success()));
                let response = response.map(Answer::from);
                ResponseStats::with_body(response, start, ttfb, shared.preview(), capture, body_cap)
                    .await
            }
        }
    };
    stats.endpoint = index;
    let Some(status) = stats.status_code else {
        return (stats, false);
    };
    let wanted = match step.expect {
        Some(code) => status.as_u16() == code,
        None => status.is_success(),
    };
    if !wanted {
        if let Some(code) = step.expect {
            stats.fail_step(format!(
                "HTTP {} where {code} was expected",
                status.as_u16()
            ));
        }
        return (stats, false);
    }
    if let Some((headers, body)) = kept {
        if let Err(why) = crate::assert::check_all(&step.assertions, &body) {
            stats.fail_step(why);
            return (stats, false);
        }
        if let Err(why) = crate::assert::check_all(&shared.assertions, &body) {
            stats.fail_step(why);
            return (stats, false);
        }
        if let Err(name) = step.capture(&headers, &body, vars) {
            stats.fail_step(format!("nothing for {{{{{name}}}}} in the response"));
            return (stats, false);
        }
    }
    (stats, true)
}

async fn send_one(
    shard: &Shard,
    lines: &mut direct::Lines,
    failure_bodies: &mut FailureBodies,
) -> ResponseStats {
    let shared = &shard.shared;
    let turn = shared.next.fetch_add(1, Ordering::Relaxed);
    let index = shared.schedule.pick(turn);
    let target = &shared.targets[index];
    let dns_times = match target.request.url.host_str() {
        // Boxed, as are the other paths a request rarely takes: a worker's
        // future is as large as everything it might be waiting on at once,
        // and there is one for every connection
        Some(host) if shared.dns.claim() => Box::pin(resolve_dns(host)).await.ok(),
        _ => None,
    };

    // `--otlp`: the trace this request goes out with
    let trace = crate::trace::propagating().map(|run| (run, crate::trace::trace_of(turn as u64)));

    if let Some(pool) = shard.sender.h2.as_deref() {
        // Boxed, as the other rare paths are: a worker's future is as large
        // as everything it might wait on, and there is one per connection
        return Box::pin(send_h2(
            shard,
            pool,
            target,
            dns_times,
            trace,
            failure_bodies,
        ))
        .await;
    }

    if let (Some(setup), Some(route)) = (&shard.sender.direct, shared.routes.get(index)) {
        let start = Instant::now();
        let sent = lines.send(setup, route, start, trace).await;
        let ttfb = start.elapsed();
        let response = match sent {
            Ok(direct::Sent::Answered(response)) => Ok(response),
            Err(failure) => Err(failure),
            // Answered with a redirect: reqwest goes on from there
            Ok(direct::Sent::Redirected { status, location }) => {
                let hop = Hop {
                    status,
                    location,
                    start,
                };
                return Box::pin(redirected(shard, target, hop, dns_times, trace)).await;
            }
        };
        let capture = shared.previews
            && matches!(&response, Ok(r) if shared.details.claim(!r.status.is_success()));
        // The verdict shows a body for each kind of failure, and takes it
        // from the first of its kind: a worker keeps a few, not the body
        // of every 503 of a target that is down
        let preview = match &response {
            Ok(r)
                if !shared.previews
                    && !r.status.is_success()
                    && !failure_bodies.wants(r.status) =>
            {
                Preview::Never
            }
            _ => shared.preview(),
        };
        let response = response.map(|r| Answer::Direct(r, &target.request.url));
        // `--assert` needs the body; `--sse` times its events as it arrives
        let body_cap = if shared.assertions.is_empty() {
            0
        } else {
            crate::flow::BODY_CAP
        };
        let (mut stats, kept) = ResponseStats::read_run(
            response, start, ttfb, dns_times, preview, capture, body_cap, shared.sse,
        )
        .await;
        if stats.error.is_none() {
            if let Some((_, body)) = kept {
                if let Err(why) = crate::assert::check_all(&shared.assertions, &body) {
                    stats.fail_step(why);
                }
            }
        }
        lines.done(setup, route, stats.error.is_some());
        stats.endpoint = target.endpoint;
        stats.trace = trace.map(|(_, trace)| trace);
        return stats;
    }
    Box::pin(pooled(shard, target, dns_times, trace)).await
}

/// `send_one` over HTTP/2
async fn send_h2(
    shard: &Shard,
    pool: &crate::h2_load::Pool,
    target: &Target,
    dns_times: Option<(Duration, Duration)>,
    trace: Option<(u64, u64)>,
    failure_bodies: &mut FailureBodies,
) -> ResponseStats {
    let shared = &shard.shared;
    let start = Instant::now();
    let sent = pool
        .send(
            &target.request.method,
            &target.request.url,
            &target.headers,
            target.request.body.clone(),
            start,
            trace,
        )
        .await;
    let ttfb = start.elapsed();
    let response = match sent {
        Ok(crate::h2_load::Sent::Answered(response)) => Ok(response),
        Err(failure) => Err(failure),
        Ok(crate::h2_load::Sent::Redirected { status, location }) => {
            let hop = Hop {
                status,
                location,
                start,
            };
            return Box::pin(redirected(shard, target, hop, dns_times, trace)).await;
        }
    };
    let capture = shared.previews
        && matches!(&response, Ok(r) if shared.details.claim(!r.status.is_success()));
    let preview = match &response {
        Ok(r) if !shared.previews && !r.status.is_success() && !failure_bodies.wants(r.status) => {
            Preview::Never
        }
        _ => shared.preview(),
    };
    let response = response.map(|r| Answer::H2(Box::new(r), &target.request.url));
    // `--assert` needs the body; `--sse` times its events as it arrives
    let body_cap = if shared.assertions.is_empty() {
        0
    } else {
        crate::flow::BODY_CAP
    };
    let (mut stats, kept) = ResponseStats::read_run(
        response, start, ttfb, dns_times, preview, capture, body_cap, shared.sse,
    )
    .await;
    if stats.error.is_none() {
        if let Some((_, body)) = kept {
            if let Err(why) = crate::assert::check_all(&shared.assertions, &body) {
                stats.fail_step(why);
            }
        }
    }
    stats.endpoint = target.endpoint;
    stats.trace = trace.map(|(_, trace)| trace);
    stats
}

/// A redirect the direct path was answered with
struct Hop {
    status: reqwest::StatusCode,
    location: String,
    /// When the request it answers began
    start: Instant,
}

/// Headers a redirect to another host doesn't carry, as reqwest has it
const SENSITIVE: [reqwest::header::HeaderName; 4] = [
    reqwest::header::AUTHORIZATION,
    reqwest::header::COOKIE,
    reqwest::header::PROXY_AUTHORIZATION,
    reqwest::header::WWW_AUTHENTICATE,
];

/// The request a redirect asks for, as reqwest's own policy would make it:
/// a 301, 302 or 303 turns anything but a GET or a HEAD into a GET without
/// a body; a 307 or a 308 keeps the method and the body. Headers that are
/// sensitive stay behind when the redirect leaves the host or the port.
fn follow(
    method: &reqwest::Method,
    from: &reqwest::Url,
    body: Option<bytes::Bytes>,
    headers: &reqwest::header::HeaderMap,
    run_headers: &reqwest::header::HeaderMap,
    hop: &Hop,
) -> Result<reqwest::Request, Failure> {
    use reqwest::header::{CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, TRANSFER_ENCODING};
    let url = from.join(&hop.location).map_err(|e| Failure {
        kind: crate::response::ErrorKind::Other,
        message: format!("redirect to {:?}: {e}", hop.location),
    })?;
    let keeps_body = matches!(hop.status.as_u16(), 307 | 308);
    let method = match method {
        m if keeps_body || *m == reqwest::Method::GET || *m == reqwest::Method::HEAD => m.clone(),
        _ => reqwest::Method::GET,
    };
    let same_origin = url.host_str() == from.host_str()
        && url.port_or_known_default() == from.port_or_known_default();
    let mut next = reqwest::Request::new(method, url);
    let all = next.headers_mut();
    // The target's own headers win over the run's, name by name
    *all = headers.clone();
    for (name, value) in run_headers {
        if !headers.contains_key(name) {
            all.append(name, value.clone());
        }
    }
    // The run's Host was for where it began
    all.remove(reqwest::header::HOST);
    if !same_origin {
        SENSITIVE.iter().for_each(|name| {
            all.remove(name);
        });
    }
    if keeps_body {
        *next.body_mut() = body.map(Into::into);
    } else {
        for name in [
            TRANSFER_ENCODING,
            CONTENT_ENCODING,
            CONTENT_TYPE,
            CONTENT_LENGTH,
        ] {
            all.remove(name);
        }
    }
    Ok(next)
}

/// A request the direct path sent and got a redirect for: the rest of the
/// way through reqwest, counted as the one request it is and timed from
/// its start
async fn redirected(
    shard: &Shard,
    target: &Target,
    hop: Hop,
    dns_times: Option<(Duration, Duration)>,
    trace: Option<(u64, u64)>,
) -> ResponseStats {
    let shared = &shard.shared;
    let r = &target.request;
    let response = match follow(
        &r.method,
        &r.url,
        r.body.clone(),
        &target.headers,
        &run_headers(shard),
        &hop,
    ) {
        Ok(mut request) => {
            if let Some((run, trace)) = trace {
                let value = crate::trace::traceparent(run, trace);
                if let Ok(value) = reqwest::header::HeaderValue::from_bytes(&value) {
                    request
                        .headers_mut()
                        .insert(crate::trace::TRACEPARENT, value);
                }
            }
            send_hop(shard, request).await
        }
        Err(failure) => Err(failure),
    };
    let ttfb = hop.start.elapsed();
    let capture = shared.previews
        && matches!(&response, Ok(r) if shared.details.claim(!r.status().is_success()));
    let response = response.map(Answer::from);
    let (mut stats, kept) = if shared.assertions.is_empty() {
        ResponseStats::from_response(
            response,
            hop.start,
            ttfb,
            dns_times,
            shared.preview(),
            capture,
        )
        .await
    } else {
        ResponseStats::with_body(
            response,
            hop.start,
            ttfb,
            shared.preview(),
            capture,
            crate::flow::BODY_CAP,
        )
        .await
    };
    if stats.error.is_none() {
        if let Some((_, body)) = kept {
            if let Err(why) = crate::assert::check_all(&shared.assertions, &body) {
                stats.fail_step(why);
            }
        }
    }
    stats.endpoint = target.endpoint;
    stats.trace = trace.map(|(_, trace)| trace);
    stats
}

/// The headers every request of the run carries, for a redirect taken on
/// by hand
fn run_headers(shard: &Shard) -> reqwest::header::HeaderMap {
    shard
        .sender
        .direct
        .as_ref()
        .map(|setup| setup.headers().clone())
        .or_else(|| shard.sender.h2.as_ref().map(|pool| pool.headers().clone()))
        .unwrap_or_default()
}

/// Send the request a redirect asked for, through reqwest, which follows
/// any further ones by its own policy
async fn send_hop(shard: &Shard, request: reqwest::Request) -> Result<reqwest::Response, Failure> {
    // `--allow-host` holds where a redirect sends it, as the client's own
    // policy does for the hops after
    shard
        .sender
        .check_host(request.url())
        .map_err(|why| Failure {
            message: format!("redirect refused: {}", why.message),
            ..why
        })?;
    match shard.sender.bare_client() {
        Ok(client) => client.execute(request).await.map_err(|e| Failure::from(&e)),
        Err(failure) => Err(failure),
    }
}

/// One request through reqwest and its connection pool: what the direct
/// path doesn't do (see `direct`)
async fn pooled(
    shard: &Shard,
    target: &Target,
    dns_times: Option<(Duration, Duration)>,
    trace: Option<(u64, u64)>,
) -> ResponseStats {
    let shared = &shard.shared;
    let start = Instant::now();
    let mut request = target.build();
    if let Some((run, trace)) = trace {
        let value = crate::trace::traceparent(run, trace);
        if let Ok(value) = reqwest::header::HeaderValue::from_bytes(&value) {
            request
                .headers_mut()
                .insert(crate::trace::TRACEPARENT, value);
        }
    }
    let response = match shard.sender.client() {
        Ok(client) => client.execute(request).await.map_err(|e| Failure::from(&e)),
        Err(failure) => Err(failure),
    };
    let ttfb = start.elapsed();
    let capture = shared.previews
        && matches!(&response, Ok(r) if shared.details.claim(!r.status().is_success()));
    let response = response.map(Answer::from);
    // `--assert` needs the body; `--sse` times its events as it arrives
    let body_cap = if shared.assertions.is_empty() {
        0
    } else {
        crate::flow::BODY_CAP
    };
    let (mut stats, kept) = ResponseStats::read_run(
        response,
        start,
        ttfb,
        dns_times,
        shared.preview(),
        capture,
        body_cap,
        shared.sse,
    )
    .await;
    if stats.error.is_none() {
        if let Some((_, body)) = kept {
            if let Err(why) = crate::assert::check_all(&shared.assertions, &body) {
                stats.fail_step(why);
            }
        }
    }
    stats.endpoint = target.endpoint;
    stats.trace = trace.map(|(_, trace)| trace);
    stats
}

impl Shared {
    /// Which responses to keep the start of
    fn preview(&self) -> Preview {
        match self.previews {
            true => Preview::Always,
            false => Preview::OfFailures,
        }
    }
}

impl Target {
    /// The request as reqwest sends it. The URL and method were parsed
    /// once, and the body's bytes are shared, so this is a few small copies.
    fn build(&self) -> reqwest::Request {
        let r = &self.request;
        let mut request = reqwest::Request::new(r.method.clone(), r.url.clone());
        if !self.headers.is_empty() {
            *request.headers_mut() = self.headers.clone();
        }
        if let Some(body) = &r.body {
            *request.body_mut() = Some(body.clone().into());
        }
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::RequestSettings;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    struct Server {
        url: String,
        /// Requests whose body was "hello"
        bodies: Arc<AtomicU64>,
        /// Requests currently being handled, and the most seen at once
        inflight: Arc<AtomicU64>,
        peak: Arc<AtomicU64>,
    }

    /// Minimal HTTP server that answers every request after `delay`
    async fn server(delay: Duration) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let bodies = Arc::new(AtomicU64::new(0));
        let inflight = Arc::new(AtomicU64::new(0));
        let peak = Arc::new(AtomicU64::new(0));
        let (seen, active, most) = (bodies.clone(), inflight.clone(), peak.clone());
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let (seen, active, most) = (seen.clone(), active.clone(), most.clone());
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    if String::from_utf8_lossy(&buf[..n]).ends_with("\r\n\r\nhello") {
                        seen.fetch_add(1, Ordering::Relaxed);
                    }
                    tokio::time::sleep(delay).await;
                    active.fetch_sub(1, Ordering::SeqCst);
                    let _ = sock
                        .write_all(
                            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
                        )
                        .await;
                });
            }
        });
        Server {
            url,
            bodies,
            inflight,
            peak,
        }
    }

    fn request(url: &str, method: &str, body: Option<&str>) -> Request {
        let settings = RequestSettings {
            insecure: false,
            timeout: 5,
            disable_compression: false,
            disable_keepalive: true,
            disable_redirects: false,
            proxy: None,
            user_agent: "pepe/test".into(),
            idle_connections: crate::request::IDLE_CONNECTIONS,
            allowed_hosts: Vec::new(),
            sse: false,
            assertions: Default::default(),
            http2: false,
            http2_max_streams: crate::h2_load::DEFAULT_MAX_STREAMS,
        };
        Request::new(
            url.into(),
            method.into(),
            body.map(|b| b.as_bytes().to_vec()),
            &[],
            settings,
        )
        .unwrap()
    }

    async fn drain(mut load: LoadHandle) -> Vec<ResponseStats> {
        let mut out = Vec::new();
        while let Some(stat) = load.recv().await {
            out.push(stat);
        }
        out
    }

    #[tokio::test]
    async fn count_plan_sends_exactly_n() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(2).unwrap().0,
            req,
            4,
            Plan::Count(25),
            true,
        );
        let results = drain(load).await;
        assert_eq!(results.len(), 25);
        assert!(results
            .iter()
            .all(|r| r.status_code.map(|s| s.as_u16()) == Some(200)));
        assert!(results.iter().all(|r| r.body_bytes == 2));
        assert!(results
            .iter()
            .all(|r| r.preview_text().as_deref() == Some("ok")));
        // A small run is captured in full
        let detail = results[0].detail.as_ref().expect("captured");
        assert_eq!(&detail.body[..], b"ok");
        assert_eq!(detail.headers.get("content-length").unwrap(), "2");
        assert!(!detail.truncated && detail.remote_addr.is_some());
        assert!(results
            .iter()
            .all(|r| r.ttfb.is_some_and(|t| t <= r.duration)));
        // DNS is sampled, not probed for every request
        let probes = results.iter().filter(|r| r.dns_times.is_some()).count();
        assert!((1..5).contains(&probes), "probes={probes}");
    }

    #[tokio::test]
    async fn every_request_can_be_kept_a_line_each() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let mut load = start(
            req.build_clients(1).unwrap().0,
            req,
            2,
            Plan::Count(30),
            false,
        );
        let path = std::env::temp_dir().join(format!("pepe-requests-{}.csv", std::process::id()));
        load.log_requests(&path, Vec::new()).unwrap();
        let mut taken = 0;
        while load.drain(|_| taken += 1) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(taken, 30);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.len(),
            31,
            "the header and a line a request, on disk once the run ended: {text}"
        );
        assert_eq!(lines[0], crate::request_log::HEADER);
        assert!(
            lines[1..].iter().all(|l| l.contains(",,200,true,")),
            "{text}"
        );
        let at: Vec<f64> = lines[1..]
            .iter()
            .map(|l| l.split(',').nth(1).unwrap().parse().unwrap())
            .collect();
        assert!(at.iter().all(|&s| (0.0..5.0).contains(&s)), "{at:?}");
    }

    /// A two-route server: /login hands out a token in JSON and a header,
    /// /me wants it back as a bearer
    async fn token_server() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    loop {
                        let mut head = Vec::new();
                        loop {
                            let n = socket.read(&mut buf).await.unwrap_or(0);
                            if n == 0 {
                                return;
                            }
                            head.extend_from_slice(&buf[..n]);
                            if head.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                        let text = String::from_utf8_lossy(&head).to_string();
                        let (status, body) = if text.starts_with("POST /login") {
                            ("200 OK", r#"{"token":"t-123","user":{"id":7}}"#)
                        } else if text.contains("authorization: Bearer t-123")
                            || text.contains("Authorization: Bearer t-123")
                        {
                            ("200 OK", r#"{"me":7}"#)
                        } else {
                            ("401 Unauthorized", "no")
                        };
                        let response = format!(
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nX-Sid: s9\r\nContent-Type: application/json\r\n\r\n{body}",
                            body.len()
                        );
                        if socket.write_all(response.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        url
    }

    #[tokio::test]
    async fn a_flow_feeds_one_step_into_the_next_and_counts_chains() {
        let url = token_server().await;
        let flow = crate::flow::parse(&format!(
            r#"
            [[step]]
            name = "login"
            method = "POST"
            url = "{url}/login"
            capture = {{ token = "json:$.token", sid = "header:X-Sid", id = "json:$.user.id" }}
            [[step]]
            name = "me"
            url = "{url}/me/{{{{id}}}}?sid={{{{sid}}}}"
            headers = ["Authorization: Bearer {{{{token}}}}"]
            "#
        ))
        .unwrap();
        let req = request(&url, "GET", None);
        let load = start_flow(
            req.build_clients(1).unwrap().0,
            flow,
            2,
            Plan::Count(5),
            false,
        );
        let results = drain(load).await;
        assert_eq!(results.len(), 10, "five chains of two steps");
        assert!(
            results
                .iter()
                .all(|r| r.status_code.is_some_and(|s| s.is_success())),
            "{results:?}"
        );
        assert_eq!(results.iter().filter(|r| r.endpoint == 1).count(), 5);

        // A capture that finds nothing fails the step and ends the chain
        let flow = crate::flow::parse(&format!(
            r#"
            [[step]]
            method = "POST"
            url = "{url}/login"
            capture = {{ token = "json:$.nope" }}
            [[step]]
            url = "{url}/me"
            headers = ["Authorization: Bearer {{{{token}}}}"]
            "#
        ))
        .unwrap();
        let req = request(&url, "GET", None);
        let load = start_flow(
            req.build_clients(1).unwrap().0,
            flow,
            1,
            Plan::Count(3),
            false,
        );
        let results = drain(load).await;
        assert_eq!(results.len(), 3, "the second step never runs");
        assert!(results
            .iter()
            .all(|r| r.endpoint == 0 && r.status_code.is_none()));
        assert_eq!(
            results[0].error_message.as_deref(),
            Some("nothing for {{token}} in the response")
        );

        // A status other than the expected one fails the step too
        let flow =
            crate::flow::parse(&format!("[[step]]\nurl = \"{url}/me\"\nexpect = 200\n")).unwrap();
        let req = request(&url, "GET", None);
        let load = start_flow(
            req.build_clients(1).unwrap().0,
            flow,
            1,
            Plan::Count(2),
            false,
        );
        let results = drain(load).await;
        assert_eq!(results.len(), 2);
        assert_eq!(
            results[0].error_message.as_deref(),
            Some("HTTP 401 where 200 was expected")
        );
    }

    /// A paced request that couldn't go out on its slot says how late it
    /// was: one connection against 30ms answers can't carry 100 a second,
    /// and each request waits longer than the one before. On time, none do.
    #[tokio::test]
    async fn a_request_that_misses_its_slot_says_how_late_it_was() {
        let srv = server(Duration::from_millis(30)).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            1,
            Plan::Count(10),
            false,
        );
        load.set_rate(Some(100.0));
        let results = drain(load).await;
        let waited: Vec<Duration> = results.iter().map(|r| r.waited.unwrap()).collect();
        assert!(waited[9] >= Duration::from_millis(150), "{waited:?}");
        assert!(
            waited.windows(2).filter(|w| w[1] > w[0]).count() >= 7,
            "{waited:?}"
        );
        let mut metrics = crate::metrics::Metrics::default();
        results.iter().for_each(|r| metrics.record(r));
        assert!(metrics.late >= 8, "{}", metrics.late);
        assert!(metrics.response_time(99.0) > metrics.percentile(99.0) * 4);

        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            4,
            Plan::Count(10),
            false,
        );
        load.set_rate(Some(50.0));
        let results = drain(load).await;
        assert!(results
            .iter()
            .all(|r| r.waited.is_some_and(|w| w < Duration::from_millis(5))));
        // Unpaced, there is no schedule to be late for
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            4,
            Plan::Count(10),
            false,
        );
        assert!(drain(load).await.iter().all(|r| r.waited.is_none()));
    }

    /// Workers that have nothing left to send don't wait for a slot first:
    /// four requests at 4/s with four workers end with the last one, not a
    /// second per worker later
    #[tokio::test]
    async fn a_paced_run_ends_with_its_last_request() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let begin = Instant::now();
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            4,
            Plan::Count(4),
            false,
        );
        load.set_rate(Some(4.0));
        let results = drain(load).await;
        let took = begin.elapsed();
        assert_eq!(results.len(), 4);
        // Slots at 0, 250, 500 and 750ms
        assert!(took >= Duration::from_millis(700), "took {took:?}");
        assert!(took < Duration::from_millis(1_300), "took {took:?}");

        // A timed run ends at its deadline, with workers asleep on slots
        // past it
        let req = request(&srv.url, "GET", None);
        let begin = Instant::now();
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            8,
            Plan::Duration(Duration::from_millis(600)),
            false,
        );
        load.set_rate(Some(2.0));
        let results = drain(load).await;
        let took = begin.elapsed();
        assert_eq!(results.len(), 2, "slots at 0 and 500ms");
        assert!(took < Duration::from_millis(1_100), "took {took:?}");
    }

    #[tokio::test]
    async fn a_rate_spreads_the_starts_and_counts_what_it_could_not_carry() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let begin = Instant::now();
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            4,
            Plan::Count(20),
            false,
        );
        load.set_rate(Some(50.0));
        assert_eq!(load.rate().map(f64::round), Some(50.0));
        let results = drain(load).await;
        let took = begin.elapsed();
        assert_eq!(results.len(), 20);
        // 19 gaps of 20ms, give or take timer slack; not the instant an
        // unpaced run of 20 would be
        assert!(took >= Duration::from_millis(300), "took {took:?}");
        assert!(took <= Duration::from_millis(1_500), "took {took:?}");

        // One worker against 30ms answers can carry ~33/s; asked for
        // 1,000/s, it falls behind within a second and the rest is missed
        let srv = server(Duration::from_millis(30)).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            1,
            Plan::Duration(Duration::from_millis(1_600)),
            false,
        );
        load.set_rate(Some(1_000.0));
        let mut rx_load = load;
        let mut n = 0;
        while rx_load.recv().await.is_some() {
            n += 1;
        }
        assert!(n < 100, "sent {n}");
        assert!(rx_load.missed() > 100, "missed {}", rx_load.missed());
    }

    #[tokio::test]
    async fn warmup_requests_are_marked_and_not_the_plans() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            2,
            Plan::Count(10),
            false,
        );
        load.set_warmup(Duration::from_millis(200));
        assert!(load.warming() && load.warmup_left().is_some());
        let results = drain(load).await;
        let warm = results.iter().filter(|r| r.warmup).count();
        assert_eq!(
            results.len() - warm,
            10,
            "the plan's ten, after the warm-up"
        );
        assert!(warm > 0, "warm-up requests were sent");

        // A timed run's clock starts after the warm-up
        let req = request(&srv.url, "GET", None);
        let begin = Instant::now();
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            1,
            Plan::Duration(Duration::from_millis(200)),
            false,
        );
        load.set_warmup(Duration::from_millis(200));
        let results = drain(load).await;
        assert!(
            begin.elapsed() >= Duration::from_millis(390),
            "{:?}",
            begin.elapsed()
        );
        assert!(results.iter().any(|r| r.warmup) && results.iter().any(|r| !r.warmup));
    }

    #[tokio::test]
    async fn duration_plan_stops_on_time() {
        let srv = server(Duration::from_millis(5)).await;
        let req = request(&srv.url, "GET", None);
        let begin = Instant::now();
        let load = start(
            req.build_clients(2).unwrap().0,
            req,
            2,
            Plan::Duration(Duration::from_millis(300)),
            false,
        );
        let results = drain(load).await;
        assert!(!results.is_empty());
        assert!(
            begin.elapsed() < Duration::from_secs(2),
            "took {:?}",
            begin.elapsed()
        );
    }

    #[tokio::test]
    async fn stop_cancels_in_flight_requests() {
        // Server never answers in time, so only stop() can end the run
        let srv = server(Duration::from_secs(30)).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(2).unwrap().0,
            req,
            4,
            Plan::Count(1000),
            false,
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        load.stop();
        let begin = Instant::now();
        let results = tokio::time::timeout(Duration::from_secs(2), drain(load)).await;
        assert!(
            results.is_ok(),
            "channel should close promptly after stop()"
        );
        assert!(begin.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn body_is_sent_for_put_and_patch() {
        let srv = server(Duration::ZERO).await;
        for method in ["POST", "PUT", "PATCH"] {
            let req = request(&srv.url, method, Some("hello"));
            drain(start(
                req.build_clients(2).unwrap().0,
                req,
                1,
                Plan::Count(1),
                false,
            ))
            .await;
        }
        assert_eq!(srv.bodies.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn one_shard_unless_asked_and_never_more_than_workers() {
        let fixed = |n| Some(ThreadCount::Fixed(n));
        assert_eq!(shards(1, None), 1.into());
        assert_eq!(shards(100_000, None), 1.into());
        assert_eq!(shards(100_000, fixed(16)), 16.into(), "--threads wins");
        assert_eq!(
            shards(3, fixed(16)),
            3.into(),
            "never more shards than workers"
        );
        assert_eq!(shards(10, fixed(0)), 1.into());
        // auto starts with one and may reach the cores, or the workers
        let cores = std::thread::available_parallelism().unwrap().get();
        let auto = shards(100_000, Some(ThreadCount::Auto));
        assert_eq!((auto.start, auto.most), (1, cores));
        assert_eq!(shards(1, Some(ThreadCount::Auto)), 1.into());
    }

    #[test]
    fn threads_are_a_number_or_auto() {
        assert_eq!("auto".parse(), Ok(ThreadCount::Auto));
        assert_eq!(" 4 ".parse(), Ok(ThreadCount::Fixed(4)));
        assert!("0".parse::<ThreadCount>().is_err());
        assert!("many".parse::<ThreadCount>().is_err());
        assert_eq!(ThreadCount::Auto.to_string(), "auto");
        assert_eq!(ThreadCount::Fixed(3).to_string(), "3");
    }

    /// A paused run with `most` shards, one of them sending, for stepping
    /// `--threads auto` by hand
    async fn growing(most: usize) -> (Server, LoadHandle) {
        let srv = server(Duration::from_millis(20)).await;
        let req = request(&srv.url, "GET", None);
        let senders = Senders {
            list: req.build_clients(most).unwrap().0.list,
            start: 1,
        };
        let plan = Plan::Duration(Duration::from_secs(30));
        let load = start(senders, req, 6, plan, false);
        assert_eq!(load.threads(), 1);
        assert!(load.can_grow());
        (srv, load)
    }

    /// Shard `shard` measured `busy`, and the run sent `rate` a second
    fn step(load: &LoadHandle, shard: usize, busy: u8, rate: f64) {
        let c = &load.control;
        c.busy[shard].store(busy, Ordering::Relaxed);
        c.consider(&mut c.growth.lock().unwrap(), rate);
    }

    #[tokio::test]
    async fn a_shard_is_added_while_they_are_all_busy_and_it_pays() {
        let (srv, load) = growing(3).await;
        // Not busy, not grown
        step(&load, 0, 40, 100.0);
        assert_eq!(load.threads(), 1);
        // Busy: a second shard
        step(&load, 0, 97, 100.0);
        assert_eq!(load.threads(), 2);
        // It nearly doubled the rate, so it stays; it hasn't measured
        // yet, so nothing more is added
        step(&load, 0, 99, 190.0);
        assert_eq!(load.threads(), 2);
        // Both busy: the third and last, which pays too
        step(&load, 1, 95, 190.0);
        assert_eq!(load.threads(), 3);
        assert!(load.can_grow(), "until the third has shown its worth");
        step(&load, 2, 99, 270.0);
        assert_eq!(load.threads(), 3);
        assert_eq!(load.thread_limit(), Some(ThreadLimit::Cores));
        assert!(!load.can_grow());
        // Every shard takes its share of the six workers, once the requests
        // the first shard sent while it still had more of them are answered
        tokio::time::sleep(Duration::from_millis(200)).await;
        srv.peak.store(0, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(srv.peak.load(Ordering::SeqCst), 6);
        load.stop();
        drain(load).await;
    }

    #[tokio::test]
    async fn a_shard_that_sends_no_more_is_taken_back() {
        let (srv, load) = growing(4).await;
        step(&load, 0, 97, 100.0);
        assert_eq!(load.threads(), 2);
        // A fifth more for a whole thread: the machine is the limit
        step(&load, 0, 97, 120.0);
        assert_eq!(load.threads(), 1);
        assert_eq!(load.thread_limit(), Some(ThreadLimit::NoGain));
        // ... and that was the last attempt
        step(&load, 0, 99, 120.0);
        assert_eq!(load.threads(), 1);
        assert!(!load.can_grow());
        // The six workers are the first shard's again. Watched for a
        // while: at any one instant a worker may be between requests.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut most = 0;
        for _ in 0..30 {
            most = most.max(srv.inflight.load(Ordering::SeqCst));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(most, 6);
        load.stop();
        drain(load).await;
    }

    #[tokio::test]
    async fn a_fixed_number_of_threads_never_grows() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let clients = req.build_clients(2).unwrap().0;
        let load = start(clients, req, 4, Plan::Count(4), false);
        assert_eq!((load.threads(), load.can_grow()), (2, false));
        step(&load, 0, 99, 100.0);
        step(&load, 1, 99, 100.0);
        assert_eq!((load.threads(), load.thread_limit()), (2, None));
        drain(load).await;
    }

    #[tokio::test]
    async fn a_run_ends_with_shards_that_never_started() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let senders = Senders {
            list: req.build_clients(4).unwrap().0.list,
            start: 1,
        };
        let load = start(senders, req, 4, Plan::Count(10), false);
        // The channel closes although three shards still held a sender
        assert_eq!(drain(load).await.len(), 10);
    }

    #[tokio::test]
    async fn busy_is_measured_once_the_run_has_gone_a_second() {
        let srv = server(Duration::ZERO).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(1).unwrap().0,
            req,
            2,
            Plan::Duration(Duration::from_millis(1_300)),
            false,
        );
        assert_eq!((load.threads(), load.busy()), (1, None));
        tokio::time::sleep(Duration::from_millis(1_150)).await;
        if cfg!(unix) {
            assert!(load.busy().is_some(), "measured after a second");
        }
        drain(load).await;
    }

    #[test]
    fn detail_sampling_spreads_over_the_second() {
        let sampler = Sampler::default();
        // First second: nothing known yet, keep up to the limit
        let kept = (0..3_000).filter(|_| sampler.claim()).count();
        assert_eq!(kept, DETAILS_PER_SECOND as usize);
        // Next second, sized from 3,000/s: one in three, all through it
        sampler.roll();
        let picks: Vec<usize> = (0..3_000).filter(|_| sampler.claim()).collect();
        assert_eq!(picks.len(), 1_000);
        assert_eq!(
            *picks.last().unwrap(),
            2_997,
            "reaches the end of the second"
        );
        // A quiet second: every response kept
        sampler.roll();
        sampler.roll();
        assert!((0..10).all(|_| sampler.claim()));
    }

    #[test]
    fn failures_have_their_own_budget() {
        let budget = DetailBudget::new();
        for _ in 0..5_000 {
            budget.claim(false);
        }
        assert!(budget.claim(true));
    }

    #[test]
    fn schedule_follows_weights_and_spreads_them() {
        let target = |weight| Target {
            request: request("http://x/", "GET", None),
            headers: Default::default(),
            endpoint: 0,
            weight,
        };
        let order = |s: &Schedule, n: usize| (0..n).map(|t| s.pick(t)).collect::<Vec<_>>();
        let three_to_one = Schedule::new(&[target(3), target(1)]);
        assert_eq!(
            order(&three_to_one, 8),
            [0, 1, 0, 0, 0, 1, 0, 0],
            "three to one, spread out"
        );
        let alike = Schedule::new(&[target(1), target(1), target(1)]);
        assert_eq!(order(&alike, 4), [0, 1, 2, 0]);
        // Huge weights keep their proportion
        let huge = Schedule::new(&[target(900_000), target(100_000)]);
        let share = order(&huge, 10_000).iter().filter(|&&i| i == 0).count() as f64 / 10_000.0;
        assert!((0.899..=0.901).contains(&share), "{share}");
    }

    /// A replayed log: one URL with nearly all of the traffic and
    /// thousands seen once. Each gets its share; none is rounded up to a
    /// slot of its own, which once sent the busy URL less than half.
    #[test]
    fn rare_targets_dont_take_the_busy_ones_share() {
        let target = |weight| Target {
            request: request("http://x/", "GET", None),
            headers: Default::default(),
            endpoint: 0,
            weight,
        };
        let mut targets = vec![target(994_801)];
        targets.extend((0..4_999).map(|_| target(1)));
        let schedule = Schedule::new(&targets);
        let turns = 200_000;
        let hot = (0..turns).filter(|&t| schedule.pick(t) == 0).count();
        let share = hot as f64 / turns as f64;
        assert!((0.994..=0.996).contains(&share), "{share}");
        // Spread out: never two rare ones in a row this early
        assert!((0..1_000).all(|t| schedule.pick(t) == 0 || schedule.pick(t + 1) == 0));
    }

    #[tokio::test]
    async fn targets_are_mixed_by_weight_and_tagged() {
        let srv = server(Duration::ZERO).await;
        let target = |path: &str, endpoint: u16, weight: u32| {
            let req = request(&format!("{}{path}", srv.url), "GET", None);
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert("x-endpoint", endpoint.to_string().parse().unwrap());
            Target {
                request: req,
                headers,
                endpoint,
                weight,
            }
        };
        let client = request(&srv.url, "GET", None).build_clients(2).unwrap().0;
        let load = start_targets(
            client,
            vec![target("a", 0, 3), target("b", 1, 1)],
            2,
            Plan::Count(40),
            false,
        );
        let results = drain(load).await;
        let count = |e| results.iter().filter(|r| r.endpoint == e).count();
        assert_eq!((count(0), count(1)), (30, 10));
    }

    #[tokio::test]
    async fn pausing_a_duration_run_extends_it() {
        let srv = server(Duration::from_millis(5)).await;
        let req = request(&srv.url, "GET", None);
        let begin = Instant::now();
        let load = start(
            req.build_clients(2).unwrap().0,
            req,
            2,
            Plan::Duration(Duration::from_millis(400)),
            false,
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        load.set_paused(true);
        // Paused past the original deadline: nothing ends the run
        tokio::time::sleep(Duration::from_millis(500)).await;
        let held = load.sent();
        load.set_paused(false);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(load.sent() > held, "still sending after the pause");
        let results = drain(load).await;
        // 400ms of sending plus the 500ms pause, give or take
        let took = begin.elapsed();
        assert!(took >= Duration::from_millis(850), "took {took:?}");
        assert!(took < Duration::from_millis(1_500), "took {took:?}");
        assert!(!results.is_empty());
    }

    #[tokio::test]
    async fn concurrency_can_change_mid_run() {
        let srv = server(Duration::from_millis(40)).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(2).unwrap().0,
            req,
            2,
            Plan::Count(10_000),
            false,
        );

        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(srv.peak.load(Ordering::SeqCst), 2);

        assert_eq!(load.set_concurrency(6), 6);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(srv.peak.load(Ordering::SeqCst), 6);

        // Lowering waits for in-flight requests, then holds the new limit
        load.set_concurrency(1);
        tokio::time::sleep(Duration::from_millis(150)).await;
        srv.peak.store(0, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(srv.peak.load(Ordering::SeqCst), 1);
        assert_eq!(load.concurrency(), 1);

        assert_eq!(load.set_concurrency(0), 1, "clamped to at least one");
    }

    #[tokio::test]
    async fn pause_holds_new_requests_until_resumed() {
        let srv = server(Duration::from_millis(5)).await;
        let req = request(&srv.url, "GET", None);
        let load = start(
            req.build_clients(2).unwrap().0,
            req,
            2,
            Plan::Count(10_000),
            false,
        );
        tokio::time::sleep(Duration::from_millis(50)).await;

        load.set_paused(true);
        assert!(load.is_paused());
        tokio::time::sleep(Duration::from_millis(50)).await;
        let held = load.sent();
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(load.sent(), held, "nothing sent while paused");
        assert_eq!(srv.inflight.load(Ordering::SeqCst), 0);

        load.set_paused(false);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(load.sent() > held);
    }
}
