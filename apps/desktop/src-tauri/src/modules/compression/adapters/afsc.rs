//! APFS transparent compression for one file: the data goes LZFSE-compressed
//! into the resource fork, a `com.apple.decmpfs` header (type 12) says so, and
//! the `UF_COMPRESSED` flag makes macOS decompress it on every read. Programs,
//! games and Wine read the file exactly as before; a write makes macOS store
//! that file uncompressed again.
//!
//! Nothing is changed in place. The compressed copy is built beside the file
//! (`.name.orbit-afsc`), read back through the kernel and compared byte for
//! byte with the original, and only then renamed over it, keeping mode,
//! flags, times and extended attributes. Any doubt (hard links, another
//! owner, an existing resource fork, a file that changed meanwhile, poor
//! savings) leaves the file untouched. Compression uses Apple's
//! `libcompression`, so no third-party codec ships with Orbit.
pub use crate::modules::compression::adapters::common::Encoder;
use crate::modules::compression::adapters::common::{
    c_path, check, create_temp, eligible_path, finish_metadata, open_nofollow, read_full,
    unchanged, TransferProgress, BLOCK, KEEP_RATIO,
};
use crate::modules::compression::ports::codec::Codec;
use crate::modules::compression::ports::codec::CodecWorker;
use crate::modules::compression::structs::adapters::{Afsc, AfscWorker};
pub use crate::modules::compression::structs::ports::Outcome;
use std::ffi::{CStr, CString};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::macos::fs::MetadataExt as MacMetadataExt;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const DECMPFS: &CStr = c"com.apple.decmpfs";
const RESOURCE_FORK: &CStr = c"com.apple.ResourceFork";
const MAGIC: &[u8; 4] = b"fpmc";
/// LZFSE blocks in the resource fork.
const LZFSE_RESOURCE_FORK: u32 = 12;
/// Smaller files save nothing on 4 KiB allocation blocks.
pub const MIN_SIZE: u64 = 16 * 1024;
/// Resource-fork offsets are 32-bit.
const MAX_SIZE: u64 = 3 * 1024 * 1024 * 1024;
pub const TEMP_SUFFIX: &str = ".orbit-afsc";
const XATTR_LIST_LIMIT: usize = 64 * 1024;
const XATTR_VALUE_LIMIT: usize = 16 * 1024 * 1024;

pub fn is_compressed(meta: &fs::Metadata) -> bool {
    meta.st_flags() & libc::UF_COMPRESSED != 0
}

pub fn is_scratch(file_name: &str) -> bool {
    file_name.starts_with('.') && file_name.ends_with(TEMP_SUFFIX)
}

/// Bytes the file takes on disk (compressed files count their resource fork).
pub fn allocated(meta: &fs::Metadata) -> u64 {
    meta.blocks().saturating_mul(512)
}

/// The decmpfs header: magic, type, uncompressed size, little-endian.
pub fn decmpfs_header(uncompressed: u64) -> [u8; 16] {
    let mut header = [0u8; 16];
    header[..4].copy_from_slice(MAGIC);
    header[4..8].copy_from_slice(&LZFSE_RESOURCE_FORK.to_le_bytes());
    header[8..].copy_from_slice(&uncompressed.to_le_bytes());
    header
}

/// The resource fork's table: one offset per block plus the end.
pub fn offset_table(offsets: &[u32]) -> Vec<u8> {
    offsets
        .iter()
        .flat_map(|offset| offset.to_le_bytes())
        .collect()
}

fn write_fork(file: &File, data: &[u8], position: u64) -> io::Result<()> {
    let position =
        u32::try_from(position).map_err(|_| io::Error::other("resource fork too large"))?;
    // SAFETY: valid fd, NUL-terminated name, and a readable buffer of data.len() bytes.
    let rc = unsafe {
        libc::fsetxattr(
            file.as_raw_fd(),
            RESOURCE_FORK.as_ptr(),
            data.as_ptr().cast(),
            data.len(),
            position,
            0,
        )
    };
    check(rc)
}

