//! What `ui.effects = auto` reads off the real machine.
//!
//! Nothing here probes a GPU or starts a program: the renderer is what the session exported,
//! the power state is two sysfs reads through the host, the compositor's caps are those of
//! `rachi wm caps`. A question that cannot be answered gets the harmless answer.

use std::path::Path;

use rachi_caps::wm::BLUR_LAYER;
use rachi_host::Host;
use rachi_shell_core::EffectsEnvironment;

use crate::Environment;
use crate::wm::active_caps;

/// The variable the session exports with the renderer string of its GL driver.
const RENDERER_VARIABLE: &str = "GL_RENDERER";
/// Set by a person to force Mesa's software rendering; the renderer is then llvmpipe.
const FORCED_SOFTWARE_VARIABLE: &str = "LIBGL_ALWAYS_SOFTWARE";
/// What the kernel calls the power-saver profile.
const LOW_POWER: &str = "low-power";

pub struct MachineEffects {
    renderer: Option<String>,
    on_battery: bool,
    power_saver: bool,
    blur_layer: bool,
}

impl MachineEffects {
    pub fn read(environment: &Environment) -> Self {
        let mut host = environment.reader();
        Self {
            renderer: renderer(|name| std::env::var(name).ok()),
            on_battery: on_battery(host.as_mut(), &environment.system.power_supply_dir()),
            power_saver: read_line(host.as_mut(), &environment.system.platform_profile())
                .is_some_and(|profile| profile == LOW_POWER),
            blur_layer: active_caps(environment)
                .is_ok_and(|caps| caps.iter().any(|name| name == BLUR_LAYER.name())),
        }
    }
}

impl EffectsEnvironment for MachineEffects {
    fn gl_renderer(&self) -> Option<String> {
        self.renderer.clone()
    }

    fn on_battery(&self) -> bool {
        self.on_battery
    }

    fn power_saver(&self) -> bool {
        self.power_saver
    }

    fn blur_layer(&self) -> bool {
        self.blur_layer
    }
}

fn renderer(lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    lookup(RENDERER_VARIABLE)
        .filter(|renderer| !renderer.is_empty())
        .or_else(|| {
            lookup(FORCED_SOFTWARE_VARIABLE)
                .filter(|value| value == "1" || value == "true")
                .map(|_| "llvmpipe".to_owned())
        })
}

fn read_line(host: &mut dyn Host, path: &Path) -> Option<String> {
    let bytes = host.read(path).ok().flatten()?;
    Some(String::from_utf8_lossy(&bytes).trim().to_owned())
}

/// Some battery of the machine itself (not a mouse's) is discharging.
fn on_battery(host: &mut dyn Host, supplies: &Path) -> bool {
    let names = host.list(supplies).ok().flatten().unwrap_or_default();
    names.iter().any(|name| {
        let supply = supplies.join(name);
        let mut says = |file: &str| read_line(host, &supply.join(file));
        says("type").as_deref() == Some("Battery")
            && says("scope").as_deref() != Some("Device")
            && says("status").as_deref() == Some("Discharging")
    })
}

#[cfg(test)]
mod tests {
    use rachi_host::FakeHost;

    use super::*;

    const SUPPLIES: &str = "/sys/class/power_supply";

    fn supply(host: FakeHost, name: &str, files: &[(&str, &str)]) -> FakeHost {
        files.iter().fold(host, |host, (file, text)| {
            host.with_file(format!("{SUPPLIES}/{name}/{file}"), format!("{text}\n"))
        })
    }

    #[test]
    fn only_a_discharging_battery_of_the_machine_counts() {
        let discharging = [("type", "Battery"), ("status", "Discharging")];
        let mut laptop = supply(FakeHost::new(), "BAT0", &discharging);
        assert!(on_battery(&mut laptop, Path::new(SUPPLIES)));

        let mut charging = supply(
            FakeHost::new(),
            "BAT0",
            &[("type", "Battery"), ("status", "Charging")],
        );
        assert!(!on_battery(&mut charging, Path::new(SUPPLIES)));

        let mut mouse = supply(
            FakeHost::new(),
            "hid-1",
            &[
                ("type", "Battery"),
                ("scope", "Device"),
                ("status", "Discharging"),
            ],
        );
        assert!(!on_battery(&mut mouse, Path::new(SUPPLIES)));

        let mut desktop = FakeHost::new();
        assert!(!on_battery(&mut desktop, Path::new(SUPPLIES)));
    }

    fn lookup(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn the_exported_renderer_wins_and_forced_software_is_llvmpipe() {
        assert_eq!(
            renderer(lookup(&[
                ("GL_RENDERER", "Mesa Intel"),
                ("LIBGL_ALWAYS_SOFTWARE", "1")
            ]))
            .as_deref(),
            Some("Mesa Intel")
        );
        assert_eq!(
            renderer(lookup(&[("LIBGL_ALWAYS_SOFTWARE", "1")])).as_deref(),
            Some("llvmpipe")
        );
        assert_eq!(renderer(lookup(&[("LIBGL_ALWAYS_SOFTWARE", "0")])), None);
        assert_eq!(renderer(lookup(&[("GL_RENDERER", "")])), None);
    }
}
