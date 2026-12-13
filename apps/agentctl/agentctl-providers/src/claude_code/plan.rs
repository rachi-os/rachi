//! The plan label from what the login files say; no network.

/// `Max 20x`, `Max 5x`, `Pro`, `Team`... from whichever field says the most.
/// A `max_<n>x` tier wins; then the organisation type; then the subscription
/// type with a capital first letter.
pub fn plan_label(tier: &str, org_type: &str, subscription: &str) -> String {
    for value in [tier, org_type, subscription] {
        if let Some(multiplier) = max_multiplier(value) {
            return format!("Max {multiplier}x");
        }
    }
    if let Some(named) = organisation_plan(&org_type.to_lowercase()) {
        return named.to_string();
    }
    let text = subscription.trim();
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn organisation_plan(org_type: &str) -> Option<&'static str> {
    match org_type {
        "claude_free" => Some("Free"),
        "claude_pro" => Some("Pro"),
        "claude_max" => Some("Max"),
        "claude_team" => Some("Team"),
        "claude_enterprise" => Some("Enterprise"),
        _ => None,
    }
}

/// The `<n>` of the first `max[_-]?<n>x` in `text`, case-insensitive.
fn max_multiplier(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    lower.match_indices("max").find_map(|(start, _)| {
        let rest = &lower[start + 3..];
        let rest = rest.strip_prefix(['_', '-']).unwrap_or(rest);
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let after = &rest[digits.len()..];
        (!digits.is_empty() && after.starts_with('x')).then_some(digits)
    })
}
