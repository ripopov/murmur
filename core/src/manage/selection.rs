//! Group and individual picks share one ordered list. Each bounded request
//! rechecks permissions. Stop after a partial failure and retain unsent names.
use super::{Candidates, Invitations, Request, SELECTION_LIMIT};
use std::collections::BTreeMap;

pub struct Pick {
    pub username: String,
    pub issue: Option<&'static str>,
}

#[derive(Default)]
pub struct Selection {
    people: BTreeMap<String, Pick>,
    pub added: u64,
    pub existing: u64,
    pub stopped: bool,
}
impl Selection {
    #[must_use]
    pub const fn people(&self) -> &BTreeMap<String, Pick> {
        &self.people
    }
    pub fn toggle(&mut self, id: &str, name: &str) {
        if self.people.remove(id).is_none() && !name.is_empty() {
            self.people.insert(
                id.into(),
                Pick {
                    username: name.into(),
                    issue: None,
                },
            );
        }
    }
    pub fn include(&mut self, roster: &Candidates) {
        for (id, name) in &roster.users {
            self.people.entry(id.clone()).or_insert_with(|| Pick {
                username: name.clone(),
                issue: None,
            });
        }
    }
    fn batch(&self) -> Option<Request> {
        (!self.people.is_empty())
            .then(|| Request::Add(self.people.keys().take(SELECTION_LIMIT).cloned().collect()))
    }
    pub fn begin(&mut self) -> Option<Request> {
        self.added = 0;
        self.existing = 0;
        self.stopped = false;
        self.batch()
    }
    pub fn acknowledge(&mut self, request: &Request, outcome: &Invitations) -> Option<Request> {
        let Request::Add(sent) = request else {
            return None;
        };
        self.added += outcome.added;
        self.existing += outcome.existing;
        for id in sent {
            if let Some(reason) = outcome.failed.get(id) {
                if let Some(pick) = self.people.get_mut(id) {
                    pick.issue = Some(reason);
                }
            } else {
                self.people.remove(id);
            }
        }
        if outcome.failed.is_empty() && !self.stopped {
            self.batch()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_groups_retry_and_stop_leave_just_unfinished_members() {
        let mut list = Selection::default();
        list.toggle("a", "first");
        list.toggle("a", "");
        list.toggle("removed", "");
        assert!(list.begin().is_none());
        let everyone = Candidates {
            users: (0..70)
                .map(|i| (format!("p{i:02}"), format!("name{i}")))
                .collect(),
            ..Candidates::default()
        };
        list.include(&everyone);
        list.include(&everyone);
        list.toggle("p11", "name11");
        assert_eq!(list.people().len(), 69);
        let first = list.begin().expect("first batch");
        assert!(
            matches!(&first,Request::Add(ids) if ids.len()==32&&!ids.contains(&"p11".to_owned()))
        );
        let second = list
            .acknowledge(
                &first,
                &Invitations {
                    added: 29,
                    existing: 3,
                    ..Invitations::default()
                },
            )
            .expect("second batch");
        let failed = Invitations {
            added: 31,
            existing: 0,
            failed: BTreeMap::from([("p33".into(), "No permission")]),
        };
        assert!(list.acknowledge(&second, &failed).is_none());
        assert_eq!((list.added, list.existing, list.people().len()), (60, 3, 6));
        assert_eq!(list.people()["p33"].issue, Some("No permission"));
        let retry = list.begin().expect("retry");
        assert!(
            list.acknowledge(
                &retry,
                &Invitations {
                    added: 6,
                    ..Invitations::default()
                }
            )
            .is_none()
        );
        assert!(list.people().is_empty());
        list.include(&everyone);
        let batch = list.begin().expect("begin again");
        list.stopped = true;
        assert!(
            list.acknowledge(
                &batch,
                &Invitations {
                    added: 32,
                    ..Invitations::default()
                }
            )
            .is_none()
        );
        assert_eq!(list.people().len(), 38);
    }
}
