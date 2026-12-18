//! `rachi i18n list|status|check|build|show` (spec 23.1, 23.2).
//!
//! `list` names the languages found and the language packs installed; `status` counts the coverage of every
//! language by component; `check` holds the catalogs against each other; `build` writes one `<lang>.json` per
//! language with the fallback chain walked, only under `--out`; `show` is what the shell host runs: the catalog
//! of the user's language, read from the catalogs the packages ship. The rules are `crates/rachi-i18n`. `show`
//! never fails over a catalog: what is broken is listed and the next language of the chain answers.
//!
//! `findings` is the check of `rachi doctor`: catalogs and a language file that do not read.

use std::fs;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};
use rachi_agent::{AgentError, DryRunFlag, Report, output_schema};
use rachi_doctor::{Finding, Fix, Severity};
use rachi_i18n::{FULL_LANGUAGES, Tree};
use rachi_module::manifest::Kind;
use rachi_module::registry::Registry;
use rachi_paths::{SystemPaths, UserPaths};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};
use toml_edit::DocumentMut;

use crate::Environment;
use crate::plugin::user_paths;

pub(crate) const LANGUAGE_KEY: &str = "language";

/// A catalog the packages ship has a file or a message that does not read.
pub const CATALOG_UNREADABLE: &str = "i18n.catalog_unreadable";
/// The user's language file is not TOML or names no language.
pub const LANGUAGE_FILE_UNREADABLE: &str = "i18n.language_file_unreadable";

/// The ids `rachi doctor` can raise about the translations.
pub fn finding_ids() -> Vec<&'static str> {
    vec![CATALOG_UNREADABLE, LANGUAGE_FILE_UNREADABLE]
}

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
    /// List the languages that have a catalog, the language packs, and the language in force
    List(Catalogs),
    /// Count the coverage of every language, by component, against English
    Status(Catalogs),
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
    /// The paths whose change means the catalog must be read again: the user's language file and the catalogs
    /// of the languages of the chain. While the language file does not exist, the first path on the way to
    /// it that does not exist.
    watch: Vec<String>,
    /// The user's language file does not exist; `watch` names what will appear on the way to it.
    pending: bool,
}

/// One language of `rachi i18n list`.
#[derive(Serialize, JsonSchema)]
struct ListedLocale {
    locale: String,
    messages: usize,
    /// The catalogs of the language: the file names without `.ftl`.
    components: Vec<String>,
    /// One of the languages every id must be in.
    required: bool,
    /// A message of the user's language is looked for in it.
    in_chain: bool,
}

/// What `rachi i18n list` prints.
#[derive(Serialize, JsonSchema)]
struct Listed {
    dirs: Vec<String>,
    /// The language in force, as `rachi i18n show` chooses it.
    lang: String,
    /// Who said it: `user` (the user's file), `environment` or `default`.
    source: String,
    /// The languages a message is looked for in, in order.
    chain: Vec<String>,
    locales: Vec<ListedLocale>,
    /// The installed language packs: modules of kind `locale`, by address.
    packages: Vec<String>,
}

/// One component of one language.
#[derive(Serialize, JsonSchema)]
struct ComponentCoverage {
    component: String,
    /// The messages of the reference this language has.
    messages: usize,
    /// The messages of the reference.
    total: usize,
    missing: Vec<String>,
}

/// One language of `rachi i18n status`.
#[derive(Serialize, JsonSchema)]
struct LocaleCoverage {
    locale: String,
    /// One of the languages every id must be in.
    required: bool,
    messages: usize,
    total: usize,
    /// Whole percent, rounded down; 100 when the reference is empty.
    coverage: usize,
    components: Vec<ComponentCoverage>,
}

