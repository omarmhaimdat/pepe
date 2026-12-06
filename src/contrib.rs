//! The files under `contrib/`: shell completions and man pages, generated
//! from the command definition so they can't drift from it.
//!
//! `cargo test` checks the committed files are current;
//! `UPDATE_CONTRIB=1 cargo test` rewrites them. They ship in every release
//! archive (see `include` in dist-workspace.toml).

#![cfg(test)]

use std::path::Path;

use clap::{Command, CommandFactory};
use clap_complete::Shell;
use roff::{bold, roman, Roff};

use crate::cli::Cli;

/// Shells with a completion file, and its name
const SHELLS: [(Shell, &str); 4] = [
    (Shell::Bash, "pepe.bash"),
    (Shell::Zsh, "_pepe"),
    (Shell::Fish, "pepe.fish"),
    (Shell::PowerShell, "_pepe.ps1"),
];

/// The dashboard's keys, as in the README
const DASHBOARD_KEYS: [(&str, &str); 15] = [
    (
        "space, p",
        "Pause or resume sending; a timed run's clock stops while paused",
    ),
    ("+, -", "Raise or lower concurrency by about 10%, live"),
    ("s, i", "Stop sending and keep the results on screen"),
    (
        "r",
        "Restart with the same settings (and the current concurrency)",
    ),
    ("e", "Back to the setup screen (or, in API mode, the plan)"),
    ("tab, left, right, 1-3", "Switch view"),
    (
        "up, down, j, k, PgUp, PgDn, home, end",
        "Select a request in the log",
    ),
    (
        "f",
        "Filter requests by status: 2xx, 3xx, 4xx, 5xx, no response, failed",
    ),
    (
        "l",
        "Filter requests by latency: at or above p50, p90 or p99",
    ),
    ("/", "Search the status and response text"),
    ("x", "Show only failed requests"),
    ("c", "Clear all filters"),
    ("enter", "Inspect the selected request; esc goes back"),
    ("?", "Show all keys"),
    ("q, esc, Ctrl-C", "Quit"),
];

const SETUP_KEYS: [(&str, &str); 7] = [
    ("tab", "Switch mode: Single URL, Ramp or API"),
    (
        "up, down",
        "Move between fields; left, right change a choice",
    ),
    ("enter", "Start the run (or load the spec, in API mode)"),
    ("ctrl-t", "Send the request once and show the response"),
    ("ctrl-s", "Save the form as pepe.toml"),
    ("F1", "Show all keys (? too, outside a text field)"),
    ("esc", "Quit"),
];

const RAMP_KEYS: [(&str, &str); 6] = [
    (
        "up, down",
        "Pick a step and see everything measured about it; esc follows the run again",
    ),
    (
        "space",
        "Pause or resume; a step's clock stops while paused",
    ),
    ("n", "End this step now and go on to the next"),
    ("s", "Stop the ramp here and keep the results"),
    ("r, e", "Run again; back to the setup screen"),
    ("?", "Show all keys"),
];

const PING_KEYS: [(&str, &str); 9] = [
    ("tab, 1-3", "Graph, Phases or Pings"),
    ("up, down", "Pick a target, or a ping in the list"),
    ("space", "Pause or resume the pings"),
    (
        "+, -, w",
        "Half or twice the time on the graph; the whole run",
    ),
    (
        "0, l, s, f",
        "Start at zero; a log scale; dots instead of braille; hide the failures",
    ),
    (
        "t",
        "The table over the whole run, or over what the graph shows",
    ),
    ("a, x", "Pings: one target or all; failures only"),
    ("enter", "Pings: everything about the picked one"),
    ("?", "Show all keys"),
];

const ENVIRONMENT: [(&str, &str); 5] = [
    (
        "PEPE_NO_UPDATE_CHECK",
        "Set to anything to skip the look for a newer release",
    ),
    (
        "PEPE_GITHUB_TOKEN",
        "A GitHub token for pepe self-update, for forks or rate-limited CI",
    ),
    (
        "NO_COLOR",
        "Set to anything to draw without colour: reverse video and shades instead",
    ),
    (
        "PEPE_THEME",
        "A theme by name (pepe, nord, dracula, gruvbox, tokyo-night, catppuccin, paper, terminal, light, none); otherwise the one saved in the settings (F2 on any screen), or what the terminal suggests",
    ),
    (
        "PEPE_CONFIG_DIR",
        "Where settings.toml is kept: the theme and this machine's defaults (~/.config/pepe otherwise)",
    ),
];

