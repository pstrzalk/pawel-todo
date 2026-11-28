//! Daily backup: while the app runs, a background thread checks every 10 minutes
//! whether 24h passed since the last successful backup; if so it copies data.json
//! into the git clone at <data dir>/backup, commits and pushes.
//! Backups are enabled simply by that clone existing (see scripts/setup-backup.sh).

use crate::model::now;
use crate::store;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const DAY: u64 = 24 * 3600;
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);
const RETRY_AFTER_FAILURE: u64 = 3600;

pub fn repo_dir() -> PathBuf {
    store::dir().join("backup")
}

fn state_file() -> PathBuf {
    store::dir().join("last-backup")
}

fn last_backup() -> u64 {
    std::fs::read_to_string(state_file())
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

pub fn spawn() {
    std::thread::Builder::new()
        .name("backup".into())
        .spawn(|| {
            // Let the app settle first.
            std::thread::sleep(Duration::from_secs(60));
            let mut last_failure = 0u64;
            loop {
                let t = now();
                let repo = repo_dir();
                if repo.join(".git").exists()
                    && t.saturating_sub(last_backup()) >= DAY
                    && t.saturating_sub(last_failure) >= RETRY_AFTER_FAILURE
                {
                    match run(&repo) {
                        Ok(()) => {
                            let _ = std::fs::write(state_file(), t.to_string());
                            eprintln!("pawel-todo: backup pushed");
                        }
                        Err(e) => {
                            last_failure = t;
                            eprintln!("pawel-todo: backup failed: {e}");
                        }
                    }
                }
                std::thread::sleep(CHECK_EVERY);
            }
        })
        .expect("backup thread");
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .map_err(|e| format!("git {}: {e}", args[0]))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

pub fn run(repo: &Path) -> Result<(), String> {
    std::fs::copy(store::path(), repo.join("data.json")).map_err(|e| format!("copy: {e}"))?;
    git(repo, &["add", "data.json"])?;
    // Commit only if something changed; push either way (catches up after failed pushes).
    if !git(repo, &["status", "--porcelain"])?.trim().is_empty() {
        git(repo, &["commit", "-q", "-m", &format!("backup {}", date(now()))])?;
    }
    if git(repo, &["rev-parse", "--verify", "-q", "HEAD"]).is_ok() {
        git(repo, &["push", "-q", "origin", "HEAD"])?;
    }
    Ok(())
}

/// Unix seconds → "YYYY-MM-DD HH:MM UTC".
fn date(t: u64) -> String {
    let days = (t / 86_400) as i64;
    let secs = t % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02} UTC", secs / 3600, secs % 3600 / 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn date_format() {
        assert_eq!(super::date(0), "1970-01-01 00:00 UTC");
        assert_eq!(super::date(1_795_000_000), "2026-11-18 11:06 UTC");
    }
}
