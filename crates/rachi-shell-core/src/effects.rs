//! The effect level the shell runs at (spec 05.5): what `ui.effects = auto` comes to.
//!
//! Pure functions over [`EffectsEnvironment`]; reading the machine is the caller's business.

use rachi_config::{Effects, Motion, ThemeTransition};
use schemars::JsonSchema;
use serde::Serialize;

/// The level the shell draws at; `auto` is never one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    None,
    Reduced,
    Full,
}

/// Why a level was chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The user asked for this level.
    Explicit,
    /// The renderer is software (llvmpipe, softpipe).
    SoftwareRenderer,
    /// On battery with the power-saver profile.
    PowerSaver,
    /// The compositor cannot blur layers, so `full` was lowered one step.
    NoBlurLayer,
    /// Nothing held it back.
    Capable,
}

/// The level and the reason for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Resolved {
    pub level: Level,
    pub reason: Reason,
}

/// What `auto` looks at. Answers are what the machine says now; a question the machine
/// cannot answer is answered with the harmless side (`None`, `false`), never a guess.
pub trait EffectsEnvironment {
    /// The renderer string of the GL driver (`GL_RENDERER`), when known.
    fn gl_renderer(&self) -> Option<String>;
    /// The machine runs on a battery, not on the mains.
    fn on_battery(&self) -> bool;
    /// The power profile is power-saver.
    fn power_saver(&self) -> bool;
    /// The active compositor offers the `blur.layer` cap.
    fn blur_layer(&self) -> bool;
}

const SOFTWARE_RENDERERS: [&str; 2] = ["llvmpipe", "softpipe"];

fn is_software(renderer: &str) -> bool {
    let renderer = renderer.to_ascii_lowercase();
    SOFTWARE_RENDERERS
        .iter()
        .any(|software| renderer.contains(software))
}

/// The level for a setting. Only `auto` reads the environment; a level named outright is
/// kept as it is.
pub fn resolve_effects(setting: Effects, environment: &impl EffectsEnvironment) -> Resolved {
    let explicit = |level| Resolved {
        level,
        reason: Reason::Explicit,
    };
    match setting {
        Effects::Full => explicit(Level::Full),
        Effects::Reduced => explicit(Level::Reduced),
        Effects::None => explicit(Level::None),
        Effects::Auto => resolve_auto(environment),
    }
}

fn resolve_auto(environment: &impl EffectsEnvironment) -> Resolved {
    if environment
        .gl_renderer()
        .is_some_and(|renderer| is_software(&renderer))
    {
        return Resolved {
            level: Level::None,
            reason: Reason::SoftwareRenderer,
        };
    }
    if environment.on_battery() && environment.power_saver() {
        return Resolved {
            level: Level::Reduced,
            reason: Reason::PowerSaver,
        };
    }
    if environment.blur_layer() {
        Resolved {
            level: Level::Full,
            reason: Reason::Capable,
        }
    } else {
        Resolved {
            level: Level::Reduced,
            reason: Reason::NoBlurLayer,
        }
    }
}

/// The transition that really plays: `reduced` motion turns `reveal` and `wipe` into
/// `crossfade`; `none` motion or `none` effects turn everything into `instant`.
pub const fn effective_theme_transition(
    chosen: ThemeTransition,
    motion: Motion,
    level: Level,
) -> ThemeTransition {
    if matches!(motion, Motion::None) || matches!(level, Level::None) {
        return ThemeTransition::Instant;
    }
    match (motion, chosen) {
        (Motion::Reduced, ThemeTransition::Reveal | ThemeTransition::Wipe) => {
            ThemeTransition::Crossfade
        }
        _ => chosen,
    }
}

#[cfg(test)]
mod tests {
    use rachi_config::Tempo;

    use super::*;

    struct Fake {
        renderer: Option<&'static str>,
        battery: bool,
        saver: bool,
        blur: bool,
    }