const EXAMPLES: [(&str, &str); 10] = [
    (
        "pepe ping https://example.com api.example.com --slo total=500",
        "A request a second to each, split into DNS, connect, TLS, first byte and download, on a graph",
    ),
    (
        "pepe compare before.json after.json",
        "What moved between two runs, and whether it is more than runs wobble",
    ),
    (
        "pepe logs /var/log/nginx/access.log /var/log/nginx/error.log",
        "Requests per second now, against each minute, hour and day of the log",
    ),
    (
        "pepe replay access.log --base-url https://staging.example.com -c 50 -z 2m",
        "The log's URLs, in their real proportions",
    ),
    (
        "pepe flow checkout.toml -c 20 -z 1m",
        "A sequence of requests, each step fed by the one before",
    ),
    (
        "pepe https://example.com",
        "100 requests, one per core at a time, with the dashboard",
    ),
    (
        "pepe -z 30s -c 50 https://example.com",
        "Thirty seconds at concurrency 50",
    ),
    (
        "pepe --curl -- curl -X POST https://httpbin.org/post -d '{\"a\":1}'",
        "The request a curl command would send",
    ),
    (
        "pepe ramp https://example.com --to 200 --until 'p99 > 500ms'",
        "Raise the load until p99 passes 500 ms",
    ),
    (
        "pepe --json -n 1000 https://example.com > results.json",
        "No dashboard; a JSON report",
    ),
];

/// The command without anything that changes between machines or releases,
/// so the generated files are the same everywhere: the concurrency default
/// is the machine's core count and the user agent's carries the version
fn command() -> Command {
    Cli::command()
        .mut_arg("concurrency", |a| a.default_value("one per core"))
        .mut_arg("user_agent", |a| a.hide_default_value(true))
}

fn completion(shell: Shell) -> String {
    let mut out = Vec::new();
    clap_complete::generate(shell, &mut command(), "pepe", &mut out);
    String::from_utf8(out).expect("completions are text")
}

/// A two-column section: term in bold, then its explanation
fn table(roff: &mut Roff, title: &str, rows: &[(&str, &str)]) {
    roff.control("SH", [title]);
    for (term, text) in rows {
        roff.control("TP", []);
        roff.text([bold(*term)]);
        roff.text([roman(*text)]);
    }
}

/// `pepe.1`: the command, then the keys of its screens, examples and
/// environment, which the README has and `--help` doesn't
fn main_page() -> String {
    // No version in the header: the page would otherwise change with every
    // release and fall out of date on the release PR
    let man = clap_mangen::Man::new(command())
        .source("pepe")
        .manual("User Commands");
    let mut out = Vec::new();
    man.render_title(&mut out).unwrap();
    man.render_name_section(&mut out).unwrap();
    man.render_synopsis_section(&mut out).unwrap();
    man.render_description_section(&mut out).unwrap();
    man.render_options_section(&mut out).unwrap();
    man.render_subcommands_section(&mut out).unwrap();
    let mut roff = Roff::new();
    table(&mut roff, "DASHBOARD KEYS", &DASHBOARD_KEYS);
    table(&mut roff, "SETUP SCREEN KEYS", &SETUP_KEYS);
    table(&mut roff, "RAMP KEYS", &RAMP_KEYS);
    table(&mut roff, "PING KEYS", &PING_KEYS);
    table(&mut roff, "EXAMPLES", &EXAMPLES);
    table(&mut roff, "ENVIRONMENT", &ENVIRONMENT);
    roff.control("SH", ["SEE ALSO"]);
    roff.text([
        roman("pepe-ping(1), pepe-ramp(1), pepe-api(1), pepe-self-update(1), and "),
        bold("https://github.com/omarmhaimdat/pepe"),
    ]);
    roff.to_writer(&mut out).unwrap();
    String::from_utf8(out).expect("roff is text")
}

/// Each subcommand's page: (subcommand, page name, how it's typed)
const SUBCOMMANDS: [(&str, &str, &str); 18] = [
    ("ping", "pepe-ping", "pepe ping"),
    ("ramp", "pepe-ramp", "pepe ramp"),
    ("compare", "pepe-compare", "pepe compare"),
    ("api", "pepe-api", "pepe api"),
    ("init", "pepe-init", "pepe init"),
    ("flow", "pepe-flow", "pepe flow"),
    ("replay", "pepe-replay", "pepe replay"),
    ("logs", "pepe-logs", "pepe logs"),
    ("rerun", "pepe-rerun", "pepe rerun"),
    ("history", "pepe-history", "pepe history"),
    ("schema", "pepe-schema", "pepe schema"),
    ("mcp", "pepe-mcp", "pepe mcp"),
    ("serve", "pepe-serve", "pepe serve"),
    ("worker", "pepe-worker", "pepe worker"),
    ("self-update", "pepe-self-update", "pepe self-update"),
    ("completions", "pepe-completions", "pepe completions"),
    ("slack", "pepe-slack", "pepe slack"),
    ("export", "pepe-export", "pepe export"),
];

