//! What undo does with the firmware: the order goes back from the record, and
//! the entries of ours that were not there before the run are deleted.

use rachi_host::Host;

use super::boot_state::BootState;
use crate::error::Result;
use crate::record::Record;
use crate::reverse::Outcome;

/// The order the record kept, when the firmware has another now.
pub(crate) fn restore_order(host: &mut dyn Host, record: &Record) -> Result<Outcome> {
    let Some(before) = BootState::kept(host, record)? else {
        return Ok(Outcome::Nothing);
    };
    let now = BootState::read(host)?;
    if before.order.is_empty() || now.order == before.order {
        return Ok(Outcome::Nothing);
    }
    let joined = before.order.join(",");
    let argv = ["efibootmgr", "--boot-order", joined.as_str()];
    host.run(&argv, None)?.checked(&argv)?;
    Ok(Outcome::Reversed(format!(
        "put the boot order back to {joined}"
    )))
}

/// Deletes the entries labelled as ours that the record does not know.
pub(crate) fn delete_entries(host: &mut dyn Host, record: &Record) -> Result<Outcome> {
    let Some(before) = BootState::kept(host, record)? else {
        return Ok(Outcome::Nothing);
    };
    let now = BootState::read(host)?;
    let numbers: Vec<String> = now
        .ours_since(&before)
        .iter()
        .map(|entry| entry.number.clone())
        .collect();
    for number in &numbers {
        let argv = [
            "efibootmgr",
            "--delete-bootnum",
            "--bootnum",
            number.as_str(),
        ];
        host.run(&argv, None)?.checked(&argv)?;
    }
    Ok(match numbers.is_empty() {
        true => Outcome::Nothing,
        false => Outcome::Reversed(format!("deleted the boot entry {}", numbers.join(", "))),
    })
}
