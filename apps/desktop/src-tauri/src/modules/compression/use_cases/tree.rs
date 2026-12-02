//! Compresses or decompresses every file under one game folder, on a few
//! threads. Only APFS (and HFS+) volumes support transparent compression;
//! other drives are left as they are. Symlinks are never followed.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

use parking_lot::Mutex;
use serde::Serialize;

use crate::modules::compression::ports::codec::Codec;
use crate::modules::compression::structs::ports::Outcome;

/// A game folder with more files than this is not walked further.
const FILE_LIMIT: usize = 2_000_000;
const MAX_WORKERS: usize = 6;
/// Decompressing stops when the volume would fall below this much free space.
const FREE_SPACE_RESERVE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Compress,
    Decompress,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub changed_files: u64,
    /// Bytes on disk before and after, for the files that changed.
    pub before: u64,
    pub after: u64,
    pub failed_files: u64,
}

impl Totals {
    pub fn saved(&self) -> i64 {
        self.before as i64 - self.after as i64
    }

    pub fn add(&mut self, other: Totals) {
        self.changed_files += other.changed_files;
        self.before += other.before;
        self.after += other.after;
        self.failed_files += other.failed_files;
    }
}

fn free_space(path: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: NUL-terminated path and a writable statvfs buffer.
    if unsafe { libc::statvfs(c_path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: statvfs succeeded.
    let stats = unsafe { stats.assume_init() };
    Some((stats.f_bavail as u64).saturating_mul(stats.f_frsize))
}

fn is_scratch(codec: &dyn Codec, path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| codec.is_scratch(name))
}

/// Regular files under `root` with their sizes. Leftover temp files from an
/// interrupted run are removed. O(f), f ≤ `FILE_LIMIT`.
pub fn files(root: &Path, codec: &dyn Codec, cancel: &AtomicBool) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        if cancel.load(Ordering::Relaxed) || found.len() >= FILE_LIMIT {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if is_scratch(codec, entry.path()) {
            let _ = fs::remove_file(entry.path());
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            found.push((entry.into_path(), meta.len()));
        }
    }
    found
}

