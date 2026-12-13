//! The firmware's boot menu as `efibootmgr` prints it, and the copy of it
//! the record keeps.

use std::path::PathBuf;

use rachi_host::Host;
use serde::{Deserialize, Serialize};

use super::{BOOT_LABEL, failure};
use crate::error::Result;
use crate::record::Record;

const FILE: &str = "boot-order.json";
const ORDER_PREFIX: &str = "BootOrder:";
const NUMBER_DIGITS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BootEntry {
    pub number: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BootState {
    /// The numbers in the order the firmware tries them.
    pub order: Vec<String>,
    pub entries: Vec<BootEntry>,
}

impl BootState {
    pub fn parse(text: &str) -> Self {
        let mut state = Self::default();
        for line in text.lines() {
            if let Some(order) = line.strip_prefix(ORDER_PREFIX) {
                state.order = order
                    .split(',')
                    .map(|number| number.trim().to_owned())
                    .filter(|number| !number.is_empty())
                    .collect();
            } else if let Some(entry) = entry_of(line) {
                state.entries.push(entry);
            }
        }
        state
    }

    /// What the firmware holds now.
    pub fn read(host: &mut dyn Host) -> Result<Self> {
        let argv = ["efibootmgr"];
        let output = host.query(&argv)?;
        if !output.success() {
            return Err(failure(
                "read the boot menu",
                String::from_utf8_lossy(&output.stderr).trim(),
            ));
        }
        Ok(Self::parse(&output.stdout_text()))
    }

    fn path(record: &Record) -> PathBuf {
        record.dir().join(FILE)
    }

    pub fn keep(&self, host: &mut dyn Host, record: &Record) -> Result<()> {
        record.write(host, FILE, &serde_json::to_vec_pretty(self)?)
    }

    /// The menu as it was before the run; `None` before `keep_their_loader_entry`.
    pub fn kept(host: &mut dyn Host, record: &Record) -> Result<Option<Self>> {
        let Some(bytes) = host.read(&Self::path(record))? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_slice(&bytes)?))
    }

    pub fn has(&self, number: &str) -> bool {
        self.entries.iter().any(|entry| entry.number == number)
    }

    /// The entries of ours that were not in `before`.
    pub fn ours_since<'state>(&'state self, before: &Self) -> Vec<&'state BootEntry> {
        self.entries
            .iter()
            .filter(|entry| entry.label == BOOT_LABEL && !before.has(&entry.number))
            .collect()
    }
}

/// `Boot0001* Arch Linux<TAB>HD(...)` and `Boot0002  Hidden<TAB>...`.
fn entry_of(line: &str) -> Option<BootEntry> {
    let rest = line.strip_prefix("Boot")?;
    let number = rest.get(..NUMBER_DIGITS)?;
    if !number.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let after = rest[NUMBER_DIGITS..].trim_start_matches('*');
    let label = after.split('\t').next()?.trim();
    Some(BootEntry {
        number: number.to_owned(),
        label: label.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_is_read_from_the_output_of_efibootmgr() {
        let text = "BootCurrent: 0001\nTimeout: 1 seconds\nBootOrder: 0001,0000\n\
Boot0000* UEFI Shell\tFvVol(x)\nBoot0001* Arch Linux\tHD(1,GPT)/File(\\EFI\\grub.efi)\n\
Boot0002  Hidden one\tVenHw()\n";
        let state = BootState::parse(text);
        assert_eq!(state.order, ["0001", "0000"]);
        let labels: Vec<&str> = state.entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["UEFI Shell", "Arch Linux", "Hidden one"]);
    }

    #[test]
    fn only_entries_that_were_not_there_before_are_ours() {
        let before = BootState::parse("BootOrder: 0000\nBoot0000* RachiOS\tx\n");
        let now = BootState::parse("BootOrder: 0000\nBoot0000* RachiOS\tx\nBoot0003* RachiOS\ty\n");
        let ours = now.ours_since(&before);
        assert_eq!(ours.len(), 1);
        assert_eq!(ours[0].number, "0003");
    }
}
