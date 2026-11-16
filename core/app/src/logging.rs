// SPDX-FileCopyrightText: 2026 Photolith contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Writing the log: every record becomes one line in the host's log sink.

use std::sync::Arc;
use std::time::Duration;

use log::{LevelFilter, Log, Metadata, Record};

use crate::services::{Clock, LogSink};

struct Logger {
    sink: Arc<dyn LogSink>,
    clock: Arc<dyn Clock>,
    level: LevelFilter,
}

/// One log line: seconds since the clock's start, the level, where the
/// record comes from, and its message. A message that spans lines, such as
/// a backtrace, is kept on one line with its line breaks written as `\n`.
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

/// Sends the log to `sink` from now on: records at `level` and above, each
/// stamped with the time on `clock`.
///
/// # Errors
///
/// Fails when the process already has a logger; the log can be set up once.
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
