//! The time now: the system's, or in a snapshot of Artoo's (`ARTOO_SNAPSHOT`) the time it pins (`ARTOO_SNAPSHOT_NOW`,
//! seconds since 1970), so a command's end, its time and "3 min ago" draw the same on every run. Read here, not from
//! the SDK: the Artoo this plugin is built for (2.1.0) has no clock to ask.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The time a snapshot's shell set (`1337;ArtooClock=HH:MM:SS`), seconds since 1970; 0 for none.
static SET: AtomicU64 = AtomicU64::new(0);

pub fn now() -> SystemTime {
    if let Some(at) = pinned() {
        let set = SET.load(Ordering::Relaxed);
        return UNIX_EPOCH + Duration::from_secs(if set > 0 { set } else { at });
    }
    SystemTime::now()
}

/// The pinned day's time a snapshot's shell asks for, so its commands start and end when The Design's did
/// (the gallery's fake `./gradlew` and `claude`). Nothing outside a snapshot.
pub fn set_day_time(secs: u32) {
    if let Some(at) = pinned() {
        SET.store(at - at % 86_400 + u64::from(secs), Ordering::Relaxed);
    }
}

/// The pinned day at `secs` past its midnight, for one terminal's own time (`1337;ArtooAt`). Nothing outside a snapshot.
pub fn at_day_time(secs: u32) -> Option<SystemTime> {
    pinned().map(|at| UNIX_EPOCH + Duration::from_secs(at - at % 86_400 + u64::from(secs)))
}

fn pinned() -> Option<u64> {
    std::env::var_os("ARTOO_SNAPSHOT")?;
    (std::env::var("ARTOO_SNAPSHOT_NOW").ok()).and_then(|v| v.parse::<u64>().ok())
}
