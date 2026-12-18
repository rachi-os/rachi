//! The binds of `wm.toml` by chord: set, unset and reset one entry of the
//! user's layer, whatever spelling of the chord the user wrote.

use rachi_agent::AgentError;
use toml::{Table, Value};
use toml_edit::{DocumentMut, Item, Table as EditedTable, TomlError};

use crate::chord::Chord;
use crate::wm::Bind;
use crate::wm::Wm;
use crate::{Applied, Change, Config, FILES, FileSpec, layers};

fn wm_spec() -> &'static FileSpec {
    FILES
        .iter()
        .find(|spec| spec.name == "wm")
        .expect("the file wm is known")
}

fn chord_of(text: &str) -> Result<String, AgentError> {
    Chord::parse(text)
        .map(|chord| chord.to_string())
        .map_err(|message| {
            AgentError::invalid_input(format!("`{text}` is not a chord: {message}"))
                .detail("argument", text)
        })
}

fn bind_entry<'table>(binds: &'table Table, chord: &str) -> Option<&'table Value> {
    binds
        .iter()
        .find(|(name, _)| Chord::parse(name).is_ok_and(|found| found.to_string() == chord))
        .map(|(_, value)| value)
}

fn binds_of(table: &Table) -> Table {
    match table.get("bind") {
        Some(Value::Table(binds)) => binds.clone(),
        _ => Table::new(),
    }
}

fn edited_document(text: &str) -> Result<DocumentMut, AgentError> {
    text.parse()
        .map_err(|cause: TomlError| AgentError::internal(layers::one_line(&cause.to_string())))
}

fn drop_chord(binds: &mut dyn toml_edit::TableLike, chord: &str) {
    let names: Vec<String> = binds
        .iter()
        .map(|(name, _)| name.to_owned())
        .filter(|name| Chord::parse(name).is_ok_and(|found| found.to_string() == chord))
        .collect();
    for name in names {
        binds.remove(&name);
    }
}

impl Config {
    /// The binds and the input of the session: the defaults under the user's
    /// layer, checked.
    pub fn wm(&self) -> Result<Wm, AgentError> {
        let spec = wm_spec();
        let user = self.user_layer(spec)?;
        let effective = (spec.merge)(
            &(spec.defaults)(),
            &layers::known_only(&user, &(spec.shape)()),
        );
        effective
            .try_into()
            .map_err(|cause: toml::de::Error| AgentError::internal(cause.to_string()))
    }

    /// Writes `[bind."<chord>"]` in the user's layer in place of any spelling
    /// of the same chord; nothing changes when the bind is the effective one.
    pub fn set_bind(&self, chord: &str, bind: &Bind, dry_run: bool) -> Result<Applied, AgentError> {
        let canonical = chord_of(chord)?;
        let spec = wm_spec();
        let defaults = (spec.defaults)();
        let shape = (spec.shape)();
        let entry =
            Table::try_from(bind).map_err(|cause| AgentError::internal(cause.to_string()))?;
        let user = layers::known_only(&self.parsed_user_layer(spec)?, &shape);
        let before = bind_entry(&binds_of(&(spec.merge)(&defaults, &user)), &canonical).cloned();
        let after = Value::Table(entry.clone());
        let refuse = |message: String| {
            AgentError::invalid_input(format!("`{canonical}` cannot be set: {message}"))
                .detail("argument", chord)
        };
        let mut candidate = user.clone();
        let mut binds = binds_of(&candidate);
        binds.retain(|name, _| chord_of(name).map_or(true, |found| found != canonical));
        binds.insert(canonical.clone(), after.clone());
        candidate.insert("bind".to_owned(), Value::Table(binds));
        (spec.check)((spec.merge)(&defaults, &candidate)).map_err(refuse)?;
        if before.as_ref() == Some(&after) {
            return Ok(Applied {
                dry_run,
                changes: Vec::new(),
            });
        }
        if !dry_run {
            let file = self.user_file(spec);
            let written = layers::read_text(&file).map_err(AgentError::internal)?;
            let mut document = edited_document(&written)?;
            let table: DocumentMut = entry
                .to_string()
                .parse()
                .map_err(|cause: TomlError| AgentError::internal(cause.to_string()))?;
            let binds = document
                .entry("bind")
                .or_insert_with(|| {
                    let mut created = EditedTable::new();
                    created.set_implicit(true);
                    Item::Table(created)
                })
                .as_table_like_mut()
                .ok_or_else(|| AgentError::internal("`bind` is not a table".to_owned()))?;
            drop_chord(binds, &canonical);
            binds.insert(&canonical, Item::Table(table.as_table().clone()));
            layers::write_text(&file, &document.to_string()).map_err(AgentError::internal)?;
        }
        Ok(Applied {
            dry_run,
            changes: vec![Change {
                key: format!("wm.bind.{canonical}"),
                before: before
                    .as_ref()
                    .map_or(serde_json::Value::Null, layers::json),
                after: layers::json(&after),
            }],
        })
    }

    /// Takes the chord away from the defaults: writes `off = true`.
    pub fn unset_bind(&self, chord: &str, dry_run: bool) -> Result<Applied, AgentError> {
        let off = Bind {
            off: true,
            ..Bind::default()
        };
        self.set_bind(chord, &off, dry_run)
    }

    /// Drops the user's entry of one chord, or the whole user's `bind` table.
    pub fn reset_bind(&self, chord: Option<&str>, dry_run: bool) -> Result<Applied, AgentError> {
        let Some(chord) = chord else {
            return self.reset(Some("wm.bind"), dry_run);
        };
        let canonical = chord_of(chord)?;
        let spec = wm_spec();
        let user = self.parsed_user_layer(spec)?;
        let Some(dropped) = bind_entry(&binds_of(&user), &canonical).cloned() else {
            return Ok(Applied {
                dry_run,
                changes: Vec::new(),
            });
        };
        let default = bind_entry(&binds_of(&(spec.defaults)()), &canonical).cloned();
        if !dry_run {
            let file = self.user_file(spec);
            let written = layers::read_text(&file).map_err(AgentError::internal)?;
            let mut document = edited_document(&written)?;
            if let Some(binds) = document.get_mut("bind").and_then(Item::as_table_like_mut) {
                drop_chord(binds, &canonical);
                if binds.is_empty() {
                    document.remove("bind");
                }
            }
            layers::write_text(&file, &document.to_string()).map_err(AgentError::internal)?;
        }
        Ok(Applied {
            dry_run,
            changes: vec![Change {
                key: format!("wm.bind.{canonical}"),
                before: layers::json(&dropped),
                after: default
                    .as_ref()
                    .map_or(serde_json::Value::Null, layers::json),
            }],
        })
    }
}
