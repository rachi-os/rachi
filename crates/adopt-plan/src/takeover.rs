//! Whether Limine and a UKI may be put on the machine beside their boot
//! loader (spec 02.6, the row "ESP и раскладка допускают наш загрузчик").

use install_model::{ESP_MINIMUM, MIB};
use schemars::JsonSchema;
use serde::Serialize;

use crate::facts::{Bootloader, BootloaderFacts, Firmware};
use crate::wanted::package_names;

/// Free room on the boot partition that ours needs: the UKI, the UKI of the
/// last good entry and the copy kept while a rollback is under way (ADR-0050),
/// three images of up to 150 MiB, and Limine itself.
pub const FREE_BYTES_NEEDED: u64 = 512 * MIB;

/// The tools the takeover steps run; adopt installs those the machine lacks. The
/// list lives in the distribution's tree beside the session's.
const TAKEOVER_PACKAGES: &str =
    include_str!("../../../distributions/arch/adopt/takeover-packages.txt");

/// The names of [`TAKEOVER_PACKAGES`].
pub fn takeover_packages() -> Vec<String> {
    package_names(TAKEOVER_PACKAGES)
}

const FAT: &str = "vfat";

/// What `plan` decided about the boot loader.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum BootDecision {
    /// Limine + UKI + the counter + the last good entry; theirs stays as a
    /// fallback entry.
    Takeover,
    /// Their loader stays, `snapboot` and the counter are off.
    KeepTheirs { reason: String },
}

fn keep(reason: impl Into<String>) -> BootDecision {
    BootDecision::KeepTheirs {
        reason: reason.into(),
    }
}

/// Takeover only when everything the install would need is there: UEFI, no
/// Secure Boot (its keys are never replaced), a FAT boot partition of at
/// least the installer's minimum with room for our images. A loader that is
/// not recognised does not stop it: ours is added beside, the firmware keeps
/// the entry of theirs as the fallback, and nothing of theirs is edited.
pub fn decide(boot: &BootloaderFacts, secure_boot: bool) -> BootDecision {
    if boot.firmware == Firmware::Bios {
        return keep(
            "the machine starts through BIOS; Limine there needs a BIOS boot partition or a \
             boot sector of its own, and adopt never repartitions",
        );
    }
    if secure_boot {
        return keep(
            "Secure Boot is on; our loader is not signed with their keys and keys are never \
             replaced",
        );
    }
    if boot.bootloader == Bootloader::Limine {
        return keep(
            "their boot loader is Limine already; ours would overwrite their files and \
             configuration",
        );
    }
    let Some(esp) = &boot.esp else {
        return keep("no mounted boot partition with an EFI directory was found");
    };
    if esp.filesystem != FAT {
        return keep(format!(
            "the boot partition {} is {}, not FAT",
            esp.device, esp.filesystem
        ));
    }
    if esp.size_bytes < ESP_MINIMUM {
        return keep(format!(
            "the boot partition {} is {} MiB; ours needs at least {} MiB",
            esp.device,
            esp.size_bytes / MIB,
            ESP_MINIMUM / MIB
        ));
    }
    if esp.free_bytes < FREE_BYTES_NEEDED {
        return keep(format!(
            "the boot partition {} has {} MiB free; ours needs {} MiB",
            esp.device,
            esp.free_bytes / MIB,
            FREE_BYTES_NEEDED / MIB
        ));
    }
    BootDecision::Takeover
}