/// `pepe-<sub>.1` for each subcommand
fn subcommand_pages() -> Vec<(String, String)> {
    let command = command();
    let mut subcommands: Vec<&str> = command
        .get_subcommands()
        .filter(|sub| !sub.is_hide_set())
        .map(|sub| sub.get_name())
        .collect();
    subcommands.sort_unstable();
    let mut named: Vec<&str> = SUBCOMMANDS.iter().map(|s| s.0).collect();
    named.sort_unstable();
    assert_eq!(subcommands, named, "every subcommand has a man page name");
    SUBCOMMANDS
        .iter()
        .map(|&(sub, name, typed)| {
            let page = command.find_subcommand(sub).unwrap().clone();
            let man = clap_mangen::Man::new(page.name(name).bin_name(typed))
                .source("pepe")
                .manual("User Commands");
            let mut out = Vec::new();
            man.render(&mut out).unwrap();
            (format!("{name}.1"), String::from_utf8(out).unwrap())
        })
        .collect()
}

/// `docs/reference.md`: every command's `--help`, for the documentation
/// site (site/build-docs.py turns it into a page)
fn reference_markdown() -> String {
    let mut out = String::from(
        "# Command reference\n\n\
         Every command and flag, as `--help` prints them. Generated from the \
         command definition by `cargo test`, so it can't drift from the \
         binary; the pages before this one say what the flags are for.\n\n\
         The options under `pepe` are global: they work after any \
         subcommand too (`pepe ping -H 'Accept: text/html' …`), where \
         they make sense.\n",
    );
    let mut command = command();
    let mut pages = vec![("pepe".to_string(), command.render_long_help().to_string())];
    for &(sub, _, typed) in &SUBCOMMANDS {
        let mut page = command
            .find_subcommand(sub)
            .unwrap()
            .clone()
            .bin_name(typed);
        pages.push((typed.to_string(), page.render_long_help().to_string()));
    }
    for (name, help) in pages {
        out.push_str(&format!(
            "\n## {name}\n\n```text\n{}\n```\n",
            help.trim_end()
        ));
    }
    out
}

/// Every file under contrib/, with its content
fn files() -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = SHELLS
        .iter()
        .map(|&(shell, name)| (format!("completions/{name}"), completion(shell)))
        .collect();
    files.push(("man/pepe.1".into(), main_page()));
    files.extend(
        subcommand_pages()
            .into_iter()
            .map(|(name, page)| (format!("man/{name}"), page)),
    );
    files
}

#[test]
fn docs_reference_is_current() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/reference.md");
    let content = reference_markdown();
    if std::env::var_os("UPDATE_CONTRIB").is_some() {
        std::fs::write(&path, &content).unwrap();
        return;
    }
    let current = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(
        current.replace("\r\n", "\n"),
        content,
        "docs/reference.md is out of date: run UPDATE_CONTRIB=1 cargo test contrib"
    );
}

#[test]
fn contrib_files_are_current() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("contrib");
    let update = std::env::var_os("UPDATE_CONTRIB").is_some();
    let mut stale = Vec::new();
    for (name, content) in files() {
        let path = root.join(&name);
        if update {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &content).unwrap();
        } else {
            // A Windows checkout may have turned the line endings into CRLF
            let on_disk = std::fs::read_to_string(&path)
                .unwrap_or_default()
                .replace("\r\n", "\n");
            if on_disk != content {
                stale.push(name);
            }
        }
    }
    assert!(
        stale.is_empty(),
        "out of date: {stale:?}; run `UPDATE_CONTRIB=1 cargo test contrib` and commit the result"
    );
    assert!(files().iter().any(|(n, _)| n == "man/pepe-ramp.1"));
    let page = main_page();
    for section in [
        "DASHBOARD KEYS",
        "SETUP SCREEN KEYS",
        "RAMP KEYS",
        "EXAMPLES",
        "ENVIRONMENT",
    ] {
        assert!(page.contains(section), "{section}");
    }
    assert!(
        !page.contains(crate::utils::version()),
        "no version in the page"
    );
}
