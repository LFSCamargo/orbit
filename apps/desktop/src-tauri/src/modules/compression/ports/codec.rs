//! The compression port: a codec compresses and decompresses one file in
//! place, so `tree` and `job` work the same for any codec.
use crate::modules::compression::structs::ports::Outcome;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub trait Codec: Send + Sync {
    /// Whether the volume holding `path` supports this codec.
    fn supported(&self, path: &Path) -> bool;
    /// A scratch file an interrupted run left behind, safe to delete.
    fn is_scratch(&self, file_name: &str) -> bool;
    /// One worker's state (scratch buffers); each thread gets its own.
    fn worker(&self) -> Box<dyn CodecWorker>;
}

pub trait CodecWorker {
    fn compress(&mut self, path: &Path) -> io::Result<Outcome>;
    fn decompress(&mut self, path: &Path) -> io::Result<Outcome>;

    /// Compresses `path` while honoring `cancel` mid-file and reporting
    /// processed logical bytes through `on_bytes`.
    fn compress_with(
        &mut self,
        path: &Path,
        _cancel: &AtomicBool,
        _on_bytes: &mut dyn FnMut(u64),
    ) -> io::Result<Outcome> {
        self.compress(path)
    }

    /// Decompresses `path` while honoring `cancel` mid-file and reporting
    /// processed logical bytes through `on_bytes`.
    fn decompress_with(
        &mut self,
        path: &Path,
        _cancel: &AtomicBool,
        _on_bytes: &mut dyn FnMut(u64),
    ) -> io::Result<Outcome> {
        self.decompress(path)
    }
}
