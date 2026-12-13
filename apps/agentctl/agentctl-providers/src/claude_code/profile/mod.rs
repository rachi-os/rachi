//! Subscription facts: which plan an account is on and when it ends. Two
//! sources, merged in this order: the login files Claude Code writes (free,
//! offline, as new as the saved login) and Anthropic's OAuth profile endpoint
//! (fresher, needs a token that still works; see `fetch`).

mod ends;
mod fetch;
mod json;
#[cfg(test)]
mod tests;

use agentctl_core::time::Moment;
use serde_json::Value;

use super::plan::plan_label;

pub use ends::{EndKind, Ending, Period, ends};
pub use fetch::{FetchError, PROFILE_URL, Probe, ProfileFetch, ProfileRequest, probe};

const FREE_ORG_TYPES: [&str; 2] = ["claude_free", "free"];
/// Billing values that mean "nothing is paid", not a payment method.
const NO_BILLING: [&str; 5] = ["", "none", "null", "free", "no_billing"];

/// What an account's subscription looks like. Empty text and `false` mean
/// "unknown"; dates are ISO 8601 UTC text as `Moment` prints them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub plan: String,
    pub tier: String,
    pub org_type: String,
    pub seat: String,
    pub billing: String,
    pub status: String,
    pub started_at: String,
    pub trial_ends_at: String,
    pub trial_days: u32,
    pub extra_usage: bool,
    pub org: String,
    pub role: String,
}

/// The raw fields both sources are read into before `Snapshot::build`.
#[derive(Default)]
struct Fields<'value> {
    tier: Option<&'value Value>,
    org_type: Option<&'value Value>,
    subscription: Option<&'value Value>,
    seat: Option<&'value Value>,
    billing: Option<&'value Value>,
    status: Option<&'value Value>,
    started: Option<&'value Value>,
    trial_ends: Option<&'value Value>,
    trial_days: Option<&'value Value>,
    extra: Option<&'value Value>,
    org_name: Option<&'value Value>,
    role: Option<&'value Value>,
}

impl Snapshot {
    /// From the answer of `/api/oauth/profile`.
    pub fn parse(payload: &Value) -> Self {
        let account = payload.get("account").filter(|value| value.is_object());
        let org = payload
            .get("organization")
            .filter(|value| value.is_object());
        let flag = |key: &str| {
            account
                .and_then(|fields| fields.get(key))
                .is_some_and(truthy)
        };
        let subscription = if flag("has_claude_max") {
            Value::from("Max")
        } else if flag("has_claude_pro") {
            Value::from("Pro")
        } else {
            Value::Null
        };
        let field = |key: &str| org.and_then(|fields| fields.get(key));
        Self::build(Fields {
            tier: field("rate_limit_tier"),
            org_type: field("organization_type"),
            subscription: Some(&subscription),
            seat: field("seat_tier"),
            billing: field("billing_type"),
            status: field("subscription_status"),
            started: field("subscription_created_at"),
            trial_ends: field("claude_code_trial_ends_at"),
            trial_days: field("claude_code_trial_duration_days"),
            extra: field("has_extra_usage_enabled"),
            org_name: field("name"),
            role: None,
        })
    }

    /// From the files Claude Code keeps on disk (`claudeAiOauth` and
    /// `oauthAccount`); no network.
    pub fn from_login(oauth: &Value, account: &Value) -> Self {
        let from_account = |key: &str| account.get(key);
        let set_field = |key: &str| from_account(key).filter(|value| truthy(value));
        let tier = set_field("organizationRateLimitTier").or_else(|| oauth.get("rateLimitTier"));
        let seat = set_field("seatTier").or_else(|| from_account("userRateLimitTier"));
        Self::build(Fields {
            tier,
            org_type: from_account("organizationType"),
            subscription: oauth.get("subscriptionType"),
            seat,
            billing: from_account("billingType"),
            status: from_account("subscriptionStatus"),
            started: from_account("subscriptionCreatedAt"),
            trial_ends: from_account("claudeCodeTrialEndsAt"),
            trial_days: from_account("claudeCodeTrialDurationDays"),
            extra: from_account("hasExtraUsageEnabled"),
            org_name: from_account("organizationName"),
            role: from_account("organizationRole"),
        })
    }

