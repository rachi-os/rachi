//! What every Anthropic OAuth endpoint wants in a GET, kept in one place.

/// The headers of a GET to an OAuth endpoint, built from the access token.
pub(super) fn oauth_headers(access_token: &str) -> Vec<(String, String)> {
    let header = |name: &str, value: &str| (name.to_string(), value.to_string());
    vec![
        header("Authorization", &format!("Bearer {access_token}")),
        header("anthropic-beta", "oauth-2025-04-20"),
        header("Accept", "application/json"),
        header("User-Agent", "agentctl"),
    ]
}
