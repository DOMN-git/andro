// andro-core/src/logcat.rs
use std::sync::Arc;
use tokio::sync::broadcast;
use crate::{Result, AndroError, device::{LogLine, LogLevel}};
use regex::Regex;

pub struct LogcatStream {
    tx: broadcast::Sender<LogLine>,
    filter: Option<LogFilter>,
}

#[derive(Clone)]
pub struct LogFilter {
    pub tag_pattern: Option<Regex>,
    pub level_min: Option<LogLevel>,
    pub pid_filter: Option<u32>,
    pub regex_pattern: Option<Regex>,
}

impl LogcatStream {
    pub fn new(buffer_size: usize) -> Self {
        let (tx, _rx) = broadcast::channel(buffer_size);
        Self { tx, filter: None }
    }

    pub fn with_filter(mut self, filter: LogFilter) -> Self {
        self.filter = Some(filter);
        self
    }

    pub fn subscribe(&self) -> broadcast::Receiver<LogLine> {
        self.tx.subscribe()
    }

    pub fn send(&self, line: LogLine) -> Result<()> {
        if self.should_filter(&line) {
            return Ok(());
        }
        let _ = self.tx.send(line);
        Ok(())
    }

    fn should_filter(&self, line: &LogLine) -> bool {
        if let Some(filter) = &self.filter {
            if let Some(min_level) = filter.level_min {
                if line.level < min_level {
                    return true;
                }
            }
            if let Some(pattern) = &filter.tag_pattern {
                if !pattern.is_match(&line.tag) {
                    return true;
                }
            }
            if let Some(pid) = filter.pid_filter {
                if line.pid != pid {
                    return true;
                }
            }
            if let Some(pattern) = &filter.regex_pattern {
                if !pattern.is_match(&line.message) {
                    return true;
                }
            }
        }
        false
    }
}

impl LogLevel {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "v" | "verbose" => Some(LogLevel::Verbose),
            "d" | "debug" => Some(LogLevel::Debug),
            "i" | "info" => Some(LogLevel::Info),
            "w" | "warn" | "warning" => Some(LogLevel::Warn),
            "e" | "error" => Some(LogLevel::Error),
            "f" | "fatal" | "assert" => Some(LogLevel::Assert),
            _ => None,
        }
    }
}

impl PartialOrd for LogLevel {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for LogLevel {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use LogLevel::*;
        let self_val = match self {
            Verbose => 0,
            Debug => 1,
            Info => 2,
            Warn => 3,
            Error => 4,
            Assert => 5,
            Unknown => 6,
        };
        let other_val = match other {
            Verbose => 0,
            Debug => 1,
            Info => 2,
            Warn => 3,
            Error => 4,
            Assert => 5,
            Unknown => 6,
        };
        self_val.cmp(&other_val)
    }
}

pub fn parse_logcat_line(line: &str) -> Option<LogLine> {
    LogLine::parse(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_log_line() {
        let line = "12-25 10:30:45.123  1234  5678 I  TagName: Hello world";
        let parsed = LogLine::parse(line).unwrap();
        assert_eq!(parsed.timestamp, "12-25 10:30:45.123");
        assert_eq!(parsed.pid, 1234);
        assert_eq!(parsed.tid, 5678);
        assert_eq!(parsed.level, LogLevel::Info);
        assert_eq!(parsed.tag, "TagName");
        assert_eq!(parsed.message, "Hello world");
    }

    #[test]
    fn test_log_level_ordering() {
        assert!(LogLevel::Verbose < LogLevel::Debug);
        assert!(LogLevel::Debug < LogLevel::Info);
        assert!(LogLevel::Info < LogLevel::Warn);
        assert!(LogLevel::Warn < LogLevel::Error);
        assert!(LogLevel::Error < LogLevel::Assert);
    }
}