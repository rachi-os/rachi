//! `rachi i18n check|build|show` (spec 23.1, 23.2).
//!
//! `check` holds the catalogs against each other; `build` writes one `<lang>.json` per language with the
//! fallback chain walked, only under `--out`; `show` is what the shell host runs: the catalog of the user's
//! language, read from the catalogs the packages ship. The rules are `crates/rachi-i18n`. `show` never fails
//! over a catalog: what is broken is listed and the next language of the chain answers.

use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_i18n::{FULL_LANGUAGES, Tree};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};
use toml_edit::DocumentMut;

use crate::Environment;
use crate::plugin::user_paths;

const LANGUAGE_KEY: &str = "language";
/// The variables that say the language of messages, the strongest first (POSIX).
const LANGUAGE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

#[derive(Args)]
pub struct Catalogs {
    /// A catalog directory (`<locale>/<component>.ftl` in it), the first wins; default: what the packages ship
    #[arg(long = "dir", value_name = "DIR")]
    dirs: Vec<PathBuf>,
}

#[derive(Args)]
pub struct BuildArguments {
    #[command(flatten)]
    catalogs: Catalogs,
    /// Write `<lang>.json` into this directory
    #[arg(long, value_name = "DIR")]
    out: PathBuf,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

#[derive(Args)]
pub struct ShowArguments {
    #[command(flatten)]
    catalogs: Catalogs,
    /// The language tag instead of the user's language
    #[arg(long, value_name = "TAG")]
    lang: Option<String>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Check the catalogs: every id in `en` and `ru`, the same arguments, nothing a host cannot show
    Check(Catalogs),
    /// Write one `<lang>.json` per language, the fallback chain walked
    Build(BuildArguments),
    /// Print the catalog of the user's language: what the shell fills its `I18n` from
    Show(ShowArguments),
}

/// Something wrong with a catalog.
#[derive(Serialize, JsonSchema)]
struct Problem {
    locale: String,
    /// Empty when the problem is not of one file.
    file: String,
    /// Empty when the problem is of a file or a language as a whole.
    id: String,
    message: String,
}

/// What `rachi i18n check` prints.
#[derive(Serialize, JsonSchema)]
struct Checked {
    dirs: Vec<String>,
    /// The languages found, with the number of messages of each.
    languages: Map<String, Value>,
    /// The languages every id must be in.
    full: Vec<String>,
}

/// One language of `rachi i18n build`.
#[derive(Serialize, JsonSchema)]
struct BuiltCatalog {
    lang: String,
    file: String,
    messages: usize,
    /// The file did not hold this content before.
    changed: bool,
}

/// What `rachi i18n build` prints.
#[derive(Serialize, JsonSchema)]
struct Built {
    dry_run: bool,
    catalogs: Vec<BuiltCatalog>,
}

/// What `rachi i18n show` prints.
#[derive(Serialize, JsonSchema)]
struct Shown {
    format: u32,
    /// The language in force.
    lang: String,
    /// Who said it: `argument`, `user` (the user's file), `environment` or `default`.
    source: String,
    /// The languages a message is looked for in, in order.
    chain: Vec<String>,
    /// By id: a text with `{ $name }` placeholders, or the variants of a selector (`by`, `rules`, `when`, `other`).
    messages: Map<String, Value>,
    /// By language: the plural category of a whole number below 200; above, of `100 + number % 100`.
    plurals: Map<String, Value>,
    /// What could not be read; the messages of it come from the next language of the chain.
    problems: Vec<Problem>,
    /// The files whose change means the catalog must be read again.
    watch: Vec<String>,
    /// The user's language file does not exist and a file watch cannot see it appear: ask again from time to time.
    pending: bool,
}

fn printed<Data: Serialize>(data: &Data) -> Result<Value, AgentError> {
    serde_json::to_value(data).map_err(AgentError::internal)
}

fn told(problem: &rachi_i18n::Problem) -> Problem {
    Problem {
        locale: problem.locale.clone(),
        file: problem.file.clone(),
        id: problem.id.clone(),
        message: problem.message.clone(),
    }
}

fn line(problem: &rachi_i18n::Problem) -> String {
    let place: Vec<&str> = [&problem.file, &problem.locale, &problem.id]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(String::as_str)
        .collect();
    format!("{}: {}", place.join(" "), problem.message)
}

fn roots(catalogs: &Catalogs, environment: &Environment) -> Vec<PathBuf> {
    if catalogs.dirs.is_empty() {
        vec![environment.system.i18n_dir()]
    } else {
        catalogs.dirs.clone()
    }
}

/// The catalogs, or a refusal that names everything wrong with them.
fn held(
    catalogs: &Catalogs,
    environment: &Environment,
) -> Result<(Vec<PathBuf>, Tree), AgentError> {
    let roots = roots(catalogs, environment);
    let tree = Tree::read(&roots);
    let problems = rachi_i18n::check(&tree, &FULL_LANGUAGES);
    if problems.is_empty() {
        return Ok((roots, tree));
    }
    let lines: Vec<String> = problems.iter().map(line).collect();
    Err(AgentError::invalid_input(format!(
        "the catalogs do not hold ({}):\n{}",
        problems.len(),
        lines.join("\n")
    ))
    .detail("argument", "--dir")
    .detail("value", json!(lines)))
}

fn check(catalogs: &Catalogs, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let (roots, tree) = held(catalogs, environment)?;
    let languages: Map<String, Value> = tree
        .locales
        .iter()
        .map(|(locale, messages)| (locale.clone(), json!(messages.len())))
        .collect();
    let text = languages
        .iter()
        .map(|(locale, count)| format!("{locale}: {count} messages"))
        .collect::<Vec<_>>()
        .join("\n");
    let checked = Checked {
        dirs: roots
            .iter()
            .map(|root| root.display().to_string())
            .collect(),
        languages,
        full: FULL_LANGUAGES.map(str::to_owned).to_vec(),
    };
    Ok(Report::ok(printed(&checked)?, text))
}

fn write(file: &Path, text: &str) -> Result<(), AgentError> {
    let failed =
        |cause: std::io::Error| AgentError::internal(format!("{}: {cause}", file.display()));
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    let mut temporary = file.as_os_str().to_owned();
    temporary.push(format!(".{}.tmp", std::process::id()));
    fs::write(&temporary, text)
        .and_then(|()| fs::rename(&temporary, file))
        .map_err(failed)
}

fn build(
    arguments: &BuildArguments,
    environment: &Environment,
) -> Result<Report<Value>, AgentError> {
    let (_, tree) = held(&arguments.catalogs, environment)?;
    let dry_run = arguments.dry_run.dry_run;
    let mut catalogs = Vec::new();
    for locale in tree.locales.keys() {
        let catalog = rachi_i18n::catalog(&tree, locale);
        let mut text = serde_json::to_string_pretty(&catalog).map_err(AgentError::internal)?;
        text.push('\n');
        let file = arguments.out.join(format!("{locale}.json"));
        let changed = fs::read_to_string(&file).ok().as_deref() != Some(text.as_str());
        if changed && !dry_run {
            write(&file, &text)?;
        }
        catalogs.push(BuiltCatalog {
            lang: locale.clone(),
            file: file.display().to_string(),
            messages: catalog.messages.len(),
            changed,
        });
    }
    let lines: Vec<String> = catalogs
        .iter()
        .map(|catalog| match (catalog.changed, dry_run) {
            (false, _) => format!("{}: {} is up to date", catalog.lang, catalog.file),
            (true, true) => format!("{}: would write {}", catalog.lang, catalog.file),
            (true, false) => format!("{}: wrote {}", catalog.lang, catalog.file),
        })
        .collect();
    Ok(Report::ok(
        printed(&Built { dry_run, catalogs })?,
        lines.join("\n"),
    ))
}

/// The language the user's file names. A file that cannot be read as one is a problem, not a failure: the
/// shell must still get a catalog.
fn language_of_the_file(file: &Path, problems: &mut Vec<Problem>) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let mut problem = |message: String| {
        problems.push(Problem {
            locale: String::new(),
            file: file.display().to_string(),
            id: String::new(),
            message,
        });
        None
    };
    let document: DocumentMut = match text.parse() {
        Ok(document) => document,
        Err(cause) => {
            return problem(format!(
                "not TOML: {}",
                toml_edit::TomlError::message(&cause)
            ));
        }
    };
    let named = document.get(LANGUAGE_KEY)?;
    match named.as_str().and_then(rachi_i18n::normalize) {
        Some(language) => Some(language),
        None => problem(format!(
            "`{LANGUAGE_KEY}` is not a language tag such as \"ru\" or \"pt-BR\""
        )),
    }
}

