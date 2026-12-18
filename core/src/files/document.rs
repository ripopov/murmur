//! Fetch only a selected, authenticated document. Closing the viewer cancels
//! a queued job and interrupts its next read if the transfer has begun.
use super::{Control, Read, Result, Session};
use crate::quote::safe_id;

pub const DOCUMENT_LIMIT: usize = 24 * 1024 * 1024;
const LARGE: &str = "Preview limit is 24 MiB. Save the original to view this file.";
const UNAVAILABLE: &str = "Unable to load this document.";
const ACCESS: &str = "This document is unavailable or you no longer have permission to view it.";

impl Session {
    pub(crate) fn document_event(&self, id: &str, control: &Control) -> crate::Event {
        crate::Event::Document(control.id(), self.document(id, control))
    }
    pub(super) fn document(&self, id: &str, control: &Control) -> Result<Vec<u8>> {
        control.check()?;
        if !safe_id(id) {
            return Err(UNAVAILABLE);
        }
        let response = self
            .get(&format!("files/{id}"))
            .send()
            .map_err(|_| UNAVAILABLE)?;
        match response.status().as_u16() {
            200 => {}
            401 | 403 | 404 | 410 => return Err(ACCESS),
            _ => return Err(UNAVAILABLE),
        }
        let expected = response.content_length();
        read(
            control.reader(response, expected, 0, 1),
            expected,
            DOCUMENT_LIMIT as u64,
        )
    }
}

fn read(data: impl Read, expected: Option<u64>, limit: u64) -> Result<Vec<u8>> {
    if expected.is_some_and(|size| size > limit) {
        return Err(LARGE);
    }
    let mut bytes = Vec::new();
    data.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| UNAVAILABLE)?;
    if bytes.len() as u64 > limit {
        return Err(LARGE);
    }
    if bytes.is_empty() || expected.is_some_and(|size| size != bytes.len() as u64) {
        return Err(UNAVAILABLE);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Command, Event,
        fixture::{self, Exchange},
    };
    use serde_json::json;

    #[test]
    fn only_a_complete_bounded_document_is_returned() {
        let data = b"abc".as_slice();
        assert_eq!(read(data, None, 2), Err(LARGE));
        assert_eq!(read(data, Some(4), 3), Err(LARGE));
        assert_eq!(read(data, Some(4), 4), Err(UNAVAILABLE));
        assert_eq!(read(data, None, 3), Ok(data.to_vec()));
        assert_eq!(read(&[][..], None, 3), Err(UNAVAILABLE));
    }

    #[test]
    fn preserves_access_errors_and_correlates_queued_reads() -> fixture::Test {
        fixture::run(
            vec![
                Exchange::new("GET", "files/denied", json!(null)).status(403),
                Exchange::new("GET", "files/busy", json!(null)).status(503),
                Exchange::new("GET", "files/book", json!("hello")),
            ],
            |s| {
                let stop = Control::default();
                assert!(stop.cancel());
                assert!(s.document("book", &stop).is_err());
                assert!(s.document("../files", &Control::default()).is_err());
                assert_eq!(s.document("denied", &Control::default()), Err(ACCESS));
                assert_eq!(s.document("busy", &Control::default()), Err(UNAVAILABLE));
                let handle = Control::default();
                let id = handle.id();
                let Event::Document(ticket, reply) =
                    s.execute(Command::Document("book".into(), handle))?
                else {
                    return Err("Missing document reply".into());
                };
                assert_eq!(id, ticket);
                assert_eq!(reply?, br#""hello""#);
                Ok(())
            },
        )
    }
}
