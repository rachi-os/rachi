//! Polls one file and calls back when it changes. Std only: the container has no `notify` crate and the
//! theme file changes rarely (`rachi theme apply` writes it), so a 50 ms poll is enough.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

type Stamp = Option<(SystemTime, u64)>;

fn stamp_of(path: &Path) -> Stamp {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// Stops the polling thread when dropped.
pub struct Watcher {
    stop: Arc<AtomicBool>,
}

impl Watcher {
    /// `on_change` returns `false` when its owner is gone; the thread then ends.
    pub fn spawn(
        path: PathBuf,
        interval: Duration,
        on_change: impl Fn() -> bool + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let mut last = stamp_of(&path);
        std::thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                std::thread::sleep(interval);
                let now = stamp_of(&path);
                if now != last {
                    last = now;
                    if now.is_some() && !on_change() {
                        break;
                    }
                }
            }
        });
        Self { stop }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::Watcher;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_write_reaches_the_callback() {
        let dir = std::env::temp_dir().join(format!("rachi-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("theme.json");
        std::fs::write(&file, "a").unwrap();
        let (sender, receiver) = mpsc::channel();
        let _watcher = Watcher::spawn(file.clone(), Duration::from_millis(10), move || {
            sender.send(()).is_ok()
        });
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(&file, "changed").unwrap();
        receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
