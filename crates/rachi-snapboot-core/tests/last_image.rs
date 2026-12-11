//! The image of the entry "last good system".

use rachi_boot::{BootLayout, BootScheme};
use rachi_host::{FakeHost, Output};
use rachi_paths::SystemPaths;
use rachi_snapboot_core::last_image::{Kernel, Renewed, renew};

const ROOT: &str = "/machine";
const COMMAND_LINE: &str = "root=UUID=f00d rootflags=subvol=@ rw\n";
const SCHEMES: [BootScheme; 2] = [BootScheme::Uefi, BootScheme::Bios];

/// The tools, as far as the image asks for them: the checksum is the content
/// and a unified image is the two files with the command line.
fn with_tools(host: FakeHost) -> FakeHost {
    host.handle(Box::new(|tree, argv, _| {
        let content = |tree: &rachi_host::FakeTree, file: &str| {
            tree.file(file.as_ref())
                .map(|content| String::from_utf8_lossy(content).into_owned())
        };
        match argv {
            ["b2sum", "--", file] => {
                let content = content(tree, file)?;
                Some(Output::ok(format!("{content}  {file}\n")))
            }
            ["ukify", "build", options @ ..] => {
                let option = |name: &str| {
                    options
                        .iter()
                        .find_map(|word| word.strip_prefix(name))
                        .unwrap_or_default()
                        .to_owned()
                };
                let kernel = content(tree, &option("--linux="))?;
                let initramfs = content(tree, &option("--initrd="))?;
                let image = format!("{kernel}+{initramfs}+{}", option("--cmdline="));
                tree.put_file(option("--output="), image, 0o644);
                Some(Output::ok(""))
            }
            _ => None,
        }
    }));
    host
}

fn machine(scheme: BootScheme) -> (FakeHost, SystemPaths) {
    let paths = SystemPaths::new(ROOT);
    let preset = match scheme {
        BootScheme::Uefi => "default_uki=\"x.efi\"\n",
        BootScheme::Bios => "default_image=\"x.img\"\n",
    };
    let host = FakeHost::new()
        .with_file(paths.kernel_preset(), preset)
        .with_file(format!("{ROOT}/etc/kernel/cmdline"), COMMAND_LINE);
    let host = with_tools(host);
    start_kernel(&host, &paths, "first");
    (host, paths)
}

/// An update to the kernel and the start of it.
fn start_kernel(host: &FakeHost, paths: &SystemPaths, version: &str) {
    update_kernel(host, version);
    host.tree_mut(|tree| tree.put_file(paths.kernel_release(), format!("{version}\n"), 0o444));
}

fn update_kernel(host: &FakeHost, version: &str) {
    host.tree_mut(|tree| {
        tree.remove(format!("{ROOT}/usr/lib/modules").as_ref());
        let of_modules = format!("{ROOT}/usr/lib/modules/{version}/vmlinuz");
        tree.put_file(of_modules, format!("kernel-{version}"), 0o644);
        let kernel = format!("{ROOT}/boot/vmlinuz-linux");
        tree.put_file(kernel, format!("kernel-{version}"), 0o644);
        let initramfs = format!("{ROOT}/boot/initramfs-linux.img");
        tree.put_file(initramfs, format!("initramfs-{version}"), 0o600);
    });
}

fn image(host: &FakeHost, scheme: BootScheme) -> Vec<Option<String>> {
    let layout = BootLayout::of(scheme);
    let kept = layout.last_good().image;
    kept.files()
        .iter()
        .map(|file| {
            host.file(format!("{ROOT}/{}/{file}", layout.mount))
                .map(|content| String::from_utf8_lossy(&content).into_owned())
        })
        .collect()
}

fn expected(scheme: BootScheme, version: &str) -> Vec<Option<String>> {
    let (kernel, initramfs) = (format!("kernel-{version}"), format!("initramfs-{version}"));
    match scheme {
        BootScheme::Uefi => vec![Some(format!(
            "{kernel}+{initramfs}+root=UUID=f00d rootflags=subvol=@ rw rachi.boot=last-good"
        ))],
        BootScheme::Bios => vec![Some(kernel), Some(initramfs)],
    }
}