/// What `rachi i18n status` prints.
#[derive(Serialize, JsonSchema)]
struct Status {
    dirs: Vec<String>,
    /// The language the others are counted against.
    reference: String,
    /// The languages every id must be in.
    full: Vec<String>,
    locales: Vec<LocaleCoverage>,
    /// What could not be read and is therefore not counted.
    problems: Vec<Problem>,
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

fn shown_dirs(roots: &[PathBuf]) -> Vec<String> {
    roots
        .iter()
        .map(|root| root.display().to_string())
        .collect()
}

fn required(locale: &str) -> bool {
    FULL_LANGUAGES.contains(&locale)
}

fn list(catalogs: &Catalogs, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let roots = roots(catalogs, environment);
    let tree = Tree::read(&roots);
    let user = user_paths(environment);
    let (lang, source) = language_in_force(user.as_ref(), &mut Vec::new());
    let chain = rachi_i18n::chain(&lang);
    let locales: Vec<ListedLocale> = tree
        .locales
        .iter()
        .map(|(locale, messages)| ListedLocale {
            locale: locale.clone(),
            messages: messages.len(),
            components: tree
                .components
                .get(locale)
                .map(|components| components.keys().cloned().collect())
                .unwrap_or_default(),
            required: required(locale),
            in_chain: chain.contains(locale),
        })
        .collect();
    let mut host = environment.reader();
    let registry = Registry::read(&mut &mut *host, &environment.system)?;
    let packages: Vec<String> = registry
        .modules
        .iter()
        .filter(|installed| installed.manifest.kind == Kind::Locale.name())
        .map(|installed| installed.manifest.address())
        .collect();
    let mut lines: Vec<String> = locales
        .iter()
        .map(|locale| {
            format!(
                "{}\t{} messages\t{}",
                locale.locale,
                locale.messages,
                locale.components.join(", ")
            )
        })
        .collect();
    lines.extend(packages.iter().map(|package| format!("pack\t{package}")));
    lines.push(format!("in force: {lang} ({source})"));
    let listed = Listed {
        dirs: shown_dirs(&roots),
        lang,
        source: source.to_owned(),
        chain,
        locales,
        packages,
    };
    Ok(Report::ok(printed(&listed)?, lines.join("\n")))
}

fn status(catalogs: &Catalogs, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let roots = roots(catalogs, environment);
    let tree = Tree::read(&roots);
    let nothing = std::collections::BTreeMap::new();
    let reference = tree
        .components
        .get(rachi_i18n::FALLBACK_LANGUAGE)
        .unwrap_or(&nothing);
    let total: usize = reference.values().map(|ids| ids.len()).sum();
    let locales: Vec<LocaleCoverage> = tree
        .locales
        .iter()
        .map(|(locale, known)| {
            let components: Vec<ComponentCoverage> = reference
                .iter()
                .map(|(component, ids)| {
                    let missing: Vec<String> = ids
                        .iter()
                        .filter(|id| !known.contains_key(*id))
                        .cloned()
                        .collect();
                    ComponentCoverage {
                        component: component.clone(),
                        messages: ids.len() - missing.len(),
                        total: ids.len(),
                        missing,
                    }
                })
                .collect();
            let messages: usize = components.iter().map(|component| component.messages).sum();
            LocaleCoverage {
                locale: locale.clone(),
                required: required(locale),
                messages,
                total,
                coverage: (messages * 100).checked_div(total).unwrap_or(100),
                components,
            }
        })
        .collect();
    let mut lines: Vec<String> = Vec::new();
    for locale in &locales {
        lines.push(format!(
            "{}\t{}%\t{} of {}",
            locale.locale, locale.coverage, locale.messages, locale.total
        ));
        for component in locale
            .components
            .iter()
            .filter(|one| one.messages < one.total)
        {
            lines.push(format!(
                "    {}\t{} of {}",
                component.component, component.messages, component.total
            ));
        }
    }
    lines.extend(tree.problems.iter().map(line));
    let status = Status {
        dirs: shown_dirs(&roots),
        reference: rachi_i18n::FALLBACK_LANGUAGE.to_owned(),
        full: FULL_LANGUAGES.map(str::to_owned).to_vec(),
        locales,
        problems: tree.problems.iter().map(told).collect(),
    };
    Ok(Report::ok(printed(&status)?, lines.join("\n")))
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
        dirs: shown_dirs(&roots),
        languages,
        full: FULL_LANGUAGES.map(str::to_owned).to_vec(),
    };
    Ok(Report::ok(printed(&checked)?, text))
}

pub(crate) fn write(file: &Path, text: &str) -> Result<(), AgentError> {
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

pub(crate) fn language_of_the_environment() -> Option<String> {
    let said = LANGUAGE_VARIABLES
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())?;
    rachi_i18n::normalize(&said)
}

