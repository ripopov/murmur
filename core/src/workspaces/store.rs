use super::Layout;
use crate::{Accounts, Result, Writer, storage::Store};

const LOCKED: &str = "Workspace settings are locked. The original file is preserved.";
const ERROR: &str = "Could not save your workspace settings";

pub struct Device {
    pub layout: Layout,
    pub writer: Writer<Layout>,
    pub errors: async_channel::Receiver<&'static str>,
}

impl Device {
    /// Read the encrypted local catalog on the same worker that restores the
    /// credential index. An incomplete vault response cannot prove removals.
    ///
    /// # Errors
    /// Missing key, unreadable catalog or invalid stored relationships.
    pub fn open(accounts: &Accounts) -> Result<Self> {
        let store = Store::open_named("murmur-layout", "workspaces-v1").map_err(|_| LOCKED)?;
        let mut layout: Layout = store.read().map_err(|_| LOCKED)?;
        let keys = accounts
            .entries
            .iter()
            .filter_map(|login| login.expected.as_ref().map(|a| a.id().to_owned()))
            .collect::<Vec<_>>();
        layout.reconcile(&keys, accounts.issue.is_none());
        let (reports, errors) = async_channel::bounded(1);
        let writer = Writer::new(move |next: &Layout| {
            if next.validate(next.keys()).is_err() || store.write(next).is_err() {
                let _ = reports.try_send(ERROR);
            }
        });
        Ok(Self {
            layout,
            writer,
            errors,
        })
    }
}
