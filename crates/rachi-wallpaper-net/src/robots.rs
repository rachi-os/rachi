//! A minimal `robots.txt` reader: `User-agent`, `Allow` and `Disallow` as path prefixes, the longest
//! matching rule wins and `Allow` wins a tie. Our own group beats `*`. No wildcards, no `Crawl-delay`
//! (the throttle has its own intervals).

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    allow: bool,
    prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Robots {
    rules: Vec<Rule>,
}

#[derive(Default)]
struct Group {
    agents: Vec<String>,
    rules: Vec<Rule>,
}

impl Robots {
    pub fn allow_all() -> Self {
        Self::default()
    }

    /// The rules that apply to `agent_token` (the product name, e.g. `rachi-wallpapers`).
    pub fn parse(text: &str, agent_token: &str) -> Self {
        let token = agent_token.to_lowercase();
        let mut groups: Vec<Group> = Vec::new();
        let mut collecting_agents = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((field, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match field.trim().to_lowercase().as_str() {
                "user-agent" => {
                    if !collecting_agents {
                        groups.push(Group::default());
                    }
                    collecting_agents = true;
                    if let Some(group) = groups.last_mut() {
                        group.agents.push(value.to_lowercase());
                    }
                }
                field @ ("allow" | "disallow") => {
                    collecting_agents = false;
                    if let Some(group) = groups.last_mut()
                        && !value.is_empty()
                    {
                        group.rules.push(Rule {
                            allow: field == "allow",
                            prefix: value.to_owned(),
                        });
                    }
                }
                _ => collecting_agents = false,
            }
        }
        let ours = groups.iter().find(|group| group.agents.contains(&token));
        let any = groups
            .iter()
            .find(|group| group.agents.iter().any(|agent| agent == "*"));
        Self {
            rules: ours
                .or(any)
                .map_or_else(Vec::new, |group| group.rules.clone()),
        }
    }

    /// `path_and_query` is what follows the host, e.g. `/a/b?c=1`.
    pub fn allows(&self, path_and_query: &str) -> bool {
        let path = if path_and_query.is_empty() {
            "/"
        } else {
            path_and_query
        };
        let best = self
            .rules
            .iter()
            .filter(|rule| path.starts_with(&rule.prefix))
            .max_by_key(|rule| (rule.prefix.len(), rule.allow));
        best.is_none_or(|rule| rule.allow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "rachi-wallpapers";

    #[test]
    fn disallow_blocks_the_prefix_only() {
        let robots = Robots::parse("User-agent: *\nDisallow: /private\n", TOKEN);
        assert!(!robots.allows("/private/a.jpg"));
        assert!(robots.allows("/public/a.jpg"));
    }

    #[test]
    fn longest_rule_wins_and_allow_wins_a_tie() {
        let robots = Robots::parse(
            "User-agent: *\nDisallow: /a\nAllow: /a/open\nDisallow: /same\nAllow: /same\n",
            TOKEN,
        );
        assert!(robots.allows("/a/open/x"));
        assert!(!robots.allows("/a/closed"));
        assert!(robots.allows("/same"));
    }

    #[test]
    fn our_group_beats_the_star_group() {
        let text = "User-agent: *\nDisallow: /\n\nUser-agent: Rachi-Wallpapers\nDisallow: /nope\n";
        let robots = Robots::parse(text, TOKEN);
        assert!(robots.allows("/fine"));
        assert!(!robots.allows("/nope"));
    }

    #[test]
    fn empty_disallow_comments_and_no_groups_allow_everything() {
        assert!(Robots::parse("User-agent: *\nDisallow:\n", TOKEN).allows("/x"));
        assert!(Robots::parse("# only a comment\n", TOKEN).allows("/x"));
        assert!(Robots::allow_all().allows(""));
        let text = "User-agent: other\nDisallow: /\n";
        assert!(Robots::parse(text, TOKEN).allows("/x"));
    }

    #[test]
    fn several_agents_share_one_group() {
        let robots = Robots::parse(
            "User-agent: a\nUser-agent: rachi-wallpapers\nDisallow: /x\n",
            TOKEN,
        );
        assert!(!robots.allows("/x/1"));
    }
}
