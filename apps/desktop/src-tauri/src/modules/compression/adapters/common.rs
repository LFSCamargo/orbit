//! Shared LZFSE (Apple `libcompression`) encoder/decoder and safe POSIX
//! temp-file + metadata helpers reused across `afsc` and `pack` codecs.
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Both AFSC decmpfs and `ORBZPACK` use 64 KiB blocks.
pub const BLOCK: usize = 0x10000;
pub const COMPRESSION_LZFSE: u32 = 0x801;
/// Keep compressed files only when saving at least 5%.
pub const KEEP_RATIO: f64 = 0.95;

#[link(name = "compression")]
extern "C" {
    fn compression_encode_scratch_buffer_size(algorithm: u32) -> usize;
    fn compression_encode_buffer(
        dst: *mut u8,
        dst_size: usize,
        src: *const u8,
        src_size: usize,
        scratch: *mut libc::c_void,
        algorithm: u32,
    ) -> usize;
}

/// Reusable LZFSE block encoder with per-worker scratch buffers.
pub struct Encoder {
    scratch: Vec<u8>,
    out: Vec<u8>,
}

impl Default for Encoder {
    fn default() -> Self {
        // SAFETY: pure size query into libcompression.
        let size = unsafe { compression_encode_scratch_buffer_size(COMPRESSION_LZFSE) };
        Self {
            scratch: vec![0; size.max(1)],
            out: vec![0; BLOCK + 4096],
        }
    }
}

impl Encoder {
    /// One compressed block, or `None` when libcompression could not encode it.
    pub fn block(&mut self, src: &[u8]) -> Option<&[u8]> {
        if src.is_empty() || src.len() > BLOCK {
            return None;
        }
        // SAFETY: `out` has `out.len()` writable bytes, `src` is valid, and `scratch`
        // matches the size libcompression requested.
        let written = unsafe {
            compression_encode_buffer(
                self.out.as_mut_ptr(),
                self.out.len(),
                src.as_ptr(),
                src.len(),
                self.scratch.as_mut_ptr().cast(),
                COMPRESSION_LZFSE,
            )
        };
        (written > 0).then(|| &self.out[..written])
    }
}

pub fn check(rc: libc::c_int) -> io::Result<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

pub fn c_path(path: &Path) -> io::Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| io::ErrorKind::InvalidInput.into())
}

pub fn temp_path(path: &Path, suffix: &str) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    Some(path.with_file_name(format!(".{name}{suffix}")))
}

/// Removes the hidden staging file unless renamed over the target.
pub struct TempGuard(pub Option<PathBuf>);

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn create_temp(path: &Path, suffix: &str) -> io::Result<(File, TempGuard)> {
    let temp = temp_path(path, suffix).ok_or(io::ErrorKind::InvalidInput)?;
    if fs::symlink_metadata(&temp).is_ok_and(|meta| meta.is_file()) {
        fs::remove_file(&temp)?;
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temp)?;
    Ok((file, TempGuard(Some(temp))))
}

pub fn open_nofollow(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

pub fn read_full(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
    Ok(filled)
}

/// Files Orbit may rewrite: regular, single-link, owned by the current user
/// (or `_unknown` UID 99 on macOS external volumes ignoring ownership, provided
/// the file is writable by the current user).
pub fn eligible(meta: &fs::Metadata) -> bool {
    // SAFETY: geteuid never fails.
    meta.is_file() && meta.nlink() == 1 && meta.uid() == unsafe { libc::geteuid() }
}

/// Ownership check extended for external macOS volumes mounted with ignored
/// ownership (`_unknown` UID 99) when the OS confirms write access.
pub fn eligible_path(path: &Path, meta: &fs::Metadata) -> bool {
    if eligible(meta) {
        return true;
    }
    const UNKNOWN_UID: u32 = 99;
    if !meta.is_file() || meta.nlink() != 1 || meta.uid() != UNKNOWN_UID {
        return false;
    }
    c_path(path).is_ok_and(|c| {
        // SAFETY: NUL-terminated path passed to access(2) for write check.
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    })
}

/// Batches mid-file byte progress reports (~1 MiB stride) and exposes quick
/// cancellation checks across chunked compression/decompression loops.
pub struct TransferProgress<'a> {
    cancel: &'a AtomicBool,
    on_bytes: &'a mut dyn FnMut(u64),
    pending: u64,
}

impl<'a> TransferProgress<'a> {
    pub fn new(cancel: &'a AtomicBool, on_bytes: &'a mut dyn FnMut(u64)) -> Self {
        Self {
            cancel,
            on_bytes,
            pending: 0,
        }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn advance(&mut self, bytes: u64) {
        self.pending = self.pending.saturating_add(bytes);
        if self.pending >= (1 << 20) {
            self.flush();
        }
    }

    pub fn flush(&mut self) {
        if self.pending > 0 {
            let report = std::mem::take(&mut self.pending);
            (self.on_bytes)(report);
        }
    }
}

/// Same inode, size, and modification time as when compression started.
pub fn unchanged(path: &Path, before: &fs::Metadata) -> bool {
    fs::symlink_metadata(path).is_ok_and(|now| {
        now.ino() == before.ino()
            && now.len() == before.len()
            && now.mtime() == before.mtime()
            && now.mtime_nsec() == before.mtime_nsec()
    })
}

fn best_effort_foreign_meta(res: io::Result<()>, tolerate_foreign: bool) -> io::Result<()> {
    if !tolerate_foreign {
        return res;
    }
    match res {
        Ok(()) => Ok(()),
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied
            ) || matches!(
                err.raw_os_error(),
                Some(libc::ENOTSUP | libc::EPERM | libc::EINVAL)
            ) =>
        {
            Ok(())
        }
        Err(err) => Err(err),
    }
}

/// Copies permissions, optional BSD flags, and timestamps onto the staged file.
/// Non-APFS foreign filesystems (such as exFAT) may reject POSIX mode/time calls;
/// tolerate unsupported/permission-denied metadata errors when `flags` is `None`.
pub fn finish_metadata(file: &File, meta: &fs::Metadata, flags: Option<u32>) -> io::Result<()> {
    let tolerate_foreign = flags.is_none();
    let fd = file.as_raw_fd();
    // SAFETY: valid fd; mode masked to plain rwx bits (never setuid/setgid/sticky).
    best_effort_foreign_meta(
        check(unsafe { libc::fchmod(fd, (meta.mode() & 0o0777) as libc::mode_t) }),
        tolerate_foreign,
    )?;
    if let Some(flags) = flags {
        // SAFETY: valid fd.
        check(unsafe { libc::fchflags(fd, flags) })?;
    }
    let times = [
        libc::timespec {
            tv_sec: meta.atime(),
            tv_nsec: meta.atime_nsec(),
        },
        libc::timespec {
            tv_sec: meta.mtime(),
            tv_nsec: meta.mtime_nsec(),
        },
    ];
    // SAFETY: valid fd and two-element timespec array.
    best_effort_foreign_meta(
        check(unsafe { libc::futimens(fd, times.as_ptr()) }),
        tolerate_foreign,
    )
}