    impl Fake {
        const fn capable() -> Self {
            Self {
                renderer: Some("AMD Radeon Graphics (radeonsi)"),
                battery: false,
                saver: false,
                blur: true,
            }
        }
    }

    impl EffectsEnvironment for Fake {
        fn gl_renderer(&self) -> Option<String> {
            self.renderer.map(str::to_owned)
        }
        fn on_battery(&self) -> bool {
            self.battery
        }
        fn power_saver(&self) -> bool {
            self.saver
        }
        fn blur_layer(&self) -> bool {
            self.blur
        }
    }

    fn auto(environment: &Fake) -> Resolved {
        resolve_effects(Effects::Auto, environment)
    }

    #[test]
    fn auto_picks_none_on_llvmpipe() {
        for renderer in ["llvmpipe (LLVM 19.1.0, 256 bits)", "softpipe", "LLVMPIPE"] {
            let environment = Fake {
                renderer: Some(renderer),
                battery: true,
                saver: true,
                ..Fake::capable()
            };
            assert_eq!(
                auto(&environment),
                Resolved {
                    level: Level::None,
                    reason: Reason::SoftwareRenderer
                },
                "{renderer}"
            );
        }
    }

    #[test]
    fn auto_reduced_on_power_saver() {
        let environment = Fake {
            battery: true,
            saver: true,
            ..Fake::capable()
        };
        assert_eq!(auto(&environment).level, Level::Reduced);
        assert_eq!(auto(&environment).reason, Reason::PowerSaver);
        let on_mains = Fake {
            saver: true,
            ..Fake::capable()
        };
        assert_eq!(auto(&on_mains).level, Level::Full);
        let balanced = Fake {
            battery: true,
            ..Fake::capable()
        };
        assert_eq!(auto(&balanced).level, Level::Full);
    }

    #[test]
    fn auto_lowers_without_blur_layer_cap() {
        let environment = Fake {
            blur: false,
            ..Fake::capable()
        };
        assert_eq!(
            auto(&environment),
            Resolved {
                level: Level::Reduced,
                reason: Reason::NoBlurLayer
            }
        );
        assert_eq!(auto(&Fake::capable()).level, Level::Full);
    }

    #[test]
    fn an_unknown_renderer_is_not_software() {
        let environment = Fake {
            renderer: None,
            ..Fake::capable()
        };
        assert_eq!(auto(&environment).level, Level::Full);
    }

    #[test]
    fn a_named_level_ignores_the_environment() {
        let worst = Fake {
            renderer: Some("llvmpipe"),
            battery: true,
            saver: true,
            blur: false,
        };
        assert_eq!(resolve_effects(Effects::Full, &worst).level, Level::Full);
        assert_eq!(
            resolve_effects(Effects::Reduced, &worst).level,
            Level::Reduced
        );
        assert_eq!(
            resolve_effects(Effects::None, &Fake::capable()).level,
            Level::None
        );
    }

    #[test]
    fn tempo_multipliers_are_exact() {
        assert!(Tempo::Quick.multiplier().to_bits() == 0.6_f64.to_bits());
        assert!(Tempo::Standard.multiplier().to_bits() == 1.0_f64.to_bits());
        assert!(Tempo::Calm.multiplier().to_bits() == 1.5_f64.to_bits());
    }

    #[test]
    fn theme_transition_follows_motion_and_effects() {
        use ThemeTransition::{Crossfade, Instant, Reveal, Wipe};
        let play = effective_theme_transition;
        assert_eq!(play(Wipe, Motion::Normal, Level::Full), Wipe);
        assert_eq!(play(Reveal, Motion::Reduced, Level::Full), Crossfade);
        assert_eq!(play(Wipe, Motion::Reduced, Level::Reduced), Crossfade);
        assert_eq!(play(Crossfade, Motion::Reduced, Level::Full), Crossfade);
        assert_eq!(play(Reveal, Motion::None, Level::Full), Instant);
        assert_eq!(play(Reveal, Motion::Normal, Level::None), Instant);
    }
}
