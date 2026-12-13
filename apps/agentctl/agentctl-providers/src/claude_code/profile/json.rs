//! A snapshot as plain JSON, for the account meta that keeps what the login files
//! and the profile endpoint said.

use serde_json::{Value, json};

use super::Snapshot;

impl Snapshot {
    pub fn to_json(&self) -> Value {
        json!({
            "plan": self.plan,
            "tier": self.tier,
            "orgType": self.org_type,
            "seat": self.seat,
            "billing": self.billing,
            "status": self.status,
            "startedAt": self.started_at,
            "trialEndsAt": self.trial_ends_at,
            "trialDays": self.trial_days,
            "extraUsage": self.extra_usage,
            "org": self.org,
            "role": self.role,
        })
    }

    /// The inverse of `to_json`; a missing or empty value is `None`, a missing field is empty.
    pub fn from_json(value: Option<&Value>) -> Option<Snapshot> {
        let value = value.filter(|found| found.is_object())?;
        let text = |key: &str| value[key].as_str().unwrap_or_default().to_string();
        Some(Snapshot {
            plan: text("plan"),
            tier: text("tier"),
            org_type: text("orgType"),
            seat: text("seat"),
            billing: text("billing"),
            status: text("status"),
            started_at: text("startedAt"),
            trial_ends_at: text("trialEndsAt"),
            trial_days: value["trialDays"]
                .as_u64()
                .and_then(|days| u32::try_from(days).ok())
                .unwrap_or(0),
            extra_usage: value["extraUsage"].as_bool().unwrap_or(false),
            org: text("org"),
            role: text("role"),
        })
    }
}
