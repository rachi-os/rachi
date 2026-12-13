//! The image of the menu entry "last good system": the kernel and the
//! initramfs of the last start that was found good, under names an update
//! never writes to.
//!
//! The configuration of the boot loader names this image from the
//! installation on and is never written here: its checksum may be part of the
//! signed boot loader, and two files cannot be replaced in one step. The image
//! is replaced by one rename. The pair of a BIOS machine takes two; a cut
//! between them spoils only this entry, right after the usual system was
//! found good, and the next good start repairs it.

use std::path::{Path, PathBuf};

use rachi_boot::{BootImage, BootLayout, LAST_GOOD};
use rachi_host::{Host, HostError, Result};
use rachi_paths::SystemPaths;
use rachi_snap::btrfs::signature;

const MODULES: &str = "usr/lib/modules";
const COMMAND_LINE: &str = "etc/kernel/cmdline";
const IMAGE_SETTINGS: &str = "etc/kernel/uki.conf";
const SIGNING_CERTIFICATE: &str = "var/lib/sbctl/keys/db/db.pem";
/// What the image was made of, on the boot partition beside the counter: a
/// record in the root would go back in time with the root.
const RECORD: &str = "EFI/rachi/last-good";
const SIDE_SUFFIX: &str = ".new";
const FILE_MODE: u32 = 0o600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Renewed {
    Yes,
    /// The image was made of the same files.
    NotNeeded,
    /// The files on the disk are not those that were started: whether they
    /// are good is not known yet.
    KernelReplaced,
}

/// Which kernel the image is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// The one that runs, when it is still the one on the disk.
    Running,
    /// The one on the disk: while the system is installed another one runs.
    Installed,
}

