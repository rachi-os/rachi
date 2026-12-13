//! The firmware's boot menu and the tools that touch it, for a machine that
//! someone else installed with GRUB on a boot partition mounted at `/boot`.

use rachi_host::{FakeTree, Output};

use std::path::PathBuf;

use rachi_paths::SystemPaths;

/// Where the boot partition is mounted: at `/boot`, not `/efi`.
pub fn esp() -> PathBuf {
    SystemPaths::default().boot_dir()
}

pub fn their_loader() -> PathBuf {
    esp().join("EFI/grub/grubx64.efi")
}

pub fn their_menu() -> PathBuf {
    esp().join("grub/grub.cfg")
}

pub const KERNEL_COMMAND_LINE: &str = "BOOT_IMAGE=/vmlinuz-linux root=UUID=abc rw quiet";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firmware {
    pub entries: Vec<(String, String)>,
    pub order: Vec<String>,
    pub ukify_command_lines: Vec<String>,
}

impl Firmware {
    pub fn theirs() -> Self {
        let entry = |number: &str, label: &str| (number.to_owned(), label.to_owned());
        Self {
            entries: vec![entry("0000", "UEFI Shell"), entry("0001", "Arch Linux")],
            order: vec!["0001".to_owned(), "0000".to_owned()],
            ukify_command_lines: Vec::new(),
        }
    }

    fn print(&self) -> String {
        let mut text = format!("BootCurrent: 0001\nBootOrder: {}\n", self.order.join(","));
        for (number, label) in &self.entries {
            text.push_str(&format!("Boot{number}* {label}\tHD(1,GPT)\n"));
        }
        text
    }

    pub fn answer(&mut self, tree: &mut FakeTree, words: &[&str]) -> Option<Output> {
        match words {
            ["efibootmgr"] => Some(Output::ok(self.print())),
            [
                "efibootmgr",
                "--create-only",
                "--disk",
                _,
                "--part",
                _,
                "--label",
                label,
                ..,
            ] => {
                let number = format!("{:04X}", self.entries.len() + 1);
                self.entries.push((number, (*label).to_owned()));
                Some(Output::ok(self.print()))
            }
            ["efibootmgr", "--boot-order", order] => {
                self.order = order.split(',').map(str::to_owned).collect();
                Some(Output::ok(self.print()))
            }
            ["efibootmgr", "--delete-bootnum", "--bootnum", number] => {
                self.entries.retain(|(known, _)| known != number);
                self.order.retain(|known| known != number);
                Some(Output::ok(self.print()))
            }
            ["findmnt", ..] => Some(Output::ok("/dev/vda1\n")),
            ["lsblk", .., "/dev/vda1"] => Some(Output::ok("/dev/vda 1\n")),
            ["ukify", "build", rest @ ..] => {
                let output = rest
                    .iter()
                    .find_map(|word| word.strip_prefix("--output="))?;
                let line = rest
                    .iter()
                    .find_map(|word| word.strip_prefix("--cmdline="))?;
                let parent = std::path::Path::new(output).parent()?;
                if !tree.is_dir(parent) {
                    return Some(Output::failed(
                        1,
                        "FileNotFoundError: [Errno 2] No such file or directory",
                    ));
                }
                self.ukify_command_lines.push(line.to_owned());
                tree.put_file(output, b"unified image".to_vec(), 0o644);
                Some(Output::ok(""))
            }
            ["b2sum", "--", file] => {
                let sum: u64 = tree
                    .file(std::path::Path::new(file))?
                    .iter()
                    .map(|b| u64::from(*b))
                    .sum();
                Some(Output::ok(format!("{sum:0>128x}  {file}\n")))
            }
            _ => None,
        }
    }
}

/// The files the takeover reads: the kernel that runs and its initramfs on
/// the boot partition, the loader's package, and what their boot loader keeps.
pub fn lay_boot_files(tree: &mut FakeTree) {
    let paths = SystemPaths::default();
    let kernel = b"kernel image".to_vec();
    tree.put_file(paths.kernel_release(), "6.12.1-arch1\n", 0o444);
    tree.put_file(
        paths.kernel_command_line(),
        format!("{KERNEL_COMMAND_LINE}\n"),
        0o444,
    );
    let modules = paths.root().join("usr/lib/modules/6.12.1-arch1/vmlinuz");
    tree.put_file(modules, kernel.clone(), 0o644);
    tree.put_file(esp().join("vmlinuz-linux"), kernel, 0o644);
    tree.put_file(esp().join("initramfs-linux.img"), "initramfs", 0o644);
    tree.put_file(paths.limine_loader(), "limine program", 0o644);
    tree.put_file(their_loader(), "grub program", 0o644);
    tree.put_file(their_menu(), "their menu", 0o644);
}
