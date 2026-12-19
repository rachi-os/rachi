//! `rachi notify send`: an ordinary `Notify` call on the session bus (05.13 §8), as any program
//! makes it, so the path other programs' notifications take is the one that is tested, and any
//! notification server works, not only `rachi-notifyd`.

use std::collections::BTreeMap;

use clap::{Args, ValueEnum};
use rachi_agent::{AgentError, DryRunFlag, Report};
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};
use zbus::fdo::DBusProxy;
use zbus::names::BusName;
use zbus::{Connection, Proxy, Variant, block_on};

use super::errors::NO_SERVER;
use crate::Environment;

const BUS_NAME: &str = "org.freedesktop.Notifications";
const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
const DEFAULT_APP: &str = "rachi";

const CAPABILITY_ACTIONS: &str = "actions";
const CAPABILITY_BODY_MARKUP: &str = "body-markup";
const IGNORED_ACTIONS: &str = "actions";

const SERVER_DEFAULT_EXPIRE: i32 = -1;
const NEVER_EXPIRE: i32 = 0;

const HINT_URGENCY: &str = "urgency";
const HINT_VALUE: &str = "value";

#[derive(Clone, Copy, ValueEnum)]
pub enum Urgency {
    Low,
    Normal,
    Critical,
}

impl Urgency {
    fn byte(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Normal => 1,
            Self::Critical => 2,
        }
    }
}

/// `--expire`: a time in milliseconds, or `never`.
#[derive(Clone, Copy)]
pub struct Expire(i32);

fn parse_expire(text: &str) -> Result<Expire, String> {
    if text == "never" {
        return Ok(Expire(NEVER_EXPIRE));
    }
    match text.parse::<i32>() {
        Ok(milliseconds) if milliseconds > 0 => Ok(Expire(milliseconds)),
        _ => Err("a number of milliseconds above 0, or `never`".to_owned()),
    }
}

/// `--action key=label`.
#[derive(Clone)]
pub struct Action {
    key: String,
    label: String,
}

fn parse_action(text: &str) -> Result<Action, String> {
    match text.split_once('=') {
        Some((key, label)) if !key.is_empty() => Ok(Action {
            key: key.to_owned(),
            label: label.to_owned(),
        }),
        _ => Err("`key=label` with a key".to_owned()),
    }
}

#[derive(Clone, PartialEq)]
enum HintValue {
    Bool(bool),
    Int(i32),
    Text(String),
}

/// `--hint name:type:value`, with the type `bool`, `int` or `string`.
#[derive(Clone)]
pub struct Hint {
    name: String,
    value: HintValue,
}

fn parse_hint(text: &str) -> Result<Hint, String> {
    const SHAPE: &str = "`name:type:value`, the type `bool`, `int` or `string`";
    let mut parts = text.splitn(3, ':');
    let (Some(name), Some(kind), Some(value)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(SHAPE.to_owned());
    };
    if name.is_empty() {
        return Err(SHAPE.to_owned());
    }
    if name == HINT_URGENCY || name == HINT_VALUE {
        return Err(format!("`{name}` has a flag of its own: `--{name}`"));
    }
    let value = match kind {
        "bool" => value
            .parse()
            .map(HintValue::Bool)
            .map_err(|_| "a bool is `true` or `false`".to_owned())?,
        "int" => value
            .parse()
            .map(HintValue::Int)
            .map_err(|_| "an int is a whole number of 32 bits".to_owned())?,
        "string" => HintValue::Text(value.to_owned()),
        _ => return Err(SHAPE.to_owned()),
    };
    Ok(Hint {
        name: name.to_owned(),
        value,
    })
}

