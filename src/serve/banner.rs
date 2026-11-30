//! What `pepe logs --serve` leaves on the terminal: Pepe and the title,
//! the links that open the page, and one line kept current while it is
//! served. The page is the screen; this only says where it is.

use std::io::{stderr, IsTerminal, Write};
use std::net::SocketAddr;

use super::logs::Way;
use crate::ui::format;
use crate::ui::mascot::{self, Mood};

/// Colour on stderr: a terminal, and `NO_COLOR` not set
fn colorful() -> bool {
    stderr().is_terminal() && !crate::ui::theme::no_color()
}

fn paint(code: &str, text: &str) -> String {
    match colorful() {
        true => format!("\x1b[{code}m{text}\x1b[0m"),
        false => text.to_string(),
    }
}
fn ember(t: &str) -> String {
    paint("38;2;255;138;61", t)
}
fn good(t: &str) -> String {
    paint("38;2;156;207;106", t)
}
fn warn(t: &str) -> String {
    paint("38;2;250;204;21", t)
}
fn faint(t: &str) -> String {
    paint("38;2;156;138;126", t)
}
fn bold(t: &str) -> String {
    paint("1", t)
}

/// A link a terminal can click, its text the whole link so it still copies
fn clickable(url: &str, text: String) -> String {
    match colorful() {
        true => format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\"),
        false => text,
    }
}

/// An interface no one opens a page from: a container's bridge, a VM's
/// or a VPN's tunnel on a Mac. Said in one line, not a link each
fn bridge(name: &str) -> bool {
    const BRIDGES: [&str; 19] = [
        "docker", "br-", "veth", "virbr", "cni", "flannel", "cali", "vxlan", "lxc", "lxd",
        "podman", "vmnet", "vboxnet", "bridge", "utun", "awdl", "llw", "anpi", "ap1",
    ];
    BRIDGES.iter().any(|b| name.starts_with(b))
}

/// The banner: Pepe beside the title, the links, a word on the token
pub fn links(name: &str, addr: SocketAddr, ways: &[Way], opened: bool) -> String {
    let mut out = String::from("\n");
    let title = [
        String::new(),
        format!("{} {}", bold("pepe logs"), faint(&format!("· {name}"))),
        ember("live in the browser"),
        faint(match opened {
            true => "opened in your browser; ctrl-c stops",
            false => "open a link below; ctrl-c stops",
        }),
    ];
    let face = if colorful() {
        mascot::ansi(Mood::Happy)
    } else {
        Vec::new()
    };
    if face.is_empty() {
        for line in title.iter().skip(1) {
            out.push_str(&format!("  {line}\n"));
        }
    } else {
        for (i, row) in face.iter().enumerate() {
            let line = title.get(i).map_or("", String::as_str);
            out.push_str(&format!("  {row}   {line}\n").replace(" \n", "\n"));
        }
    }
    out.push('\n');

    // The first is this machine's, always shown
    let (bridges, mut shown): (Vec<&Way>, Vec<&Way>) =
        ways.iter().skip(1).partition(|w| bridge(&w.from));
    shown.splice(0..0, ways.first());
    let wide = shown.iter().map(|w| w.link.len()).max().unwrap_or(0);
    for (i, way) in shown.iter().enumerate() {
        let (mark, link) = match i {
            0 => (ember("➜"), bold(&ember(&way.link))),
            _ => (" ".into(), ember(&way.link)),
        };
        let pad = " ".repeat(wide - way.link.len());
        out.push_str(&format!(
            "  {mark} {}{pad}   {}\n",
            clickable(&way.link, link),
            faint(&way.from)
        ));
    }
    if !bridges.is_empty() {
        let names: Vec<&str> = bridges.iter().map(|w| w.from.as_str()).collect();
        let list = match names.len() {
            1..=3 => names.join(", "),
            _ => format!("{}, …", names[..2].join(", ")),
        };
        out.push_str(&format!(
            "    {}\n",
            faint(&format!(
                "+ {} bridge{} ({list}), same port and token",
                names.len(),
                if names.len() == 1 { "" } else { "s" }
            ))
        ));
    }
    if !addr.ip().is_loopback() {
        // Off loopback the token is all that keeps the log's addresses and
        // paths to those who have it: said, not refused
        out.push_str(&format!(
            "\n  {} {}\n",
            warn("▲"),
            faint("other machines can reach it: the token in the link is what keeps the logs to those who have it")
        ));
    }
    out.push('\n');
    out
}

/// The line kept current under the links while the page is served
#[derive(Default)]
pub struct Live {
    frame: usize,
    drawn: bool,
}

impl Live {
    pub fn draw(&mut self, lines: u64, requests: u64, viewers: usize) {
        const PULSE: [&str; 4] = ["●", "●", "◉", "○"];
        self.frame = (self.frame + 1) % PULSE.len();
        let watching = match viewers {
            0 => faint("no page open"),
            1 => good("1 page open"),
            n => good(&format!("{n} pages open")),
        };
        let line = format!(
            "  {} {} {} {} {} {}",
            good(PULSE[self.frame]),
            bold("live"),
            faint(&format!(
                "· {} lines · {} requests ·",
                format::compact(lines as f64),
                format::compact(requests as f64)
            )),
            watching,
            faint("·"),
            faint("ctrl-c stops"),
        );
        // Hidden while it is redrawn, so the cursor doesn't blink at its end
        eprint!("\r\x1b[?25l{line}\x1b[K");
        let _ = stderr().flush();
        self.drawn = true;
    }

    /// The line taken away, the cursor given back, for the report to follow
    pub fn clear(&mut self) {
        if self.drawn {
            eprint!("\r\x1b[K\x1b[?25h");
            let _ = stderr().flush();
            self.drawn = false;
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.clear();
    }
}
