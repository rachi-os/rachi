//! The catalogs on disk: `<root>/<locale>/<component>.ftl` (23.1). The roots are a search path, the first
//! root that has a message wins; inside one root an id belongs to one file.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::catalog::normalize;
use crate::source::{Message, parse};

const EXTENSION: &str = "ftl";

/// Something wrong with a catalog. `id` is empty when it is about a file or a language as a whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub locale: String,
    pub file: String,
    pub id: String,
    pub message: String,
}

/// Every message of every language found under the roots, and what could not be read.
#[derive(Debug, Default)]
pub struct Tree {
    pub locales: BTreeMap<String, BTreeMap<String, Message>>,
    pub problems: Vec<Problem>,
    /// By language and component (the file name without `.ftl`): the ids of the messages it gave.
    pub components: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// The `.ftl` files read, in the order they were read.
    pub files: Vec<PathBuf>,
}

fn sorted(directory: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = fs::read_dir(directory)
        .map(|entries| entries.flatten().map(|entry| entry.path()).collect())
        .unwrap_or_default();
    entries.sort();
    entries
}

impl Tree {
    /// Reads the roots in order. A root that does not exist holds nothing; a file that cannot be read or an
    /// entry that cannot be shown is a problem, and everything else is still read.
    pub fn read(roots: &[PathBuf]) -> Self {
        let mut tree = Self::default();
        for root in roots {
            for directory in sorted(root).into_iter().filter(|path| path.is_dir()) {
                let name = directory
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                match normalize(&name) {
                    Some(locale) if locale == name => tree.read_locale(&locale, &directory),
                    _ => tree.problems.push(Problem {
                        locale: name,
                        file: directory.display().to_string(),
                        id: String::new(),
                        message: "the directory name is not a language tag such as `ru` or `pt-BR`"
                            .to_owned(),
                    }),
                }
            }
        }
        tree
    }

    fn read_locale(&mut self, locale: &str, directory: &Path) {
        let mut found: BTreeMap<String, (String, Message)> = BTreeMap::new();
        let files = sorted(directory).into_iter().filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == EXTENSION)
        });
        for file in files {
            let shown = file.display().to_string();
            let component = file
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            let problem = |id: String, message: String| Problem {
                locale: locale.to_owned(),
                file: shown.clone(),
                id,
                message,
            };
            self.files.push(file.clone());
            let text = match fs::read_to_string(&file) {
                Ok(text) => text,
                Err(cause) => {
                    self.problems
                        .push(problem(String::new(), format!("cannot be read: {cause}")));
                    continue;
                }
            };
            let source = parse(&text, locale);
            for (id, message) in source.problems {
                self.problems.push(problem(id, message));
            }
            for (id, message) in source.messages {
                match found.entry(id) {
                    Entry::Occupied(taken) => {
                        let message = "declared in two files of one language".to_owned();
                        self.problems.push(problem(taken.key().clone(), message));
                    }
                    Entry::Vacant(free) => {
                        free.insert((component.clone(), message));
                    }
                }
            }
        }
        let known = self.locales.entry(locale.to_owned()).or_default();
        let components = self.components.entry(locale.to_owned()).or_default();
        for (id, (component, message)) in found {
            if let Entry::Vacant(free) = known.entry(id.clone()) {
                free.insert(message);
                components.entry(component).or_default().insert(id);
            }
        }
    }
}
