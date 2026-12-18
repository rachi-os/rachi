use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::chord::Chord;
use crate::layers;
use crate::wm_action::{Action, Arg, Takes};

const SHIPPED_BINDS: &str = include_str!("wm-default-binds.toml");

/// `wm.toml`: the binds and the input of the session, for any compositor
/// (ADR-0068). `bind` is a map **with** defaults: an entry of the user's
/// replaces the default entry of the same chord whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Wm {
    /// The gap between windows, in logical pixels; the compositor's own when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gaps: Option<u32>,
    /// The width of a window's border; the compositor's own when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub borders: Option<u32>,
    /// Blur behind translucent surfaces.
    pub blur: bool,
    pub input: Input,
    /// By chord; the key is any spelling of the chord (`Shift+Super+A`).
    pub bind: BTreeMap<String, Bind>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    pub touchpad: Touchpad,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Touchpad {
    /// A tap is a click.
    pub tap: bool,
    pub natural_scroll: bool,
}

impl Default for Touchpad {
    fn default() -> Self {
        Self {
            tap: true,
            natural_scroll: true,
        }
    }
}

/// One bind: exactly one of `action` and `command`, unless `off`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Bind {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arg: Option<Arg>,
    /// A program and its arguments, not a shell line.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub command: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Whether holding the chord repeats it.
    #[serde(skip_serializing_if = "is_true")]
    pub repeat: bool,
    /// Whether the bind works while the screen is locked.
    #[serde(skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cooldown_ms: Option<u32>,
    /// Takes the default bind of this chord away.
    #[serde(skip_serializing_if = "is_false")]
    pub off: bool,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_true(value: &bool) -> bool {
    *value
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

impl Default for Bind {
    fn default() -> Self {
        Self {
            action: None,
            arg: None,
            command: Vec::new(),
            title: None,
            repeat: true,
            locked: false,
            cooldown_ms: None,
            off: false,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shipped {
    input: Input,
    bind: BTreeMap<String, Bind>,
}

impl Default for Wm {
    fn default() -> Self {
        let shipped: Shipped =
            toml::from_str(SHIPPED_BINDS).expect("the shipped binds are a valid wm.toml");
        Self {
            gaps: None,
            borders: None,
            blur: false,
            input: shipped.input,
            bind: shipped.bind,
        }
    }
}

impl Bind {
    fn check(&self) -> Result<(), String> {
        if self.off {
            return Ok(());
        }
        if self.action.is_some() == !self.command.is_empty() {
            return Err("exactly one of an action or a command is needed".to_owned());
        }
        if let Some(action) = self.action {
            Self::check_arg(action, self.arg.as_ref())?;
        } else if self.arg.is_some() {
            return Err(
                "an arg belongs to an action, a command has its arguments in the list".to_owned(),
            );
        }
        for word in &self.command {
            if word.is_empty() || word.chars().any(char::is_control) {
                return Err(
                    "every word of the command is a program or an argument: not empty, no control characters"
                        .to_owned(),
                );
            }
        }
        Ok(())
    }

    fn check_arg(action: Action, arg: Option<&Arg>) -> Result<(), String> {
        let name = action.name();
        match (action.takes(), arg) {
            (Takes::Nothing, None) => Ok(()),
            (Takes::Nothing, Some(_)) => Err(format!("`{name}` takes no arg")),
            (Takes::Index, Some(Arg::Number(number))) if *number >= 1 => Ok(()),
            (Takes::Index, _) => Err(format!(
                "`{name}` needs an arg that is a number from 1, for example 3"
            )),
            (Takes::Change, Some(given)) if given.is_change() => Ok(()),
            (Takes::Change, _) => Err(format!(
                "`{name}` needs an arg that is a size change, for example \"+10%\", \"-2%\" or \"50%\""
            )),
        }
    }
}

impl Wm {
    /// Every chord and bind is well formed and no chord is written twice.
    pub fn check(&self) -> Result<(), String> {
        let mut written: BTreeMap<Chord, &str> = BTreeMap::new();
        for (name, bind) in &self.bind {
            let chord =
                Chord::parse(name).map_err(|message| format!("bind `{name}`: {message}"))?;
            bind.check()
                .map_err(|message| format!("bind `{name}`: {message}"))?;
            if let Some(first) = written.insert(chord.clone(), name) {
                return Err(format!(
                    "the chord {chord} is written twice: `{first}` and `{name}`"
                ));
            }
        }
        Ok(())
    }

    /// The binds that are on, by canonical chord.
    pub fn binds(&self) -> Result<Vec<(Chord, &Bind)>, String> {
        self.check()?;
        let mut binds = Vec::new();
        for (name, bind) in &self.bind {
            if !bind.off {
                binds.push((Chord::parse(name)?, bind));
            }
        }
        binds.sort_by_cached_key(|(chord, _)| chord.to_string());
        Ok(binds)
    }

    /// The defaults under the user's text, checked.
    pub fn layered(user_text: &str) -> Result<Self, String> {
        let user: Table =
            toml::from_str(user_text).map_err(|cause| layers::one_line(&cause.to_string()))?;
        let effective = merged(&crate::defaults_of::<Self>(), &user);
        let wm: Self = effective
            .try_into()
            .map_err(|cause: toml::de::Error| layers::one_line(&cause.to_string()))?;
        wm.check()?;
        Ok(wm)
    }
}

fn canonical(name: &str) -> Option<String> {
    Chord::parse(name).ok().map(|chord| chord.to_string())
}

/// The user's layer over the defaults: everything merges key by key, except
/// `bind`, where an entry of the user's replaces the default entry of the
/// same chord whole.
pub fn merged(defaults: &Table, user: &Table) -> Table {
    let mut user_rest = user.clone();
    let user_binds = match user_rest.remove("bind") {
        Some(Value::Table(binds)) => binds,
        _ => Table::new(),
    };
    let mut result = layers::merged(defaults, &user_rest);
    let replaced: BTreeSet<String> = user_binds
        .keys()
        .filter_map(|name| canonical(name))
        .collect();
    let mut binds = match defaults.get("bind") {
        Some(Value::Table(binds)) => binds.clone(),
        _ => Table::new(),
    };
    binds.retain(|name, _| !canonical(name).is_some_and(|chord| replaced.contains(&chord)));
    binds.extend(user_binds);
    result.insert("bind".to_owned(), Value::Table(binds));
    result
}

/// The keys that exist: the defaults with `bind` an open map and the two
/// keys that have no default.
pub fn shape() -> Table {
    let mut table = crate::defaults_of::<Wm>();
    table.insert("bind".to_owned(), Value::Table(Table::new()));
    table.insert("gaps".to_owned(), Value::Integer(0));
    table.insert("borders".to_owned(), Value::Integer(0));
    table
}

/// The file is valid when it reads as a `Wm` and the `Wm` checks.
pub fn check(table: Table) -> Result<(), String> {
    let wm: Wm = table
        .try_into()
        .map_err(|cause: toml::de::Error| layers::one_line(&cause.to_string()))?;
    wm.check()
}
