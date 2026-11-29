//! Data the compression ports exchange.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Bytes allocated on disk before and after.
    Changed {
        before: u64,
        after: u64,
    },
    Skipped,
}
