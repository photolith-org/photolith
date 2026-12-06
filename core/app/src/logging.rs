// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Single-line log formatter forwarding `log` records to [`LogSink`].

use std::sync::Arc;
use std::time::Duration;

use log::{LevelFilter, Log, Metadata, Record};

use crate::services::{Clock, LogSink};

struct Logger {
    sink: Arc<dyn LogSink>,
    clock: Arc<dyn Clock>,
    level: LevelFilter,
}

/// Escape newlines so multi-line records (e.g. backtraces) stay on one log line.
fn line(at: Duration, level: log::Level, target: &str, message: &str) -> String {
    let message = message.replace('\n', "\\n");
    format!("{:>10.3} {level:<5} {target}: {message}", at.as_secs_f64())
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            let message = record.args().to_string();
            let line = line(self.clock.now(), record.level(), record.target(), &message);
            self.sink.append(&line);
        }
    }

    fn flush(&self) {}
}

/// Installs the global `log` backend writing timestamped records up to `level` into `sink`.
///
/// # Errors
///
/// Returns [`log::SetLoggerError`] if a global logger is already installed.
pub fn log_to(
    sink: Arc<dyn LogSink>,
    clock: Arc<dyn Clock>,
    level: LevelFilter,
) -> Result<(), log::SetLoggerError> {
    log::set_boxed_logger(Box::new(Logger { sink, clock, level }))?;
    log::set_max_level(level);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use log::{Level, LevelFilter, Log, Record};

    use super::{Logger, line};
    use crate::memory::{ManualClock, MemoryLog};

    #[test]
    fn a_line_has_the_time_the_level_the_source_and_the_message() {
        assert_eq!(
            line(
                Duration::from_millis(12_345),
                Level::Warn,
                "photolith_app::open",
                "two\nlines"
            ),
            "    12.345 WARN  photolith_app::open: two\\nlines"
        );
    }

    #[test]
    fn records_below_the_level_are_left_out() {
        let sink = Arc::new(MemoryLog::default());
        let logger = Logger {
            sink: Arc::clone(&sink) as _,
            clock: Arc::new(ManualClock::default()),
            level: LevelFilter::Info,
        };
        for level in [Level::Error, Level::Info, Level::Debug] {
            logger.log(
                &Record::builder()
                    .level(level)
                    .target("t")
                    .args(format_args!("m"))
                    .build(),
            );
        }
        assert_eq!(
            sink.lines(),
            ["     0.000 ERROR t: m", "     0.000 INFO  t: m"]
        );
    }
}
