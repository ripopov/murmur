//! Page boundaries come from unfiltered HTTP results. A failed request never
//! implies the end of the directory, even when later requests already succeeded.
use crate::Result;
use std::{collections::BTreeMap, ops::Range};
use uuid::Uuid;

pub(super) const SIZE: usize = 50;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Ticket {
    id: Uuid,
    pub(super) page: usize,
}
enum Part<T> {
    Pending(Ticket),
    Failed(&'static str),
    Ready(Vec<T>),
}

pub struct Batch<T> {
    pub(super) rows: Vec<T>,
    pub(super) extent: usize,
}

pub struct Pages<T> {
    parts: BTreeMap<usize, Part<T>>,
    end: Option<usize>,
}
impl<T> Default for Pages<T> {
    fn default() -> Self {
        Self {
            parts: BTreeMap::new(),
            end: None,
        }
    }
}
impl<T> Pages<T> {
    pub(super) fn waiting(&self, ticket: Ticket) -> bool {
        matches!(self.parts.get(&ticket.page),Some(Part::Pending(active)) if *active==ticket)
    }
    pub(super) fn retain(&mut self, check: impl Fn(&T) -> bool) {
        for part in self.parts.values_mut() {
            if let Part::Ready(rows) = part {
                rows.retain(&check);
            }
        }
    }
    pub(super) fn reserve(&mut self, range: Range<usize>) -> Vec<Ticket> {
        if range.is_empty() {
            return vec![];
        }
        // One viewport can ask for more than one page. Bound work for a
        // wildly oversized range and let subsequent passes fill the gaps.
        let mut tickets = vec![];
        for page in (range.start / SIZE..=(range.end - 1) / SIZE).take(4) {
            if self.end.is_some_and(|end| page * SIZE >= end) {
                break;
            }
            self.parts.entry(page).or_insert_with(|| {
                let ticket = Ticket {
                    id: Uuid::new_v4(),
                    page,
                };
                tickets.push(ticket);
                Part::Pending(ticket)
            });
        }
        tickets
    }
    pub(super) fn complete(
        &mut self,
        ticket: Ticket,
        response: Result<Batch<T>>,
        search: bool,
    ) -> bool {
        if !self.waiting(ticket) {
            return false;
        }
        let start = ticket.page * SIZE;
        let part = match response {
            Ok(batch) => {
                if search || batch.extent < SIZE {
                    let bound = start.saturating_add(batch.extent);
                    self.end = Some(self.end.map_or(bound, |n| n.min(bound)));
                    self.parts.retain(|page, _| *page * SIZE < bound);
                }
                Part::Ready(batch.rows)
            }
            Err(error) => Part::Failed(error),
        };
        if self.end.is_none_or(|end| start < end) {
            self.parts.insert(ticket.page, part);
        }
        true
    }
    pub(super) fn reserve_next(&mut self) -> Vec<Ticket> {
        if self.loading() || self.failure().is_some() {
            return vec![];
        }
        let start = self.contiguous();
        self.reserve(start..start.saturating_add(SIZE))
    }
    fn contiguous(&self) -> usize {
        let mut next = 0;
        for (&page, part) in &self.parts {
            if page != next || !matches!(part, Part::Ready(_)) {
                break;
            }
            next += 1;
        }
        next * SIZE
    }
    #[must_use]
    pub fn more(&self) -> bool {
        self.end.is_none_or(|end| self.contiguous() < end)
    }
    #[must_use]
    pub fn loading(&self) -> bool {
        self.parts
            .values()
            .any(|part| matches!(part, Part::Pending(_)))
    }
    #[must_use]
    pub fn failure(&self) -> Option<&'static str> {
        self.parts.values().find_map(|part| {
            if let Part::Failed(e) = part {
                Some(*e)
            } else {
                None
            }
        })
    }
    pub fn retry(&mut self) {
        self.parts
            .retain(|_, part| !matches!(part, Part::Failed(_)));
    }
    pub fn rows(&self) -> impl Iterator<Item = &T> {
        self.parts
            .values()
            .filter_map(|part| {
                if let Part::Ready(rows) = part {
                    Some(rows)
                } else {
                    None
                }
            })
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn chunk(len: usize) -> Result<Batch<usize>> {
        if len > SIZE {
            return Err("too many rows");
        }
        Ok(Batch {
            rows: (0..len).collect(),
            extent: len,
        })
    }
    #[test]
    fn overlapping_demand_stale_completion_and_failure_recovery() {
        let mut list = Pages::default();
        assert_eq!(list.reserve(20..20), []);
        let first = list.reserve(0..20)[0];
        let pending = list.reserve(15..SIZE + 1);
        assert!(list.loading());
        assert_eq!(pending.len(), 1);
        assert!(list.complete(first, Err("failed"), false));
        assert!(list.complete(pending[0], chunk(3), false));
        assert!(list.more() && !list.loading());
        assert_eq!(list.failure(), Some("failed"));
        assert_eq!(list.reserve_next(), []);
        list.retry();
        let again = list.reserve_next()[0];
        assert!(!list.complete(first, chunk(2), false));
        assert!(list.complete(again, chunk(SIZE), false));
        assert!(!list.more());
        assert_eq!(list.rows().count(), SIZE + 3);
        assert_eq!(list.reserve_next(), []);
    }
    #[test]
    fn earlier_short_page_retires_farther_rows_and_late_full_pages() {
        let mut list = Pages::default();
        let ids = list.reserve(0..usize::MAX);
        assert_eq!(ids.len(), 4);
        assert!(list.complete(ids[2], chunk(1), false));
        assert!(list.complete(ids[0], chunk(4), false));
        assert!(!list.complete(ids[1], chunk(SIZE), false));
        assert_eq!(list.rows().count(), 4);
        assert!(!list.more() && !list.loading());
    }
    #[test]
    fn empty_page_full_search_and_filtered_slots() {
        let mut list = Pages::default();
        let ticket = list.reserve_next()[0];
        assert!(list.complete(
            ticket,
            Ok(Batch {
                rows: vec![1],
                extent: SIZE
            }),
            false
        ));
        assert!(list.more());
        let end = list.reserve_next()[0];
        assert!(list.complete(end, chunk(0), false));
        assert!(!list.more() && list.rows().count() == 1);
        list = Pages::default();
        let search = list.reserve_next()[0];
        assert!(list.complete(search, chunk(SIZE), true));
        assert!(!list.more() && list.reserve_next().is_empty());
    }
}
