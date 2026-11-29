//! Bounded snapshots of the process table. Every caller shares one `ps` call
//! by absolute path (no PATH lookup) and one size cap.
use std::process::Command;

/// A listing larger than this is refused rather than parsed.
const LISTING_LIMIT: usize = 8 * 1024 * 1024;

/// The columns a listing holds, one process per line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    /// `pid command`.
    PidCommand,
    /// `pid command` followed by the process's environment.
    PidCommandEnv,
    /// `command` followed by the process's environment.
    CommandEnv,
}

impl Listing {
    fn args(self) -> [&'static str; 3] {
        match self {
            Self::PidCommand => ["axww", "-o", "pid=,command="],
            Self::PidCommandEnv => ["axeww", "-o", "pid=,command="],
            Self::CommandEnv => ["axeww", "-o", "command="],
        }
    }
}

/// The process table, or `None` when `ps` fails or prints more than 8 MiB.
pub fn listing(kind: Listing) -> Option<String> {
    let output = Command::new("/bin/ps").args(kind.args()).output().ok()?;
    within_limit(&output.stdout)
}

fn within_limit(stdout: &[u8]) -> Option<String> {
    (stdout.len() <= LISTING_LIMIT).then(|| String::from_utf8_lossy(stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_oversized_listing_is_refused() {
        assert_eq!(within_limit(b"1 /bin/zsh").as_deref(), Some("1 /bin/zsh"));
        assert!(within_limit(&vec![b'x'; LISTING_LIMIT + 1]).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn lists_this_process() {
        let own = std::process::id().to_string();
        let listing = listing(Listing::PidCommand).expect("ps runs");
        assert!(listing
            .lines()
            .any(|line| line.split_whitespace().next() == Some(own.as_str())));
    }
}
