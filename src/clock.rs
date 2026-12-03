//! The time now: the system's, or in a snapshot of Artoo's (`ARTOO_SNAPSHOT`) the time it pins (`ARTOO_SNAPSHOT_NOW`,
//! seconds since 1970), so a command's end, its time and "3 min ago" draw the same on every run. Read here, not from
//! the SDK: the Artoo this plugin is built for (2.1.0) has no clock to ask.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn now() -> SystemTime {
    if std::env::var_os("ARTOO_SNAPSHOT").is_some()
        && let Some(at) =
            (std::env::var("ARTOO_SNAPSHOT_NOW").ok()).and_then(|v| v.parse::<u64>().ok())
    {
        return UNIX_EPOCH + Duration::from_secs(at);
    }
    SystemTime::now()
}