#[derive(Args)]
pub struct Arguments {
    /// The title of the notification
    summary: String,
    /// The text under the title; shown as typed, `<` and `&` included
    body: Option<String>,
    /// The name of the sending program, as the server shows it
    #[arg(long, default_value = DEFAULT_APP)]
    app: String,
    /// An icon name or an absolute path
    #[arg(long)]
    icon: Option<String>,
    /// How much it matters; the server default when not given
    #[arg(long, value_enum)]
    urgency: Option<Urgency>,
    /// Milliseconds before it goes away, or `never`; the server's own time when not given
    #[arg(long, value_parser = parse_expire)]
    expire: Option<Expire>,
    /// The id a previous send gave: the notification is replaced as a whole, so repeat the title and text
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    replace: Option<u32>,
    /// A button, `key=label`; may be repeated
    #[arg(long = "action", value_parser = parse_action)]
    actions: Vec<Action>,
    /// A progress bar, 0 to 100 (the hint `value`)
    #[arg(long, value_parser = clap::value_parser!(u8).range(0..=100))]
    value: Option<u8>,
    /// Any other hint, `name:type:value`; may be repeated
    #[arg(long = "hint", value_parser = parse_hint)]
    hints: Vec<Hint>,
    #[command(flatten)]
    dry_run: DryRunFlag,
}

/// What the call carries, in the form `--dry-run` prints.
#[derive(Serialize, JsonSchema)]
struct Outgoing {
    app: String,
    /// 0 when it is a new notification.
    replaces_id: u32,
    icon: String,
    summary: String,
    /// As it goes on the wire: escaped when the server named `body-markup`.
    body: String,
    /// `key`, `label` pairs, flat, as `Notify` takes them.
    actions: Vec<String>,
    /// Name to value; a boolean, a number or a string.
    hints: BTreeMap<String, Value>,
    /// Milliseconds; -1 the server's default, 0 never.
    expire_timeout: i32,
}

/// What `rachi notify send` prints.
#[derive(Serialize, JsonSchema)]
struct Sent {
    /// The id the server gave; null under `--dry-run`.
    id: Option<u32>,
    /// The server kept the id asked for with `--replace`.
    replaced: bool,
    /// What the server does not support and so will not show: `actions`.
    ignored: Vec<String>,
    dry_run: bool,
    /// The call that would be made; only under `--dry-run`.
    #[serde(skip_serializing_if = "Option::is_none")]
    would_send: Option<Outgoing>,
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn hints_of(arguments: &Arguments) -> BTreeMap<String, Value> {
    let mut hints = BTreeMap::new();
    if let Some(urgency) = arguments.urgency {
        hints.insert(HINT_URGENCY.to_owned(), json!(urgency.byte()));
    }
    if let Some(value) = arguments.value {
        hints.insert(HINT_VALUE.to_owned(), json!(value));
    }
    for hint in &arguments.hints {
        let value = match &hint.value {
            HintValue::Bool(flag) => json!(flag),
            HintValue::Int(number) => json!(number),
            HintValue::Text(text) => json!(text),
        };
        hints.insert(hint.name.clone(), value);
    }
    hints
}

fn outgoing(arguments: &Arguments, capabilities: &[String]) -> Outgoing {
    let body = arguments.body.clone().unwrap_or_default();
    let body = if capabilities
        .iter()
        .any(|name| name == CAPABILITY_BODY_MARKUP)
    {
        escaped(&body)
    } else {
        body
    };
    Outgoing {
        app: arguments.app.clone(),
        replaces_id: arguments.replace.unwrap_or(0),
        icon: arguments.icon.clone().unwrap_or_default(),
        summary: arguments.summary.clone(),
        body,
        actions: arguments
            .actions
            .iter()
            .flat_map(|action| [action.key.clone(), action.label.clone()])
            .collect(),
        hints: hints_of(arguments),
        expire_timeout: arguments
            .expire
            .map_or(SERVER_DEFAULT_EXPIRE, |expire| expire.0),
    }
}

fn ignored(arguments: &Arguments, capabilities: &[String]) -> Vec<String> {
    let mut ignored = Vec::new();
    let has_actions = capabilities.iter().any(|name| name == CAPABILITY_ACTIONS);
    if !arguments.actions.is_empty() && !has_actions {
        ignored.push(IGNORED_ACTIONS.to_owned());
    }
    ignored
}

/// A hint on the wire: the urgency is a byte, a progress value and an integer 32 bits.
fn variant_of(name: &str, value: &Value) -> Variant<'static> {
    match value {
        Value::Bool(flag) => Variant::from(*flag),
        Value::Number(number) if name == HINT_URGENCY => {
            Variant::from(u8::try_from(number.as_u64().unwrap_or(1)).unwrap_or(1))
        }
        Value::Number(number) => {
            Variant::from(i32::try_from(number.as_i64().unwrap_or(0)).unwrap_or(0))
        }
        Value::String(text) => Variant::from(text.clone()),
        other => Variant::from(other.to_string()),
    }
}