struct Sources {
    release: String,
    kernel: PathBuf,
    initramfs: PathBuf,
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

fn needed<H: Host + ?Sized>(host: &mut H, path: &Path) -> Result<Vec<u8>> {
    host.read(path)?
        .ok_or_else(|| HostError::new(format!("read {}", path.display()), "it is not there"))
}

fn checksum<H: Host + ?Sized>(host: &mut H, path: &Path) -> Result<String> {
    let file = text(path);
    let argv = ["b2sum", "--", file.as_str()];
    let printed = host.query(&argv)?.checked(&argv)?.stdout_text();
    let digits = printed.split_whitespace().next().unwrap_or_default();
    Ok(digits.trim_start_matches('\\').to_owned())
}

/// The files of the kernel, when those on the disk belong together.
fn sources<H: Host + ?Sized>(
    host: &mut H,
    paths: &SystemPaths,
    of: Kernel,
) -> Result<Option<Sources>> {
    let modules = paths.root().join(MODULES);
    let releases = match of {
        Kernel::Running => {
            let release = needed(host, &paths.kernel_release())?;
            vec![String::from_utf8_lossy(&release).trim().to_owned()]
        }
        Kernel::Installed => host.list(&modules)?.unwrap_or_default(),
    };
    let BootImage::Pair { kernel, initramfs } = BootLayout::of(rachi_boot::BootScheme::Bios).image
    else {
        unreachable!("BIOS starts two files")
    };
    // On UEFI the same two names lie in a directory of the root, and the
    // unified image is made of them.
    let kernel = paths.boot_dir().join(kernel);
    let initramfs = paths.boot_dir().join(initramfs);
    let Some(started) = host.read(&kernel)?.filter(|kernel| !kernel.is_empty()) else {
        return Ok(None);
    };
    if !host.exists(&initramfs)? {
        return Ok(None);
    }
    for release in releases {
        let of_modules = modules.join(&release).join("vmlinuz");
        if host.read(&of_modules)?.as_ref() == Some(&started) {
            return Ok(Some(Sources {
                release,
                kernel,
                initramfs,
            }));
        }
    }
    Ok(None)
}

fn remove_if_there<H: Host + ?Sized>(host: &mut H, path: &Path) -> Result<()> {
    if host.exists(path)? {
        host.remove(path)?;
    }
    Ok(())
}

/// Makes the image anew when the kernel or the initramfs is another than it
/// was made of. With the running kernel it is to be called for a system that
/// was found good.
pub fn renew<H: Host + ?Sized>(host: &mut H, paths: &SystemPaths, of: Kernel) -> Result<Renewed> {
    let preset = host.read(&paths.kernel_preset())?.unwrap_or_default();
    let layout = BootLayout::from_preset(&String::from_utf8_lossy(&preset)).ok_or_else(|| {
        HostError::new(
            "find the boot partition",
            "the kernel preset does not tell how this system starts",
        )
    })?;
    let partition = paths.root().join(layout.mount);
    renew_on(host, paths, of, &layout, &partition)
}

/// [`renew`] for a boot partition that is mounted at `partition` whatever
/// the layout says: a system someone else installed has it at `/boot`.
pub fn renew_on<H: Host + ?Sized>(
    host: &mut H,
    paths: &SystemPaths,
    of: Kernel,
    layout: &BootLayout,
    partition: &Path,
) -> Result<Renewed> {
    let Some(sources) = sources(host, paths, of)? else {
        return Ok(Renewed::KernelReplaced);
    };
    let kept = layout.last_good().image;

    let mut made_of = format!(
        "kernel {}\ninitramfs {}\n",
        checksum(host, &sources.kernel)?,
        checksum(host, &sources.initramfs)?
    );
    let unified = match &kept {
        BootImage::Uki(_) => Some(Unified::of(host, paths, partition, layout, true)?),
        BootImage::Pair { .. } => None,
    };
    if let Some(unified) = &unified {
        made_of.push_str(&format!("command-line {}\n", unified.command_line));
        if unified.certificate.is_some() {
            let certificate = checksum(host, &paths.root().join(SIGNING_CERTIFICATE))?;
            made_of.push_str(&format!("signed {certificate}\n"));
        }
    }

    let record = partition.join(RECORD);
    let mut whole = host.read(&record)?.as_deref() == Some(made_of.as_bytes());
    for file in kept.files() {
        whole = whole && host.exists(&partition.join(file))?;
    }
    if whole {
        return Ok(Renewed::NotNeeded);
    }

    // Without a record the image is made anew whatever it holds.
    remove_if_there(host, &record)?;
    match (&kept, unified) {
        (BootImage::Uki(image), Some(unified)) => {
            let image = partition.join(image);
            let side = PathBuf::from(format!("{}{SIDE_SUFFIX}", text(&image)));
            remove_if_there(host, &side)?;
            let built = unified.build(host, paths, &sources, &side);
            if built.is_err() {
                // What is left of it would take the place of the next image.
                let _ = remove_if_there(host, &side);
            }
            built?;
            host.rename(&side, &image)?;
            host.sync(&image)?;
        }
        (BootImage::Pair { kernel, initramfs }, _) => {
            for (from, to) in [(&sources.kernel, kernel), (&sources.initramfs, initramfs)] {
                let content = needed(host, from)?;
                host.write_atomic(&partition.join(to), &content, FILE_MODE)?;
            }
        }
        (BootImage::Uki(_), None) => unreachable!("a unified image was asked for above"),
    }
    host.write_atomic(&record, made_of.as_bytes(), FILE_MODE)?;
    Ok(Renewed::Yes)
}

/// The path of the record `renew_on` keeps beside the counter, relative to
/// the boot partition.
pub const RECORD_FILE: &str = RECORD;

/// The suffix of the file an image is built under before it takes its place.
pub const SIDE_FILE_SUFFIX: &str = SIDE_SUFFIX;

/// Builds the usual unified image of `layout` on the boot partition at
/// `partition`, from the kernel that is installed. The image takes its place
/// by one rename; a failed build leaves nothing of itself. A layout that
/// starts a pair of files has no unified image: that is an error.
pub fn build_usual<H: Host + ?Sized>(
    host: &mut H,
    paths: &SystemPaths,
    of: Kernel,
    layout: &BootLayout,
    partition: &Path,
) -> Result<()> {
    let BootImage::Uki(image) = &layout.image else {
        return Err(HostError::new(
            "build the unified image",
            "this layout starts a kernel and an initramfs",
        ));
    };
    let sources = sources(host, paths, of)?.ok_or_else(|| {
        HostError::new(
            "build the unified image",
            "the kernel files on the disk are not the ones that run",
        )
    })?;
    let unified = Unified::of(host, paths, partition, layout, false)?;
    let image = partition.join(image);
    let side = PathBuf::from(format!("{}{SIDE_SUFFIX}", text(&image)));
    remove_if_there(host, &side)?;
    let built = unified.build(host, paths, &sources, &side);
    if built.is_err() {
        let _ = remove_if_there(host, &side);
    }
    built?;
    host.rename(&side, &image)?;
    host.sync(&image)
}

/// The words of the kernel command line the usual system starts with: the
/// file the installer writes, or, on a system someone else installed, the
/// line it was started with minus what the boot loader added.
fn command_line_words<H: Host + ?Sized>(host: &mut H, paths: &SystemPaths) -> Result<Vec<String>> {
    let written = host.read(&paths.root().join(COMMAND_LINE))?;
    let (bytes, from_boot_loader) = match written {
        Some(bytes) => (bytes, false),
        None => (needed(host, &paths.kernel_command_line())?, true),
    };
    Ok(String::from_utf8_lossy(&bytes)
        .split_whitespace()
        .filter(|word| {
            !(from_boot_loader && (word.starts_with("BOOT_IMAGE=") || word.starts_with("initrd=")))
        })
        .map(str::to_owned)
        .collect())
}

/// What a unified image needs beside the two files.
struct Unified {
    command_line: String,
    /// With Secure Boot: whose signature the firmware accepts.
    certificate: Option<Vec<u8>>,
}

impl Unified {
    fn of<H: Host + ?Sized>(
        host: &mut H,
        paths: &SystemPaths,
        partition: &Path,
        layout: &BootLayout,
        last_good: bool,
    ) -> Result<Self> {
        let words = command_line_words(host, paths)?;
        let certificate = host
            .read(&paths.root().join(SIGNING_CERTIFICATE))?
            .and_then(|pem| signature::certificate_bytes(&pem));
        // Keys alone do not mean that this machine starts only what they sign.
        let certificate = match (certificate, layout.image.uki()) {
            (Some(certificate), Some(image)) => {
                let image = needed(host, &partition.join(image))?;
                signature::signed_with(&image, &certificate).then_some(certificate)
            }
            _ => None,
        };
        Ok(Self {
            command_line: if last_good {
                format!("{} {LAST_GOOD}", words.join(" "))
            } else {
                words.join(" ")
            },
            certificate,
        })
    }

