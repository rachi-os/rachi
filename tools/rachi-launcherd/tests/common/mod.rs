//! Providers for tests: one that answers at once and one that waits for a release.

use std::sync::Mutex;
use std::sync::mpsc::Receiver;

use rachi_launcher_core::{Item, ItemKind, Mode, Provider, ProviderError, Query};

pub fn item(title: &str) -> Item {
    Item {
        kind: ItemKind::Other,
        title: title.to_owned(),
        subtitle: String::new(),
        icon_name: String::new(),
        action_id: format!("test:{title}"),
    }
}

/// Answers the text of the query as one row; for the text `slow` it first waits until the sender of
/// its channel sends or is dropped.
pub struct Gated {
    pub release: Mutex<Receiver<()>>,
}

impl Provider for Gated {
    fn name(&self) -> &str {
        "gated"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Default]
    }

    fn query(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.text == "slow" {
            let _ = self.release.lock().unwrap().recv();
        }
        Ok(vec![item(&query.text)])
    }
}