    fn build(fields: Fields<'_>) -> Self {
        let tier = text(fields.tier);
        let org_type = text(fields.org_type);
        Self {
            plan: plan_label(&tier, &org_type, &text(fields.subscription)),
            tier,
            org_type,
            seat: text(fields.seat),
            billing: text(fields.billing),
            status: text(fields.status),
            started_at: iso(fields.started),
            trial_ends_at: iso(fields.trial_ends),
            trial_days: whole_days(fields.trial_days),
            extra_usage: fields.extra.is_some_and(truthy),
            org: text(fields.org_name),
            role: text(fields.role),
        }
    }

    /// Later snapshots win field by field; an empty text never overwrites a
    /// filled one. `None` stands for "no snapshot" and is skipped. `trial_days`
    /// and `extra_usage` are never "empty", so a later snapshot always sets them.
    pub fn merge(snapshots: &[Option<&Snapshot>]) -> Self {
        let mut merged = Self::default();
        for later in snapshots.iter().flatten() {
            let keep = |earlier: &mut String, value: &str| {
                if !value.is_empty() {
                    *earlier = value.to_string();
                }
            };
            keep(&mut merged.plan, &later.plan);
            keep(&mut merged.tier, &later.tier);
            keep(&mut merged.org_type, &later.org_type);
            keep(&mut merged.seat, &later.seat);
            keep(&mut merged.billing, &later.billing);
            keep(&mut merged.status, &later.status);
            keep(&mut merged.started_at, &later.started_at);
            keep(&mut merged.trial_ends_at, &later.trial_ends_at);
            keep(&mut merged.org, &later.org);
            keep(&mut merged.role, &later.role);
            merged.trial_days = later.trial_days;
            merged.extra_usage = later.extra_usage;
        }
        merged
    }

    /// How the plan is paid for; empty when there is nothing to pay.
    pub fn billing_label(&self) -> String {
        let billing = self.billing.trim();
        let lower = billing.to_lowercase();
        if NO_BILLING.contains(&lower.as_str()) {
            return String::new();
        }
        match lower.as_str() {
            "apple_subscription" => "Apple".to_string(),
            "google_play_subscription" => "Google Play".to_string(),
            "stripe" | "stripe_subscription" => "card".to_string(),
            "invoice" => "invoice".to_string(),
            "manual" => "manual".to_string(),
            _ => billing.replace('_', " "),
        }
    }

    /// No paid plan: nothing renews, and a past cancellation is behind us.
    pub fn is_free(&self) -> bool {
        self.plan.to_lowercase() == "free"
            || FREE_ORG_TYPES.contains(&self.org_type.to_lowercase().as_str())
    }
}

/// Python-style truthiness of a JSON value: what `bool(x)` says.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|float| float != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(fields) => !fields.is_empty(),
    }
}

/// Any value as trimmed text; `null` and a missing key are empty.
fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.trim().to_string(),
        Some(other) => other.to_string(),
    }
}

/// A date value normalised to ISO UTC text; unreadable or empty is empty.
fn iso(value: Option<&Value>) -> String {
    Moment::parse(&text(value)).map_or_else(String::new, |moment| moment.to_string())
}

/// A count of days given as a number or as digits in text; otherwise 0.
fn whole_days(value: Option<&Value>) -> u32 {
    match value {
        Some(Value::Number(number)) => number.as_u64().and_then(|days| days.try_into().ok()),
        Some(Value::String(digits)) if digits.chars().all(|digit| digit.is_ascii_digit()) => {
            digits.parse().ok()
        }
        _ => None,
    }
    .unwrap_or(0)
}