/// Runs `direction` with `codec` over every file under `root`. `progress(done, total)`
/// reports logical bytes processed. Stops early on cancel; decompressing
/// stops with an error before the volume runs out of space. O(total size).
#[cfg(test)]
pub fn apply(
    root: &Path,
    direction: Direction,
    codec: &dyn Codec,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<Totals, String> {
    apply_with_report(root, direction, codec, cancel, progress).map(|(totals, _)| totals)
}

/// Runs `direction` with `codec` over `root`, also returning the first per-file
/// I/O error message so callers can surface why zero files changed.
pub fn apply_with_report(
    root: &Path,
    direction: Direction,
    codec: &dyn Codec,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<(Totals, Option<String>), String> {
    if !root.is_dir() || !codec.supported(root) {
        return Ok((Totals::default(), None));
    }
    let list = files(root, codec, cancel);
    let total: u64 = list.iter().map(|(_, size)| size).sum();
    if cancel.load(Ordering::Relaxed) {
        return Ok((Totals::default(), None));
    }
    // Report the measured total immediately so large first files never sit at 0 / 0.
    progress(0, total);
    let next = AtomicUsize::new(0);
    let done = AtomicU64::new(0);
    let totals = Mutex::new(Totals::default());
    let stop: Mutex<Option<String>> = Mutex::new(None);
    let first_error: Mutex<Option<String>> = Mutex::new(None);
    let halted = AtomicBool::new(false);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, MAX_WORKERS);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let mut worker = codec.worker();
                loop {
                    if cancel.load(Ordering::Relaxed) || halted.load(Ordering::Relaxed) {
                        break;
                    }
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some((path, size)) = list.get(index) else {
                        break;
                    };
                    if direction == Direction::Decompress
                        && free_space(root)
                            .is_some_and(|free| free < size.saturating_add(FREE_SPACE_RESERVE))
                    {
                        *stop.lock() = Some(
                            "Not enough free space to decompress every game. Free some space, then turn compression off again."
                                .into(),
                        );
                        halted.store(true, Ordering::Relaxed);
                        break;
                    }
                    let file_size = *size;
                    let mut reported = 0u64;
                    let mut on_bytes = |chunk: u64| {
                        let avail = file_size.saturating_sub(reported);
                        let step = chunk.min(avail);
                        if step > 0 {
                            reported += step;
                            let now = done.fetch_add(step, Ordering::Relaxed) + step;
                            progress(now, total);
                        }
                    };
                    let result = match direction {
                        Direction::Compress => worker.compress_with(path, cancel, &mut on_bytes),
                        Direction::Decompress => {
                            worker.decompress_with(path, cancel, &mut on_bytes)
                        }
                    };
                    let mut sum = totals.lock();
                    match result {
                        Ok(Outcome::Changed { before, after }) => {
                            sum.changed_files += 1;
                            sum.before += before;
                            sum.after += after;
                        }
                        Ok(Outcome::Skipped) => {}
                        Err(err) if err.raw_os_error() == Some(libc::ENOSPC) => {
                            sum.failed_files += 1;
                            *stop.lock() = Some("The disk is full.".into());
                            halted.store(true, Ordering::Relaxed);
                        }
                        Err(err) => {
                            sum.failed_files += 1;
                            let msg = format!("{}: {err}", path.display());
                            eprintln!("[orbit] compression skipped {msg}");
                            let mut err_guard = first_error.lock();
                            if err_guard.is_none() {
                                *err_guard = Some(msg);
                            }
                        }
                    }
                    drop(sum);
                    if !cancel.load(Ordering::Relaxed) {
                        let rem = file_size.saturating_sub(reported);
                        if rem > 0 {
                            let now = done.fetch_add(rem, Ordering::Relaxed) + rem;
                            progress(now, total);
                        } else if reported == 0 {
                            progress(done.load(Ordering::Relaxed), total);
                        }
                    }
                }
            });
        }
    });
    if let Some(error) = stop.into_inner() {
        return Err(error);
    }
    Ok((totals.into_inner(), first_error.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::compression::adapters::codec;

    fn scratch() -> PathBuf {
        let dir = dirs::home_dir()
            .unwrap()
            .join("Library/Caches/orbit-afsc-tests")
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(dir.join("bin/x64")).unwrap();
        dir
    }

    #[test]
    fn a_game_folder_compresses_and_decompresses_with_identical_files() {
        let root = scratch();
        let data: Vec<u8> = b"level geometry "
            .iter()
            .cycle()
            .take(300_000)
            .copied()
            .collect();
        fs::write(root.join("bin/x64/game.exe"), &data).unwrap();
        fs::write(root.join("assets.pak"), &data[..200_000]).unwrap();
        fs::write(root.join("settings.ini"), b"Fullscreen=1\n").unwrap();
        fs::write(root.join(".assets.pak.orbit-afsc"), b"stale").unwrap();
        std::os::unix::fs::symlink("/etc/hosts", root.join("link")).unwrap();
        let cancel = AtomicBool::new(false);
        let seen = AtomicU64::new(0);
        let packed = apply(
            &root,
            Direction::Compress,
            codec(),
            &cancel,
            &|done, total| {
                assert!(done <= total);
                seen.store(done, Ordering::Relaxed);
            },
        )
        .unwrap();
        assert_eq!(packed.changed_files, 2);
        assert!(packed.saved() > 0);
        assert_eq!(seen.load(Ordering::Relaxed), 300_000 + 200_000 + 13);
        assert!(
            !root.join(".assets.pak.orbit-afsc").exists(),
            "stale temp removed"
        );
        assert_eq!(fs::read(root.join("bin/x64/game.exe")).unwrap(), data);
        let unpacked = apply(&root, Direction::Decompress, codec(), &cancel, &|_, _| {}).unwrap();
        assert_eq!(unpacked.changed_files, 2);
        for path in ["bin/x64/game.exe", "assets.pak"] {
            let meta = fs::symlink_metadata(root.join(path)).unwrap();
            assert!(!crate::modules::compression::adapters::afsc::is_compressed(
                &meta
            ));
        }
        assert_eq!(fs::read(root.join("assets.pak")).unwrap(), &data[..200_000]);
        assert_eq!(
            fs::read_link(root.join("link")).unwrap(),
            PathBuf::from("/etc/hosts")
        );
        let _ = fs::remove_dir_all(root);
    }

    /// `ORBIT_COMPRESS_DIR=/path cargo test live_compress -- --ignored`
    #[test]
    #[ignore = "compresses a real folder named by ORBIT_COMPRESS_DIR"]
    fn live_compress_a_real_folder() {
        let root = PathBuf::from(std::env::var("ORBIT_COMPRESS_DIR").unwrap());
        let totals = apply(
            &root,
            Direction::Compress,
            codec(),
            &AtomicBool::new(false),
            &|_, _| {},
        )
        .unwrap();
        eprintln!("compressed {totals:?}, saved {} bytes", totals.saved());
    }

    #[test]
    fn a_cancelled_or_missing_folder_does_nothing() {
        let cancel = AtomicBool::new(true);
        let root = scratch();
        fs::write(root.join("a.bin"), vec![b'a'; 100_000]).unwrap();
        let totals = apply(&root, Direction::Compress, codec(), &cancel, &|_, _| {}).unwrap();
        assert_eq!(totals, Totals::default());
        let missing = apply(
            &root.join("missing"),
            Direction::Compress,
            codec(),
            &AtomicBool::new(false),
            &|_, _| {},
        );
        assert_eq!(missing.unwrap(), Totals::default());
        assert!(codec().supported(&root));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn reports_initial_total_and_mid_file_byte_updates_for_large_files() {
        struct ChunkedMockCodec;
        struct ChunkedMockWorker;
        impl Codec for ChunkedMockCodec {
            fn supported(&self, _path: &Path) -> bool {
                true
            }
            fn is_scratch(&self, _file_name: &str) -> bool {
                false
            }
            fn worker(&self) -> Box<dyn crate::modules::compression::ports::codec::CodecWorker> {
                Box::new(ChunkedMockWorker)
            }
        }
        impl crate::modules::compression::ports::codec::CodecWorker for ChunkedMockWorker {
            fn compress(&mut self, _path: &Path) -> std::io::Result<Outcome> {
                Ok(Outcome::Skipped)
            }
            fn decompress(&mut self, _path: &Path) -> std::io::Result<Outcome> {
                Ok(Outcome::Skipped)
            }
            fn compress_with(
                &mut self,
                path: &Path,
                _cancel: &AtomicBool,
                on_bytes: &mut dyn FnMut(u64),
            ) -> std::io::Result<Outcome> {
                let len = fs::metadata(path)?.len();
                on_bytes(len / 4);
                on_bytes(len / 4);
                Ok(Outcome::Changed {
                    before: len,
                    after: len / 2,
                })
            }
        }

        let root = std::env::temp_dir().join(format!("orbit-tree-prog-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let data = vec![b'A'; 4 * 1024 * 1024];
        fs::write(root.join("big.pak"), &data).unwrap();
        let events = Mutex::new(Vec::<(u64, u64)>::new());
        let cancel = AtomicBool::new(false);
        let (totals, err) = apply_with_report(
            &root,
            Direction::Compress,
            &ChunkedMockCodec,
            &cancel,
            &|done, total| {
                events.lock().push((done, total));
            },
        )
        .unwrap();
        assert!(err.is_none());
        assert_eq!(totals.changed_files, 1);
        let events = events.into_inner();
        assert_eq!(events.first().copied(), Some((0, data.len() as u64)));
        assert!(
            events.iter().any(|&(d, t)| d > 0 && d < t),
            "expected mid-file progress updates before completion, got {events:?}"
        );
        assert_eq!(
            events.last().copied(),
            Some((data.len() as u64, data.len() as u64))
        );
        let _ = fs::remove_dir_all(root);
    }
}