fn no_server(reason: impl std::fmt::Display) -> AgentError {
    AgentError::new(NO_SERVER, "no notification server is on the session bus")
        .detail("reason", reason.to_string())
}

async fn capabilities_of(connection: &Connection) -> Result<Vec<String>, AgentError> {
    let name = BusName::try_from(BUS_NAME).map_err(AgentError::internal)?;
    let owned = DBusProxy::new(connection)
        .await
        .map_err(AgentError::internal)?
        .name_has_owner(name)
        .await
        .map_err(AgentError::internal)?;
    if !owned {
        return Err(no_server(format!("nobody owns {BUS_NAME}")));
    }
    server(connection)
        .await?
        .call("GetCapabilities", &())
        .await
        .map_err(AgentError::internal)
}

async fn server(connection: &Connection) -> Result<Proxy<'_>, AgentError> {
    Proxy::new(connection, BUS_NAME, OBJECT_PATH, BUS_NAME)
        .await
        .map_err(AgentError::internal)
}

async fn deliver(connection: &Connection, call: &Outgoing) -> Result<u32, AgentError> {
    let hints: std::collections::HashMap<&str, Variant<'static>> = call
        .hints
        .iter()
        .map(|(name, value)| (name.as_str(), variant_of(name, value)))
        .collect();
    server(connection)
        .await?
        .call(
            "Notify",
            &(
                &call.app,
                call.replaces_id,
                &call.icon,
                &call.summary,
                &call.body,
                &call.actions,
                hints,
                call.expire_timeout,
            ),
        )
        .await
        .map_err(AgentError::internal)
}

async fn send_on_bus(arguments: &Arguments) -> Result<Sent, AgentError> {
    let connection = Connection::session().await.map_err(no_server)?;
    let capabilities = capabilities_of(&connection).await?;
    let call = outgoing(arguments, &capabilities);
    let ignored = ignored(arguments, &capabilities);
    let dry_run = arguments.dry_run.dry_run;
    if dry_run {
        return Ok(Sent {
            id: None,
            replaced: false,
            ignored,
            dry_run,
            would_send: Some(call),
        });
    }
    let id = deliver(&connection, &call).await?;
    Ok(Sent {
        id: Some(id),
        replaced: call.replaces_id != 0 && call.replaces_id == id,
        ignored,
        dry_run,
        would_send: None,
    })
}

pub fn run(arguments: &Arguments, environment: &Environment) -> Result<Report<Value>, AgentError> {
    if environment.relocated {
        return Err(AgentError::invalid_input(
            "this command sends to the session's notification server: --root cannot move it",
        )
        .detail("argument", "--root"));
    }
    let sent = block_on(send_on_bus(arguments))?;
    let text = match (sent.id, sent.dry_run) {
        (_, true) => "would send the notification".to_owned(),
        (Some(id), false) if sent.replaced => format!("replaced notification {id}"),
        (Some(id), false) => format!("sent notification {id}"),
        (None, false) => "sent the notification".to_owned(),
    };
    let text = if sent.ignored.is_empty() {
        text
    } else {
        format!("{text} (the server ignores: {})", sent.ignored.join(", "))
    };
    Ok(Report::ok(
        serde_json::to_value(&sent).map_err(AgentError::internal)?,
        text,
    ))
}

pub fn schema() -> Value {
    rachi_agent::output_schema::<Sent>()
}