/// The language without an argument: the user's file, the environment, English; and who said it.
fn language_in_force(
    user: Option<&UserPaths>,
    problems: &mut Vec<Problem>,
) -> (String, &'static str) {
    let of_the_file = user
        .map(UserPaths::language_file)
        .and_then(|file| language_of_the_file(&file, problems));
    language_after(of_the_file)
}

/// The language in force when the user's file names `of_the_file`.
pub(crate) fn language_after(of_the_file: Option<String>) -> (String, &'static str) {
    if let Some(lang) = of_the_file {
        (lang, "user")
    } else if let Some(lang) = language_of_the_environment() {
        (lang, "environment")
    } else {
        (rachi_i18n::FALLBACK_LANGUAGE.to_owned(), "default")
    }
}

/// The first language of the chain of `lang` the shipped catalogs have a message of.
pub(crate) fn texts_from(environment: &Environment, chain: &[String]) -> Option<String> {
    let tree = Tree::read(&[environment.system.i18n_dir()]);
    chain
        .iter()
        .find(|language| {
            tree.locales
                .get(*language)
                .is_some_and(|messages| !messages.is_empty())
        })
        .cloned()
}

fn warning(id: &'static str, evidence: String, hint: &str, command: &str) -> Finding {
    Finding {
        id,
        severity: Severity::Warning,
        evidence,
        fix: Some(Fix {
            hint: hint.to_owned(),
            command: Some(command.to_owned()),
            auto: false,
        }),
    }
}

/// What `rachi doctor` says about the translations (05.6 rule 1 for texts: nothing fails silently). Nothing
/// while no package ships a catalog: a system without the shell has no texts to show.
pub fn findings(system: &SystemPaths, user: Option<&UserPaths>) -> Vec<Finding> {
    let root = system.i18n_dir();
    if !root.is_dir() {
        return Vec::new();
    }
    let mut findings: Vec<Finding> = Tree::read(&[root])
        .problems
        .iter()
        .map(|problem| {
            warning(
                CATALOG_UNREADABLE,
                line(problem),
                "The text is shown in the next language of the chain, or as its id; reinstall the package that ships the file",
                "rachi i18n status",
            )
        })
        .collect();
    let mut problems = Vec::new();
    if let Some(user) = user {
        language_of_the_file(&user.language_file(), &mut problems);
    }
    findings.extend(problems.iter().map(|problem| {
        warning(
            LANGUAGE_FILE_UNREADABLE,
            format!("{}: {}", problem.file, problem.message),
            "The language of the environment is used instead; choose the language again",
            "rachi locale set <lang> --session",
        )
    }));
    findings
}

fn show(arguments: &ShowArguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    let mut problems = Vec::new();
    let user = user_paths(environment);
    let language_file = user.as_ref().map(UserPaths::language_file);
    let (lang, source) = if let Some(tag) = &arguments.lang {
        let lang = rachi_i18n::normalize(tag).ok_or_else(|| {
            AgentError::invalid_input(format!(
                "`{tag}` is not a language tag such as `ru` or `pt-BR`"
            ))
            .detail("argument", "--lang")
            .detail("value", tag.clone())
        })?;
        (lang, "argument")
    } else {
        language_in_force(user.as_ref(), &mut problems)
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
    let watch = crate::watch::list(
        language_file
            .iter()
            .chain(tree.files.iter().filter(of_the_chain)),
    );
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
        Command::List(catalogs) => list(catalogs, environment),
        Command::Status(catalogs) => status(catalogs, environment),
        Command::Check(catalogs) => check(catalogs, environment),
        Command::Build(arguments) => build(arguments, environment),
        Command::Show(arguments) => show(arguments, environment),
    }
}

/// `rachi schema i18n`: what each command prints.
pub fn schema() -> Result<Value, AgentError> {
    Ok(json!({
        "commands": {
            "list": output_schema::<Listed>(),
            "status": output_schema::<Status>(),
            "check": output_schema::<Checked>(),
            "build": output_schema::<Built>(),
            "show": output_schema::<Shown>(),
        },
        "doctor": finding_ids(),
    }))
}