#[test]
fn the_image_follows_the_kernel_that_was_found_good() {
    for scheme in SCHEMES {
        let (host, paths) = machine(scheme);
        assert_eq!(
            renew(&mut host.clone(), &paths, Kernel::Running),
            Ok(Renewed::Yes)
        );
        assert_eq!(image(&host, scheme), expected(scheme, "first"));

        let written = host.transcript().len();
        assert_eq!(
            renew(&mut host.clone(), &paths, Kernel::Running),
            Ok(Renewed::NotNeeded)
        );
        assert_eq!(host.transcript().len(), written, "written twice");

        start_kernel(&host, &paths, "second");
        assert_eq!(
            renew(&mut host.clone(), &paths, Kernel::Running),
            Ok(Renewed::Yes)
        );
        assert_eq!(image(&host, scheme), expected(scheme, "second"));
    }
}

/// An update that has not been started yet may be the one that breaks.
#[test]
fn a_kernel_that_was_not_started_does_not_get_into_the_image() {
    for scheme in SCHEMES {
        let (host, paths) = machine(scheme);
        renew(&mut host.clone(), &paths, Kernel::Running).unwrap();
        update_kernel(&host, "second");
        assert_eq!(
            renew(&mut host.clone(), &paths, Kernel::Running),
            Ok(Renewed::KernelReplaced)
        );
        assert_eq!(image(&host, scheme), expected(scheme, "first"));
    }
}

/// The installer runs under the kernel of the live medium.
#[test]
fn the_first_image_is_made_of_the_kernel_on_the_disk() {
    for scheme in SCHEMES {
        let (host, paths) = machine(scheme);
        host.tree_mut(|tree| tree.put_file(paths.kernel_release(), "of-the-medium\n", 0o444));
        let asked = |of| renew(&mut host.clone(), &paths, of);
        assert_eq!(asked(Kernel::Running), Ok(Renewed::KernelReplaced));
        assert_eq!(asked(Kernel::Installed), Ok(Renewed::Yes));
        assert_eq!(image(&host, scheme), expected(scheme, "first"));
        start_kernel(&host, &paths, "first");
        assert_eq!(
            renew(&mut host.clone(), &paths, Kernel::Running),
            Ok(Renewed::NotNeeded)
        );
    }
}

#[test]
fn an_image_that_was_lost_is_made_again() {
    for scheme in SCHEMES {
        let (host, paths) = machine(scheme);
        renew(&mut host.clone(), &paths, Kernel::Running).unwrap();
        let layout = BootLayout::of(scheme);
        let kept = layout.last_good().image;
        let lost = format!("{ROOT}/{}/{}", layout.mount, kept.files()[0]);
        host.tree_mut(|tree| tree.remove(lost.as_ref()));
        assert_eq!(
            renew(&mut host.clone(), &paths, Kernel::Running),
            Ok(Renewed::Yes)
        );
        assert_eq!(image(&host, scheme), expected(scheme, "first"));
    }
}

/// Cut before every change: the unified image is the old or the new one at
/// every moment, and the next good start makes the new one whole.
#[test]
fn a_power_cut_at_any_step_is_repaired_by_the_next_good_start() {
    for scheme in SCHEMES {
        let updated = || {
            let (host, paths) = machine(scheme);
            renew(&mut host.clone(), &paths, Kernel::Running).unwrap();
            start_kernel(&host, &paths, "second");
            (host, paths)
        };
        let (whole, paths) = updated();
        let first = whole.transcript().len();
        renew(&mut whole.clone(), &paths, Kernel::Running).unwrap();
        let transcript = whole.transcript();
        assert!(transcript.len() - first >= 4, "{transcript:?}");
        for (step, call) in transcript.iter().enumerate().skip(first) {
            let (host, paths) = updated();
            host.fail_at(step);
            let cut = renew(&mut host.clone(), &paths, Kernel::Running);
            assert!(cut.is_err(), "{scheme:?}, `{call}`");
            if scheme.is_uefi() {
                let there = image(&host, scheme);
                assert!(
                    there == expected(scheme, "first") || there == expected(scheme, "second"),
                    "cut at `{call}`: {there:?}"
                );
            }
            renew(&mut host.clone(), &paths, Kernel::Running).unwrap();
            assert_eq!(image(&host, scheme), expected(scheme, "second"), "`{call}`");
            let left_over = format!("{ROOT}/efi/EFI/Linux/rachios-last-good.efi.new");
            assert_eq!(host.file(left_over), None);
        }
    }
}
