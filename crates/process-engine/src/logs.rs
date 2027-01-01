//! Bounded ring-buffer log capture for supervised processes.

use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Output stream source of a captured log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogStream {
    /// Standard output (`stdout`).
    Stdout,
    /// Standard error (`stderr`).
    Stderr,
}

/// A single timestamped log line captured from a supervised process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// Capture timestamp in Unix milliseconds.
    pub timestamp_ms: u64,
    /// Source stream (`stdout` or `stderr`).
    pub stream: LogStream,
    /// Captured UTF-8 line content.
    pub line: String,
}

/// Thread-safe, bounded ring buffer preventing unbounded log memory growth.
#[derive(Debug, Clone)]
pub struct LogRingBuffer {
    max_lines: usize,
    lines: Arc<RwLock<VecDeque<LogLine>>>,
}

impl LogRingBuffer {
    /// Creates a new [`LogRingBuffer`] holding at most `max_lines` entries.
    #[must_use]
    pub fn new(max_lines: usize) -> Self {
        let cap = max_lines.max(1);
        Self {
            max_lines: cap,
            lines: Arc::new(RwLock::new(VecDeque::with_capacity(cap.min(256)))),
        }
    }

    /// Appends a log line, evicting the oldest entry if at capacity.
    pub fn push(&self, stream: LogStream, line: String) {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));

        if let Ok(mut guard) = self.lines.write() {
            if guard.len() >= self.max_lines {
                guard.pop_front();
            }
            guard.push_back(LogLine {
                timestamp_ms,
                stream,
                line,
            });
        }
    }

    /// Returns the last `tail` captured log lines in chronological order.
    #[must_use]
    pub fn tail(&self, tail: usize) -> Vec<LogLine> {
        self.lines.read().map_or_else(
            |_| Vec::new(),
            |guard| {
                let skip = guard.len().saturating_sub(tail);
                guard.iter().skip(skip).cloned().collect()
            },
        )
    }

    /// Returns the current number of buffered lines.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.read().map_or(0, |g| g.len())
    }

    /// Returns `true` if no lines are buffered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_oldest_lines_when_full() {
        let buf = LogRingBuffer::new(3);
        buf.push(LogStream::Stdout, "l1".to_owned());
        buf.push(LogStream::Stdout, "l2".to_owned());
        buf.push(LogStream::Stderr, "l3".to_owned());
        buf.push(LogStream::Stdout, "l4".to_owned());

        assert_eq!(buf.len(), 3);
        let tail = buf.tail(10);
        let texts: Vec<&str> = tail.iter().map(|l| l.line.as_str()).collect();
        assert_eq!(texts, vec!["l2", "l3", "l4"]);
        assert_eq!(buf.tail(1)[0].line, "l4");
    }
}
