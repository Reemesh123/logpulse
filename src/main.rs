use std::collections::HashMap;
use std::env;
use std::fmt::Write;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::process::ExitCode;

const TOP_N: usize = 3;
const MAX_PREFIX_TOKENS: usize = 6;
const USAGE: &str = "Usage: logpulse <file.log> [--json]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn from_token(token: &str) -> Option<Self> {
        match token.trim_matches(|c: char| !c.is_alphanumeric()) {
            "INFO" => Some(Self::Info),
            "WARN" | "WARNING" => Some(Self::Warn),
            "ERROR" => Some(Self::Error),
            _ => None,
        }
    }
}

fn parse_line(line: &str) -> Option<(Level, &str)> {
    let mut rest = line.trim();
    for _ in 0..MAX_PREFIX_TOKENS {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (token, tail) = rest.split_at(end);
        if let Some(level) = Level::from_token(token) {
            let message = tail.trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '-');
            return Some((level, message));
        }
        rest = tail.trim_start();
        if rest.is_empty() {
            break;
        }
    }
    None
}

#[derive(Default)]
struct Stats {
    info: usize,
    warn: usize,
    error: usize,
    error_messages: HashMap<String, usize>,
}

impl Stats {
    fn record(&mut self, line: &str) {
        match parse_line(line) {
            Some((Level::Info, _)) => self.info += 1,
            Some((Level::Warn, _)) => self.warn += 1,
            Some((Level::Error, message)) => {
                self.error += 1;
                let message = if message.is_empty() { "(empty message)" } else { message };
                match self.error_messages.get_mut(message) {
                    Some(count) => *count += 1,
                    None => {
                        self.error_messages.insert(message.to_owned(), 1);
                    }
                }
            }
            None => {}
        }
    }

    fn top_errors(&self, n: usize) -> Vec<(&str, usize)> {
        let mut ranked: Vec<_> = self
            .error_messages
            .iter()
            .map(|(message, &count)| (message.as_str(), count))
            .collect();
        ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        ranked.truncate(n);
        ranked
    }
}

fn scan(path: &str) -> io::Result<Stats> {
    let reader = BufReader::with_capacity(128 * 1024, File::open(path)?);
    let mut stats = Stats::default();
    for chunk in reader.split(b'\n') {
        stats.record(&String::from_utf8_lossy(&chunk?));
    }
    Ok(stats)
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < '\u{20}' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn render_text(stats: &Stats) -> String {
    let mut out = format!(
        "INFO : {}\nWARN : {}\nERROR: {}\n",
        stats.info, stats.warn, stats.error
    );
    let top = stats.top_errors(TOP_N);
    if !top.is_empty() {
        out.push_str("\nTop errors:\n");
        for (i, (message, count)) in top.iter().enumerate() {
            let _ = writeln!(out, "  {}. [{}x] {}", i + 1, count, message);
        }
    }
    out
}

fn render_json(stats: &Stats) -> String {
    let top = stats
        .top_errors(TOP_N)
        .iter()
        .map(|(message, count)| {
            format!("{{\"message\":\"{}\",\"count\":{}}}", escape_json(message), count)
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"info\":{},\"warn\":{},\"error\":{},\"top_errors\":[{}]}}",
        stats.info, stats.warn, stats.error, top
    )
}

struct Config {
    path: String,
    json: bool,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Config, String> {
    let (mut path, mut json) = (None, false);
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            flag if flag.starts_with("--") => return Err(format!("unknown flag: {flag}")),
            _ if path.is_none() => path = Some(arg),
            _ => return Err("only one file can be given".into()),
        }
    }
    let path = path.ok_or("missing log file path")?;
    Ok(Config { path, json })
}

fn run() -> Result<(), String> {
    let config = parse_args(env::args().skip(1)).map_err(|e| format!("{e}\n{USAGE}"))?;
    let stats = scan(&config.path).map_err(|e| format!("cannot read '{}': {e}", config.path))?;
    if config.json {
        println!("{}", render_json(&stats));
    } else {
        print!("{}", render_text(&stats));
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("logpulse: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_log_formats() {
        assert_eq!(
            parse_line("2024-05-01 12:00:00 ERROR Database timeout"),
            Some((Level::Error, "Database timeout"))
        );
        assert_eq!(parse_line("[WARN] disk almost full"), Some((Level::Warn, "disk almost full")));
        assert_eq!(parse_line("INFO: server started"), Some((Level::Info, "server started")));
        assert_eq!(parse_line("WARNING - low memory"), Some((Level::Warn, "low memory")));
    }

    #[test]
    fn ignores_lines_without_a_level() {
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("   "), None);
        assert_eq!(parse_line("just some random text"), None);
        assert_eq!(parse_line("a b c d e f g ERROR too far into the line"), None);
    }

    #[test]
    fn counts_levels_and_ranks_top_errors() {
        let mut stats = Stats::default();
        let lines = [
            "INFO started",
            "WARN slow response",
            "ERROR Database timeout",
            "ERROR Database timeout",
            "ERROR Database timeout",
            "ERROR Disk full",
            "ERROR Disk full",
            "ERROR Auth failed",
            "ERROR Cache miss",
        ];
        lines.iter().for_each(|line| stats.record(line));

        assert_eq!((stats.info, stats.warn, stats.error), (1, 1, 7));
        assert_eq!(
            stats.top_errors(TOP_N),
            vec![("Database timeout", 3), ("Disk full", 2), ("Auth failed", 1)]
        );
    }
}