fn set_xattr(file: &File, name: &CStr, value: &[u8]) -> io::Result<()> {
    // SAFETY: valid fd, NUL-terminated name, readable buffer.
    let rc = unsafe {
        libc::fsetxattr(
            file.as_raw_fd(),
            name.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        )
    };
    check(rc)
}

fn has_xattr(path: &CStr, name: &CStr) -> bool {
    // SAFETY: a size query (null buffer) on a NUL-terminated path.
    let size = unsafe {
        libc::getxattr(
            path.as_ptr(),
            name.as_ptr(),
            std::ptr::null_mut(),
            0,
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    size >= 0
}

/// Copies the source's extended attributes, except compression's own.
fn copy_xattrs(source: &CStr, target: &File) -> io::Result<()> {
    // SAFETY: size query on a NUL-terminated path.
    let size = unsafe {
        libc::listxattr(
            source.as_ptr(),
            std::ptr::null_mut(),
            0,
            libc::XATTR_NOFOLLOW,
        )
    };
    if size <= 0 {
        return Ok(());
    }
    let size = usize::try_from(size).unwrap_or(0).min(XATTR_LIST_LIMIT);
    let mut names = vec![0u8; size];
    // SAFETY: `names` holds `size` writable bytes.
    let got = unsafe {
        libc::listxattr(
            source.as_ptr(),
            names.as_mut_ptr().cast(),
            names.len(),
            libc::XATTR_NOFOLLOW,
        )
    };
    if got < 0 {
        return Err(io::Error::last_os_error());
    }
    names.truncate(usize::try_from(got).unwrap_or(0));
    for raw in names.split(|b| *b == 0).filter(|name| !name.is_empty()) {
        let Ok(name) = CString::new(raw) else {
            continue;
        };
        if name.as_c_str() == DECMPFS || name.as_c_str() == RESOURCE_FORK {
            continue;
        }
        // SAFETY: size query.
        let len = unsafe {
            libc::getxattr(
                source.as_ptr(),
                name.as_ptr(),
                std::ptr::null_mut(),
                0,
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        if len < 0 {
            continue;
        }
        let len = usize::try_from(len).unwrap_or(0);
        if len > XATTR_VALUE_LIMIT {
            return Err(io::Error::other("extended attribute too large"));
        }
        let mut value = vec![0u8; len];
        // SAFETY: `value` holds `len` writable bytes.
        let read = unsafe {
            libc::getxattr(
                source.as_ptr(),
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                libc::XATTR_NOFOLLOW,
            )
        };
        if read < 0 {
            return Err(io::Error::last_os_error());
        }
        value.truncate(usize::try_from(read).unwrap_or(0));
        set_xattr(target, &name, &value)?;
    }
    Ok(())
}

#[cfg(test)]
pub fn temp_path(path: &Path) -> Option<PathBuf> {
    crate::modules::compression::adapters::common::temp_path(path, TEMP_SUFFIX)
}

enum ContentVerify {
    Matches,
    Mismatch,
    Cancelled,
}

fn same_content(
    a: &Path,
    b: &Path,
    progress: &mut TransferProgress<'_>,
) -> io::Result<ContentVerify> {
    let (mut a, mut b) = (open_nofollow(a)?, open_nofollow(b)?);
    let (mut left, mut right) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        if progress.cancelled() {
            return Ok(ContentVerify::Cancelled);
        }
        let n = read_full(&mut a, &mut left)?;
        let m = read_full(&mut b, &mut right)?;
        if n != m || left[..n] != right[..m] {
            return Ok(ContentVerify::Mismatch);
        }
        if n == 0 {
            return Ok(ContentVerify::Matches);
        }
        progress.advance((n / 2) as u64);
    }
}

/// Compresses one file in place. O(size).
pub fn compress(path: &Path, encoder: &mut Encoder) -> io::Result<Outcome> {
    compress_with(path, encoder, &AtomicBool::new(false), &mut |_| {})
}

/// Compresses one file in place with mid-file progress reporting and cancellation. O(size).
pub fn compress_with(
    path: &Path,
    encoder: &mut Encoder,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> io::Result<Outcome> {
    let mut progress = TransferProgress::new(cancel, on_bytes);
    if progress.cancelled() {
        return Ok(Outcome::Skipped);
    }
    let meta = fs::symlink_metadata(path)?;
    if !eligible_path(path, &meta)
        || is_compressed(&meta)
        || meta.len() < MIN_SIZE
        || meta.len() > MAX_SIZE
    {
        return Ok(Outcome::Skipped);
    }
    let c_source = c_path(path)?;
    if has_xattr(&c_source, RESOURCE_FORK) {
        return Ok(Outcome::Skipped);
    }
    let mut source = open_nofollow(path)?;
    if !eligible_path(path, &source.metadata()?) {
        return Ok(Outcome::Skipped);
    }
    let (temp, mut guard) = create_temp(path, TEMP_SUFFIX)?;
    let blocks = meta.len().div_ceil(BLOCK as u64);
    let mut position = (blocks + 1) * 4;
    let limit = (meta.len() as f64 * KEEP_RATIO) as u64;
    let mut offsets = Vec::with_capacity(blocks as usize + 1);
    let mut buffer = vec![0u8; BLOCK];
    let mut total = 0u64;
    loop {
        if progress.cancelled() {
            return Ok(Outcome::Skipped);
        }
        let read = read_full(&mut source, &mut buffer)?;
        if read == 0 {
            break;
        }
        total += read as u64;
        let Some(compressed) = encoder.block(&buffer[..read]) else {
            return Ok(Outcome::Skipped);
        };
        offsets.push(u32::try_from(position).map_err(|_| io::Error::other("too large"))?);
        write_fork(&temp, compressed, position)?;
        position += compressed.len() as u64;
        if position > limit {
            return Ok(Outcome::Skipped);
        }
        progress.advance((read / 2) as u64);
    }
    if total != meta.len() || offsets.len() as u64 != blocks {
        return Ok(Outcome::Skipped);
    }
    offsets.push(u32::try_from(position).map_err(|_| io::Error::other("too large"))?);
    write_fork(&temp, &offset_table(&offsets), 0)?;
    copy_xattrs(&c_source, &temp)?;
    set_xattr(&temp, DECMPFS, &decmpfs_header(meta.len()))?;
    finish_metadata(&temp, &meta, Some(meta.st_flags() | libc::UF_COMPRESSED))?;
    drop(temp);
    let temp_path = guard.0.clone().ok_or(io::ErrorKind::NotFound)?;
    let written = fs::symlink_metadata(&temp_path)?;
    if !is_compressed(&written) || written.len() != meta.len() {
        return Err(io::Error::other(format!(
            "{} did not verify after compression",
            path.display()
        )));
    }
    match same_content(path, &temp_path, &mut progress)? {
        ContentVerify::Matches => {}
        ContentVerify::Cancelled => return Ok(Outcome::Skipped),
        ContentVerify::Mismatch => {
            return Err(io::Error::other(format!(
                "{} did not verify after compression",
                path.display()
            )));
        }
    }
    progress.flush();
    if !unchanged(path, &meta) {
        return Ok(Outcome::Skipped);
    }
    fs::rename(&temp_path, path)?;
    guard.0 = None;
    Ok(Outcome::Changed {
        before: allocated(&meta),
        after: allocated(&written),
    })
}

/// Stores one compressed file uncompressed again. O(size).
pub fn decompress(path: &Path) -> io::Result<Outcome> {
    decompress_with(path, &AtomicBool::new(false), &mut |_| {})
}

/// Stores one compressed file uncompressed again with mid-file progress reporting and cancellation. O(size).
pub fn decompress_with(
    path: &Path,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64),
) -> io::Result<Outcome> {
    let mut progress = TransferProgress::new(cancel, on_bytes);
    if progress.cancelled() {
        return Ok(Outcome::Skipped);
    }
    let meta = fs::symlink_metadata(path)?;
    if !eligible_path(path, &meta) || !is_compressed(&meta) {
        return Ok(Outcome::Skipped);
    }
    let c_source = c_path(path)?;
    let mut source = open_nofollow(path)?;
    if !eligible_path(path, &source.metadata()?) {
        return Ok(Outcome::Skipped);
    }
    let (mut temp, mut guard) = create_temp(path, TEMP_SUFFIX)?;
    let mut buffer = vec![0u8; 1 << 20];
    let mut copied = 0u64;
    loop {
        if progress.cancelled() {
            return Ok(Outcome::Skipped);
        }
        let read = read_full(&mut source, &mut buffer)?;
        if read == 0 {
            break;
        }
        temp.write_all(&buffer[..read])?;
        copied += read as u64;
        progress.advance(read as u64);
    }
    progress.flush();
    temp.flush()?;
    if copied != meta.len() {
        return Err(io::Error::other(format!(
            "{} read short while decompressing",
            path.display()
        )));
    }
    copy_xattrs(&c_source, &temp)?;
    finish_metadata(&temp, &meta, Some(meta.st_flags() & !libc::UF_COMPRESSED))?;
    drop(temp);
    if !unchanged(path, &meta) {
        return Ok(Outcome::Skipped);
    }
    let temp_path = guard.0.clone().ok_or(io::ErrorKind::NotFound)?;
    let written = fs::symlink_metadata(&temp_path)?;
    fs::rename(&temp_path, path)?;
    guard.0 = None;
    Ok(Outcome::Changed {
        before: allocated(&meta),
        after: allocated(&written),
    })
}

impl Codec for Afsc {
    fn supported(&self, path: &Path) -> bool {
        volume_supported(path)
    }

    fn is_scratch(&self, file_name: &str) -> bool {
        is_scratch(file_name)
    }

    fn worker(&self) -> Box<dyn CodecWorker> {
        Box::new(AfscWorker(Encoder::default()))
    }
}

impl CodecWorker for AfscWorker {
    fn compress(&mut self, path: &Path) -> io::Result<Outcome> {
        compress(path, &mut self.0)
    }

    fn decompress(&mut self, path: &Path) -> io::Result<Outcome> {
        decompress(path)
    }

    fn compress_with(
        &mut self,
        path: &Path,
        cancel: &AtomicBool,
        on_bytes: &mut dyn FnMut(u64),
    ) -> io::Result<Outcome> {
        compress_with(path, &mut self.0, cancel, on_bytes)
    }

    fn decompress_with(
        &mut self,
        path: &Path,
        cancel: &AtomicBool,
        on_bytes: &mut dyn FnMut(u64),
    ) -> io::Result<Outcome> {
        decompress_with(path, cancel, on_bytes)
    }
}

/// Whether the volume holding `path` supports decmpfs compression.
pub fn volume_supported(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut stats = std::mem::MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: NUL-terminated path and a writable statfs buffer.
    if unsafe { libc::statfs(c_path.as_ptr(), stats.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: statfs succeeded and filled the buffer.
    let stats = unsafe { stats.assume_init() };
    // SAFETY: f_fstypename is NUL-terminated by the kernel.
    let kind = unsafe { std::ffi::CStr::from_ptr(stats.f_fstypename.as_ptr()) };
    kind.to_bytes() == b"apfs"
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn scratch() -> PathBuf {
        // APFS home volume: /tmp may live elsewhere on some setups.
        let base = dirs::home_dir()
            .unwrap()
            .join("Library/Caches/orbit-afsc-tests");
        let dir = base.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn text(len: usize) -> Vec<u8> {
        b"Orbit game data block 0123456789 "
            .iter()
            .cycle()
            .take(len)
            .copied()
            .collect()
    }

    #[test]
    fn header_and_table_match_the_decmpfs_layout() {
        let header = decmpfs_header(0x0102_0304);
        assert_eq!(&header[..4], b"fpmc");
        assert_eq!(u32::from_le_bytes(header[4..8].try_into().unwrap()), 12);
        assert_eq!(
            u64::from_le_bytes(header[8..].try_into().unwrap()),
            0x0102_0304
        );
        assert_eq!(
            offset_table(&[12, 40, 41]),
            vec![12, 0, 0, 0, 40, 0, 0, 0, 41, 0, 0, 0]
        );
    }

    #[test]
    fn a_compressed_file_reads_back_identically_and_keeps_its_metadata() {
        let dir = scratch();
        let path = dir.join("data.pak");
        let content = text(BLOCK * 3 + 1234);
        fs::write(&path, &content).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o751)).unwrap();
        let before = fs::metadata(&path).unwrap();
        let outcome = compress(&path, &mut Encoder::default()).unwrap();
        let Outcome::Changed { before: was, after } = outcome else {
            panic!("expected compression, got {outcome:?}");
        };
        assert!(after < was);
        let meta = fs::symlink_metadata(&path).unwrap();
        assert!(is_compressed(&meta));
        assert_eq!(meta.len(), content.len() as u64);
        assert_eq!(meta.mode() & 0o7777, 0o751);
        assert_eq!(meta.mtime(), before.mtime());
        assert_eq!(fs::read(&path).unwrap(), content);
        assert!(!temp_path(&path).unwrap().exists());
        // Already compressed: nothing to do.
        assert_eq!(
            compress(&path, &mut Encoder::default()).unwrap(),
            Outcome::Skipped
        );
        assert!(matches!(
            decompress(&path).unwrap(),
            Outcome::Changed { .. }
        ));
        let meta = fs::symlink_metadata(&path).unwrap();
        assert!(!is_compressed(&meta));
        assert_eq!(meta.mode() & 0o7777, 0o751);
        assert_eq!(fs::read(&path).unwrap(), content);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_compressed_executable_still_runs() {
        let dir = scratch();
        let path = dir.join("game.sh");
        let mut script = b"#!/bin/sh\necho orbit-ok\n".to_vec();
        script.extend(std::iter::repeat_n(b'#', 64 * 1024));
        script.push(b'\n');
        fs::write(&path, &script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(
            compress(&path, &mut Encoder::default()).unwrap(),
            Outcome::Changed { .. }
        ));
        let output = std::process::Command::new(&path).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "orbit-ok");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn small_random_linked_and_symlinked_files_are_left_alone() {
        let dir = scratch();
        let small = dir.join("small.ini");
        fs::write(&small, text(1024)).unwrap();
        assert_eq!(
            compress(&small, &mut Encoder::default()).unwrap(),
            Outcome::Skipped
        );
        // Already-compressed data (like a game's .pak) saves nothing.
        let random = dir.join("random.bin");
        let noise: Vec<u8> = (0..BLOCK * 2).map(|_| rand::random::<u8>()).collect();
        fs::write(&random, &noise).unwrap();
        assert_eq!(
            compress(&random, &mut Encoder::default()).unwrap(),
            Outcome::Skipped
        );
        assert_eq!(fs::read(&random).unwrap(), noise);
        assert!(!temp_path(&random).unwrap().exists());
        let linked = dir.join("linked.bin");
        fs::write(&linked, text(BLOCK * 2)).unwrap();
        fs::hard_link(&linked, dir.join("other-name.bin")).unwrap();
        assert_eq!(
            compress(&linked, &mut Encoder::default()).unwrap(),
            Outcome::Skipped
        );
        let symlink = dir.join("symlink.bin");
        std::os::unix::fs::symlink(&random, &symlink).unwrap();
        assert_eq!(
            compress(&symlink, &mut Encoder::default()).unwrap(),
            Outcome::Skipped
        );
        assert_eq!(decompress(&small).unwrap(), Outcome::Skipped);
        let _ = fs::remove_dir_all(dir);
    }
}
