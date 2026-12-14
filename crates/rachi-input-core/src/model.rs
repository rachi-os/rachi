use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Error, validate};

/// A USB vendor or product id: a number, or a hex string with or without `0x` (`"046d"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "UsbIdRepr", into = "String")]
#[schemars(with = "UsbIdRepr")]
pub struct UsbId(pub u16);

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum UsbIdRepr {
    Number(u16),
    Hex(String),
}

impl TryFrom<UsbIdRepr> for UsbId {
    type Error = String;

    fn try_from(repr: UsbIdRepr) -> Result<Self, String> {
        match repr {
            UsbIdRepr::Number(value) => Ok(Self(value)),
            UsbIdRepr::Hex(text) => {
                let digits = text.strip_prefix("0x").unwrap_or(&text);
                let valid = !digits.is_empty()
                    && digits.len() <= 4
                    && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
                if !valid {
                    return Err(format!("{text:?} is not a 16-bit hex id"));
                }
                u16::from_str_radix(digits, 16)
                    .map(Self)
                    .map_err(|error| error.to_string())
            }
        }
    }
}

impl From<UsbId> for String {
    fn from(id: UsbId) -> String {
        format!("{id}")
    }
}

impl fmt::Display for UsbId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:04x}", self.0)
    }
}

/// Which keyboard an entry is about: evdev `vendor:product` and, to tell two equal ones apart, `phys`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyboardMatch {
    pub vendor: UsbId,
    pub product: UsbId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phys: Option<String>,
}

/// One `[[keyboard]]` entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Keyboard {
    #[serde(rename = "match")]
    pub matcher: KeyboardMatch,
    /// xkb layout names in switching order, at least one (`["us", "ru"]`).
    pub layouts: Vec<String>,
    /// xkb variant, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// xkb options such as `caps:escape`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

/// The whole file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InputConfig {
    /// The version of the file's format; every file under `/etc/rachi` carries one (`rachi config validate`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<u32>,
    #[serde(default, rename = "keyboard")]
    pub keyboards: Vec<Keyboard>,
}

impl InputConfig {
    /// Parse and validate the text of an `input.toml`.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let config: Self = toml::from_str(text).map_err(|error| Error::Parse(error.to_string()))?;
        validate::validate(&config)?;
        Ok(config)
    }
}
