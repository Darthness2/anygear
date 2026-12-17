//! The service's log: a small text file next to `settings.json`, so a bug report can say what went
//! wrong even though the service has no window. Only AnyGear's own error messages go in it, never
//! serial numbers or anything typed, and it never leaves the computer.
//!
//! `anygeard.log` is started afresh as `anygeard.old.log` once it passes [`MAX_BYTES`], so the two
//! together stay under a megabyte.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// How big `anygeard.log` may grow before it becomes `anygeard.old.log`.
pub const MAX_BYTES: u64 = 512 * 1024;

struct Log {
    path: PathBuf,
    file: Option<File>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// Where the log is kept, next to the settings file.
pub fn path_for(settings: &Path) -> PathBuf {
    settings.with_file_name("anygeard.log")
}

/// Starts writing to the log at `path`, and records panics there too. Before this is called (or if
/// the file can't be opened) lines only go to standard error.
pub fn init(path: PathBuf) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let file = open(&path);
    *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Log { path, file });
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        line(&format!("crashed: {info}"));
        previous(info);
    }));
}

fn open(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

/// Writes one line, with the time, to the log and to standard error.
pub fn line(message: &str) {
    eprintln!("anygeard: {message}");
    let mut guard = LOG.lock().unwrap_or_else(|e| e.into_inner());
    let Some(log) = guard.as_mut() else { return };
    let too_big = fs::metadata(&log.path)
        .map(|m| m.len() >= MAX_BYTES)
        .unwrap_or(false);
    if too_big {
        log.file = None;
        let _ = fs::rename(&log.path, log.path.with_file_name("anygeard.old.log"));
        log.file = open(&log.path);
    }
    if let Some(file) = log.file.as_mut() {
        let _ = writeln!(file, "{} {message}", timestamp());
    }
}

/// Seconds since 1970 in UTC as `YYYY-MM-DD hh:mm:ss`, without a date library.
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Howard Hinnant's days-to-date conversion (proleptic Gregorian calendar).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (
        if m <= 2 {
            era * 400 + yoe + 1
        } else {
            era * 400 + yoe
        },
        m,
        d,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_438), (2025, 12, 16));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
    }

    #[test]
    fn writes_and_starts_afresh_when_big() {
        let dir = std::env::temp_dir().join(format!("anygear-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = path_for(&dir.join("settings.json"));
        init(path.clone());
        line("first");
        assert!(fs::read_to_string(&path).unwrap().ends_with(" first\n"));
        fs::write(&path, vec![b'x'; MAX_BYTES as usize]).unwrap();
        line("second");
        assert!(fs::read_to_string(&path).unwrap().ends_with(" second\n"));
        assert_eq!(
            fs::metadata(dir.join("anygeard.old.log")).unwrap().len(),
            MAX_BYTES
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
