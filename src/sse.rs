//! Streaming and Server-Sent Events (`--sse`): incremental event parser and
//! latency tracking for SSE and chunked streaming endpoints (time to first
//! event, inter-event latency, and event throughput).

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::metrics::Histogram;

/// Per-response streaming measurements captured while reading body chunks
#[derive(Debug, Clone, Default)]
pub struct StreamStats {
    pub events: u64,
    pub ttfe: Option<Duration>,
    /// Inter-event intervals in microseconds
    pub inter_event_us: Vec<u64>,
}

/// Incremental SSE event parser for a single HTTP response stream.
/// Recognizes standard SSE events separated by blank lines (`\n\n` or `\r\n\r\n`)
/// carrying at least one `data:` field. If no SSE `data:` framing is seen,
/// falls back to counting non-empty chunks on finish.
pub struct SseParser {
    start: Instant,
    first_event: Option<Instant>,
    last_event: Option<Instant>,
    events: u64,
    inter_event_us: Vec<u64>,
    // Fallback chunk tracking when the stream has no SSE `data:` framing
    chunk_first: Option<Instant>,
    chunk_last: Option<Instant>,
    chunks: u64,
    chunk_itl_us: Vec<u64>,
    // Line buffer state
    line: Vec<u8>,
    has_data: bool,
}

impl SseParser {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            first_event: None,
            last_event: None,
            events: 0,
            inter_event_us: Vec::new(),
            chunk_first: None,
            chunk_last: None,
            chunks: 0,
            chunk_itl_us: Vec::new(),
            line: Vec::new(),
            has_data: false,
        }
    }

    pub fn feed(&mut self, chunk: &[u8], now: Instant) {
        if chunk.is_empty() {
            return;
        }
        self.chunks += 1;
        if self.chunk_first.is_none() {
            self.chunk_first = Some(now);
        } else if let Some(prev) = self.chunk_last {
            self.chunk_itl_us
                .push(now.saturating_duration_since(prev).as_micros() as u64);
        }
        self.chunk_last = Some(now);

        for &b in chunk {
            if b == b'\n' {
                if self.line.last() == Some(&b'\r') {
                    self.line.pop();
                }
                self.finish_line(now);
                self.line.clear();
            } else if self.line.len() < 64 * 1024 {
                self.line.push(b);
            }
        }
    }

    fn finish_line(&mut self, now: Instant) {
        if self.line.is_empty() {
            if self.has_data {
                self.record_event(now);
                self.has_data = false;
            }
            return;
        }
        if self.line.starts_with(b"data:") || self.line == b"data" {
            self.has_data = true;
        }
    }

    fn record_event(&mut self, now: Instant) {
        self.events += 1;
        if self.first_event.is_none() {
            self.first_event = Some(now);
        } else if let Some(prev) = self.last_event {
            self.inter_event_us
                .push(now.saturating_duration_since(prev).as_micros() as u64);
        }
        self.last_event = Some(now);
    }

    pub fn finish(mut self, now: Instant) -> StreamStats {
        if !self.line.is_empty() {
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            self.finish_line(now);
            self.line.clear();
        }
        if self.has_data {
            self.record_event(now);
            self.has_data = false;
        }

        if self.events > 0 {
            StreamStats {
                events: self.events,
                ttfe: self
                    .first_event
                    .map(|t| t.saturating_duration_since(self.start)),
                inter_event_us: self.inter_event_us,
            }
        } else {
            StreamStats {
                events: self.chunks,
                ttfe: self
                    .chunk_first
                    .map(|t| t.saturating_duration_since(self.start)),
                inter_event_us: self.chunk_itl_us,
            }
        }
    }
}

/// Run-wide streaming metrics accumulated across all completed responses
#[derive(Debug, Default, Clone)]
pub struct SseMetrics {
    pub streams: u64,
    pub total_events: u64,
    pub ttfe: Histogram,
    pub inter_event: Histogram,
}

impl SseMetrics {
    pub fn record(&mut self, stats: &StreamStats) {
        self.streams += 1;
        self.total_events += stats.events;
        if let Some(ttfe) = stats.ttfe {
            self.ttfe.record(ttfe.as_micros() as u64);
        }
        for &us in &stats.inter_event_us {
            self.inter_event.record(us);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhaseSummary {
    pub median_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StreamingReport {
    pub total_events: u64,
    pub events_per_second: f64,
    pub events_per_request: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttfe_ms: Option<PhaseSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inter_event_ms: Option<PhaseSummary>,
}

impl SseMetrics {
    pub fn report(&self, elapsed_secs: f64) -> Option<StreamingReport> {
        if self.streams == 0 {
            return None;
        }
        let phase = |h: &Histogram| -> Option<PhaseSummary> {
            if h.count() == 0 {
                return None;
            }
            Some(PhaseSummary {
                median_ms: round3(h.percentile(50.0) as f64 / 1000.0),
                p95_ms: round3(h.percentile(95.0) as f64 / 1000.0),
                p99_ms: round3(h.percentile(99.0) as f64 / 1000.0),
            })
        };
        let eps = if elapsed_secs > 0.0 {
            self.total_events as f64 / elapsed_secs
        } else {
            0.0
        };
        Some(StreamingReport {
            total_events: self.total_events,
            events_per_second: round3(eps),
            events_per_request: round3(self.total_events as f64 / self.streams as f64),
            ttfe_ms: phase(&self.ttfe),
            inter_event_ms: phase(&self.inter_event),
        })
    }
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sse_events_across_chunks_and_tracks_timing() {
        let start = Instant::now();
        let mut parser = SseParser::new(start);
        let t1 = start + Duration::from_millis(25);
        let t2 = start + Duration::from_millis(45);
        let t3 = start + Duration::from_millis(75);

        parser.feed(b": keepalive\n\ndata: hello\n\n", t1);
        parser.feed(b"event: delta\ndata: wor", t2);
        parser.feed(b"ld\n\ndata: done\r\n\r\n", t3);

        let stats = parser.finish(t3);
        assert_eq!(stats.events, 3);
        assert_eq!(stats.ttfe, Some(Duration::from_millis(25)));
        assert_eq!(stats.inter_event_us, vec![50_000, 0]);
    }

    #[test]
    fn falls_back_to_chunk_timing_for_non_sse_streams() {
        let start = Instant::now();
        let mut parser = SseParser::new(start);
        let t1 = start + Duration::from_millis(10);
        let t2 = start + Duration::from_millis(30);

        parser.feed(b"chunk-1", t1);
        parser.feed(b"chunk-2", t2);

        let stats = parser.finish(t2);
        assert_eq!(stats.events, 2);
        assert_eq!(stats.ttfe, Some(Duration::from_millis(10)));
        assert_eq!(stats.inter_event_us, vec![20_000]);
    }

    #[test]
    fn aggregates_streaming_report() {
        let mut metrics = SseMetrics::default();
        metrics.record(&StreamStats {
            events: 5,
            ttfe: Some(Duration::from_millis(20)),
            inter_event_us: vec![10_000, 10_000, 10_000, 10_000],
        });
        let report = metrics.report(2.0).unwrap();
        assert_eq!(report.total_events, 5);
        assert_eq!(report.events_per_second, 2.5);
        assert_eq!(report.events_per_request, 5.0);
        assert!(report.ttfe_ms.is_some());
        assert!(report.inter_event_ms.is_some());
    }
}
