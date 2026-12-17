//
// Personal and Educational Free License (PEF License / PEFL)
// Version 1.0 - 2026-05-26
// Copyright (c) 2026 Rubens Rainelli
//
// Contact Details:
//   Email: rubens@rainelli.it
//   GitHub: https://github.com/RubensRainelli/
//   Tel: (+39) 342 811 5882
//
// Personal and educational free use permitted.
// Corporate, business or enterprise use prohibited without written authorization and fee.
// The full license can be found in the LICENSE file.
//

//! Log su stderr con timestamp UTC. Nessun log rumoroso in idle.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Livelli: 0=debug, 1=info, 2=warn, 3=error.
static MIN_LEVEL: AtomicU8 = AtomicU8::new(1);

pub fn set_level(level: u8) {
    MIN_LEVEL.store(level, Ordering::Relaxed);
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let tod = secs.rem_euclid(86400);
    let (y, m, d) = crate::store::civil_from_days_pub(days);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z",
        y,
        m,
        d,
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

fn emit(level: u8, tag: &str, msg: &str) {
    if MIN_LEVEL.load(Ordering::Relaxed) <= level {
        eprintln!("[{}] {} {}", timestamp(), tag, msg);
    }
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => { $crate::log::emit(0, "DEBUG", &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::log::emit(1, "INFO", &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => { $crate::log::emit(2, "WARN", &format!($($arg)*)) };
}
#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::log::emit(3, "ERROR", &format!($($arg)*)) };
}

// Helper usati da store.rs (timestamp condivisi).
pub fn debug(msg: &str) {
    emit(0, "DEBUG", msg);
}
pub fn info(msg: &str) {
    emit(1, "INFO", msg);
}
pub fn warn(msg: &str) {
    emit(2, "WARN", msg);
}
pub fn error(msg: &str) {
    emit(3, "ERROR", msg);
}
