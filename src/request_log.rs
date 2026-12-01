//! `--requests-csv FILE`: every request of a run on a line of its own, for
//! a spreadsheet or a notebook. Written as results are collected, through
//! a buffer, so a run of millions of requests holds none of them.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::response::ResponseStats;

pub const HEADER: &str =
    "time,at_s,endpoint,status,ok,latency_ms,ttfb_ms,download_ms,dns_ms,waited_ms,bytes,error";

/// Where the lines go, and what to call each endpoint
pub struct RequestLog {
    out: BufWriter<Box<dyn Write + Send>>,
    /// The wall clock when the load's clock read zero, in milliseconds
    epoch_ms: i128,
    /// The endpoints' or steps' names, by their number; none for a plain run
    names: Vec<String>,
    /// A line is made here and written whole, the same buffer every time
    line: String,
    broken: bool,
}

impl RequestLog {
    /// A log into `path`, its header written. `since` is how long ago the
    /// load's clock started.
    pub fn create(path: &Path, since: Duration, names: Vec<String>) -> std::io::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let file = File::create(path)?;
        Ok(Self::to(Box::new(file), since, names))
    }

    fn to(out: Box<dyn Write + Send>, since: Duration, names: Vec<String>) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut log = Self {
            out: BufWriter::with_capacity(1 << 16, out),
            epoch_ms: now.as_millis() as i128 - since.as_millis() as i128,
            names,
            line: String::with_capacity(160),
            broken: false,
        };
        log.put(HEADER);
        log
    }

    fn put(&mut self, line: &str) {
        if self.broken {
            return;
        }
        if let Err(e) = self
            .out
            .write_all(line.as_bytes())
            .and_then(|()| self.out.write_all(b"\n"))
        {
            // Said once; the run goes on without its lines
            eprintln!("--requests-csv: couldn't write: {e}");
            self.broken = true;
        }
    }

    /// One request, which went out `started` on the load's clock
    pub fn write(&mut self, stat: &ResponseStats, started: Duration) {
        if stat.warmup {
            return;
        }
        use std::fmt::Write as _;
        let mut line = std::mem::take(&mut self.line);
        line.clear();
        let wall = self.epoch_ms + started.as_millis() as i128;
        let c = crate::logs::civil(wall.div_euclid(1000) as i64);
        let ms = |d: Duration| d.as_secs_f64() * 1e3;
        let _ = write!(
            line,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z,{:.6},",
            c.year,
            c.month,
            c.day,
            c.hour,
            c.minute,
            c.second,
            wall.rem_euclid(1000),
            started.as_secs_f64()
        );
        if let Some(name) = self.names.get(usize::from(stat.endpoint)) {
            field(&mut line, name);
        }
        line.push(',');
        if let Some(code) = stat.status_code {
            let _ = write!(line, "{}", code.as_u16());
        }
        let ok = stat.status_code.is_some_and(|c| c.is_success());
        let _ = write!(line, ",{ok},{:.3},", ms(stat.duration));
        if let Some(ttfb) = stat.ttfb {
            let _ = write!(
                line,
                "{:.3},{:.3}",
                ms(ttfb),
                ms(stat.duration.saturating_sub(ttfb))
            );
        } else {
            line.push(',');
        }
        line.push(',');
        if let Some((lookup, _)) = stat.dns_times {
            let _ = write!(line, "{:.3}", ms(lookup));
        }
        line.push(',');
        if let Some(waited) = stat.waited {
            let _ = write!(line, "{:.3}", ms(waited));
        }
        let _ = write!(line, ",{},", stat.body_bytes);
        if let Some(cause) = stat.failure_cause() {
            field(&mut line, &cause);
        }
        self.put(&line);
        self.line = line;
    }

    /// Everything written so far, on disk
    pub fn flush(&mut self) {
        if !self.broken {
            if let Err(e) = self.out.flush() {
                eprintln!("--requests-csv: couldn't write: {e}");
                self.broken = true;
            }
        }
    }
}

impl Drop for RequestLog {
    fn drop(&mut self) {
        self.flush();
    }
}

/// A CSV field, quoted when it has to be, on one line
fn field(line: &mut String, text: &str) {
    if text.contains([',', '"', '\n', '\r']) {
        line.push('"');
        for c in text.chars() {
            match c {
                '"' => line.push_str("\"\""),
                '\n' | '\r' => line.push(' '),
                c => line.push(c),
            }
        }
        line.push('"');
    } else {
        line.push_str(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_request_a_line() {
        let out = Shared::default();
        let mut log = RequestLog::to(
            Box::new(out.clone()),
            Duration::ZERO,
            vec!["login".into(), "GET /a,b".into()],
        );
        log.epoch_ms = 1_767_225_600_000; // 2026-01-01T00:00:00Z
        log.write(
            &ResponseStats {
                duration: Duration::from_millis(12),
                ttfb: Some(Duration::from_millis(10)),
                status_code: Some(reqwest::StatusCode::OK),
                body_bytes: 512,
                ..Default::default()
            },
            Duration::from_millis(1500),
        );
        log.write(
            &ResponseStats {
                duration: Duration::from_millis(30),
                status_code: Some(reqwest::StatusCode::SERVICE_UNAVAILABLE),
                ttfb: Some(Duration::from_millis(29)),
                endpoint: 1,
                waited: Some(Duration::from_micros(2500)),
                ..Default::default()
            },
            Duration::from_millis(2970),
        );
        log.write(
            &ResponseStats {
                duration: Duration::from_millis(5),
                error_message: Some("Connection refused, \"os error 61\"".into()),
                ..Default::default()
            },
            Duration::from_millis(3995),
        );
        log.write(
            &ResponseStats {
                warmup: true,
                ..Default::default()
            },
            Duration::from_secs(4),
        );
        log.flush();
        let text = String::from_utf8(out.0.lock().unwrap().clone()).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], HEADER);
        assert_eq!(
            lines[1],
            "2026-01-01T00:00:01.500Z,1.500000,login,200,true,12.000,10.000,2.000,,,512,"
        );
        assert_eq!(
            lines[2],
            "2026-01-01T00:00:02.970Z,2.970000,\"GET /a,b\",503,false,30.000,29.000,1.000,,2.500,0,HTTP 503",
        );
        assert_eq!(
            lines[3],
            "2026-01-01T00:00:03.995Z,3.995000,login,,false,5.000,,,,,0,\"Connection refused, \"\"os error 61\"\"\"",
        );
        assert_eq!(lines.len(), 4, "the warm-up isn't the run's: {text}");
        assert_eq!(
            lines[1].matches(',').count(),
            HEADER.matches(',').count(),
            "a field for every column"
        );
    }
}