fn language_of_the_environment() -> Option<String> {
    let said = LANGUAGE_VARIABLES
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())?;
    rachi_i18n::normalize(&said)
}

fn show(arguments: &ShowArguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let mut problems = Vec::new();
    let language_file = user_paths(environment).map(|user| user.language_file());
    let (lang, source) = if let Some(tag) = &arguments.lang {
        let lang = rachi_i18n::normalize(tag).ok_or_else(|| {
            AgentError::invalid_input(format!(
                "`{tag}` is not a language tag such as `ru` or `pt-BR`"
            ))
            .detail("argument", "--lang")
            .detail("value", tag.clone())
        })?;
        (lang, "argument")
    } else if let Some(lang) = language_file
        .as_deref()
        .and_then(|file| language_of_the_file(file, &mut problems))
    {
        (lang, "user")
    } else if let Some(lang) = language_of_the_environment() {
        (lang, "environment")
    } else {
        (rachi_i18n::FALLBACK_LANGUAGE.to_owned(), "default")
    };
    let tree = Tree::read(&roots(&arguments.catalogs, environment));
    let catalog = rachi_i18n::catalog(&tree, &lang);
    let in_the_chain = |locale: &str| catalog.chain.iter().any(|language| language == locale);
    problems.extend(
        tree.problems
            .iter()
            .filter(|problem| in_the_chain(&problem.locale))
            .map(told),
    );
    if catalog.messages.is_empty() {
        problems.push(Problem {
            locale: lang.clone(),
            file: String::new(),
            id: String::new(),
            message: "no catalog of any language of the chain: every text is shown as its id"
                .to_owned(),
        });
    }
    let of_the_chain = |file: &&PathBuf| {
        file.parent()
            .and_then(Path::file_name)
            .is_some_and(|locale| in_the_chain(&locale.to_string_lossy()))
    };
    let watched_language_file = language_file.as_ref().filter(|file| file.exists());
    let watch: Vec<String> = watched_language_file
        .into_iter()
        .chain(tree.files.iter().filter(of_the_chain))
        .map(|file| file.display().to_string())
        .collect();
    let Value::Object(mut document) = printed(&catalog)? else {
        return Err(AgentError::internal("the catalog is not an object"));
    };
    let mut part = |name: &str| match document.remove(name) {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    let shown = Shown {
        format: catalog.format,
        lang,
        source: source.to_owned(),
        chain: catalog.chain.clone(),
        messages: part("messages"),
        plurals: part("plurals"),
        problems,
        pending: arguments.lang.is_none() && watched_language_file.is_none(),
        watch,
    };
    let text = format!(
        "{} ({}), {} messages, {} problems",
        shown.lang,
        shown.source,
        shown.messages.len(),
        shown.problems.len()
    );
    Ok(Report::ok(printed(&shown)?, text))
}

pub fn run(command: &Command, environment: &Environment) -> Result<Report<Value>, AgentError> {
    match command {
        Command::Check(catalogs) => check(catalogs, environment),
        Command::Build(arguments) => build(arguments, environment),
        Command::Show(arguments) => show(arguments, environment),
    }
}

/// `rachi schema i18n`: what each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "check": output_schema::<Checked>(),
            "build": output_schema::<Built>(),
            "show": output_schema::<Shown>(),
        },
    }))
}
