//! Cursor pagination over an ordered list.
use serde::Serialize;

/// Entries per page when a request names none.
pub const DEFAULT_LIMIT: usize = 48;
/// Largest page: Library asks for everything and pages per section on screen.
pub const MAX_LIMIT: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    pub cursor: usize,
    pub limit: usize,
}

impl PageRequest {
    pub fn new(cursor: Option<usize>, limit: Option<usize>) -> Self {
        Self {
            cursor: cursor.unwrap_or(0),
            limit: limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT),
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Page<T> {
    pub entries: Vec<T>,
    pub total: usize,
    pub next_cursor: Option<usize>,
}

/// One page of `items`, and the cursor of the next. O(n).
pub fn page<T>(items: Vec<T>, request: PageRequest) -> Page<T> {
    let total = items.len();
    let start = request.cursor.min(total);
    let next_cursor = (start + request.limit < total).then_some(start + request.limit);
    Page {
        entries: items.into_iter().skip(start).take(request.limit).collect(),
        total,
        next_cursor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_follow_the_cursor_and_stop_at_the_end() {
        let first = page((0..5).collect(), PageRequest::new(None, Some(2)));
        assert_eq!(
            first,
            Page {
                entries: vec![0, 1],
                total: 5,
                next_cursor: Some(2)
            }
        );
        let last = page((0..5).collect(), PageRequest::new(Some(4), Some(2)));
        assert_eq!(
            last,
            Page {
                entries: vec![4],
                total: 5,
                next_cursor: None
            }
        );
        let past = page(
            (0..5).collect::<Vec<i32>>(),
            PageRequest::new(Some(9), Some(2)),
        );
        assert!(past.entries.is_empty());
        assert_eq!(PageRequest::new(None, Some(0)).limit, 1);
        assert_eq!(PageRequest::new(None, Some(99_999)).limit, MAX_LIMIT);
        assert_eq!(PageRequest::new(None, None).limit, DEFAULT_LIMIT);
    }
}
