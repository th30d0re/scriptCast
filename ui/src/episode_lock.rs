//! Cross-process exclusive lock for episode mutations.
use std::{
    fs::{self, File, OpenOptions},
    path::Path,
    sync::mpsc,
};

/// An exclusive episode lock. Dropping the guard releases the OS lock.
pub struct Guard {
    release: Option<mpsc::Sender<()>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.release.take();
    }
}

/// Tries to lock `<dir>/.scriptcast.lock` without waiting.
pub fn try_lock(dir: &Path) -> Result<Guard, String> {
    fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let path = dir.join(".scriptcast.lock");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    lock_on_keeper_thread(file, path)
}

fn lock_on_keeper_thread(file: File, path: std::path::PathBuf) -> Result<Guard, String> {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let (release_tx, release_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut lock = fd_lock::RwLock::new(file);
        match lock.try_write() {
            Ok(Some(_guard)) => {
                let _ = ready_tx.send(Ok(()));
                let _ = release_rx.recv();
            }
            Ok(None) => {
                let _ = ready_tx.send(Err(format!(
                    "busy: episode lock {} is already held",
                    path.display()
                )));
            }
            Err(error) => {
                let _ = ready_tx.send(Err(format!(
                    "busy: episode lock {}: {error}",
                    path.display()
                )));
            }
        }
    });
    ready_rx
        .recv()
        .map_err(|_| "busy: episode lock worker stopped".to_owned())??;
    Ok(Guard {
        release: Some(release_tx),
    })
}