    /// With the settings of the usual image, so that the measurements are
    /// signed the same way and the disk opens by itself here as well.
    fn build<H: Host + ?Sized>(
        &self,
        host: &mut H,
        paths: &SystemPaths,
        sources: &Sources,
        target: &Path,
    ) -> Result<()> {
        let settings = paths.root().join(IMAGE_SETTINGS);
        let mut arguments = vec!["ukify".to_owned(), "build".to_owned()];
        if host.exists(&settings)? {
            arguments.push(format!("--config={}", settings.display()));
        }
        arguments.extend([
            format!("--linux={}", sources.kernel.display()),
            format!("--initrd={}", sources.initramfs.display()),
            format!("--uname={}", sources.release),
            format!("--cmdline={}", self.command_line),
            format!("--output={}", target.display()),
        ]);
        let argv: Vec<&str> = arguments.iter().map(String::as_str).collect();
        host.run(&argv, None)?.checked(&argv)?;
        if let Some(certificate) = &self.certificate {
            if !signature::signed_with(&needed(host, target)?, certificate) {
                let file = text(target);
                let argv = ["sbctl", "sign", file.as_str()];
                host.run(&argv, None)?.checked(&argv)?;
            }
            if !signature::signed_with(&needed(host, target)?, certificate) {
                return Err(HostError::new(
                    "sign the last good image",
                    "it has no signature of this machine's Secure Boot key",
                ));
            }
        }
        host.sync(target)
    }
}
