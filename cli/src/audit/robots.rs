//! robots.txt, read the way RFC 9309 says a crawler reads it.

/// A crawler whose access the audit reports.
pub struct Bot {
    /// The product token robots.txt names it by.
    pub token: &'static str,
    pub who: &'static str,
    pub role: Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    /// A search engine's index.
    Search,
    /// An AI assistant's search or its fetch for a user's question: what makes
    /// the site show up, and get cited, in an answer.
    AiSearch,
    /// Collects pages to train models. Blocking it doesn't hide the site from
    /// answers, so it's reported but never a gap.
    AiTraining,
}

pub const BOTS: &[Bot] = &[
    Bot {
        token: "Googlebot",
        who: "Google Search",
        role: Role::Search,
    },
    Bot {
        token: "Bingbot",
        who: "Bing, and the assistants that search with it",
        role: Role::Search,
    },
    Bot {
        token: "OAI-SearchBot",
        who: "ChatGPT search",
        role: Role::AiSearch,
    },
    Bot {
        token: "ChatGPT-User",
        who: "ChatGPT fetching a page for a user",
        role: Role::AiSearch,
    },
    Bot {
        token: "PerplexityBot",
        who: "Perplexity search",
        role: Role::AiSearch,
    },
    Bot {
        token: "Perplexity-User",
        who: "Perplexity fetching a page for a user",
        role: Role::AiSearch,
    },
    Bot {
        token: "Claude-SearchBot",
        who: "Claude search",
        role: Role::AiSearch,
    },
    Bot {
        token: "Claude-User",
        who: "Claude fetching a page for a user",
        role: Role::AiSearch,
    },
    Bot {
        token: "Applebot",
        who: "Siri and Spotlight",
        role: Role::AiSearch,
    },
    Bot {
        token: "GPTBot",
        who: "OpenAI training",
        role: Role::AiTraining,
    },
    Bot {
        token: "ClaudeBot",
        who: "Anthropic training",
        role: Role::AiTraining,
    },
    Bot {
        token: "Google-Extended",
        who: "Gemini training",
        role: Role::AiTraining,
    },
    Bot {
        token: "Applebot-Extended",
        who: "Apple training",
        role: Role::AiTraining,
    },
    Bot {
        token: "CCBot",
        who: "Common Crawl",
        role: Role::AiTraining,
    },
];

#[derive(Debug, Default)]
pub struct Robots {
    groups: Vec<Group>,
    /// Addresses on `Sitemap:` lines.
    pub sitemaps: Vec<String>,
}

#[derive(Debug, Default)]
struct Group {
    agents: Vec<String>,
    rules: Vec<Rule>,
}

#[derive(Debug)]
struct Rule {
    allow: bool,
    pattern: String,
}

impl Robots {
    pub fn parse(text: &str) -> Self {
        let mut robots = Robots::default();
        // A group is one or more user-agent lines, then its rules.
        let mut open: Option<Group> = None;
        let mut in_agents = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "user-agent" => {
                    if !in_agents {
                        robots.groups.extend(open.take());
                        open = Some(Group::default());
                    }
                    in_agents = true;
                    if let Some(g) = open.as_mut() {
                        g.agents.push(value.to_ascii_lowercase());
                    }
                }
                k @ ("allow" | "disallow") => {
                    in_agents = false;
                    // An empty pattern matches nothing.
                    if let (Some(g), false) = (open.as_mut(), value.is_empty()) {
                        g.rules.push(Rule {
                            allow: k == "allow",
                            pattern: value.to_owned(),
                        });
                    }
                }
                "sitemap" => robots.sitemaps.push(value.to_owned()),
                _ => in_agents = false,
            }
        }
        robots.groups.extend(open);
        robots
    }

    /// Whether the crawler named `token` may fetch `path` (with its query).
    pub fn allows(&self, token: &str, path: &str) -> bool {
        let token = token.to_ascii_lowercase();
        let mut groups: Vec<&Group> = self
            .groups
            .iter()
            .filter(|g| g.agents.contains(&token))
            .collect();
        if groups.is_empty() {
            groups = self
                .groups
                .iter()
                .filter(|g| g.agents.iter().any(|a| a == "*"))
                .collect();
        }
        // The longest matching pattern wins; allow wins a tie.
        let mut best: Option<(usize, bool)> = None;
        for rule in groups.iter().flat_map(|g| &g.rules) {
            if matches(&rule.pattern, path) {
                let len = rule.pattern.len();
                best = match best {
                    Some((l, a)) if l > len || (l == len && a) => Some((l, a)),
                    _ => Some((len, rule.allow)),
                };
            }
        }
        best.is_none_or(|(_, allow)| allow)
    }
}

/// A robots.txt path pattern: a prefix, where `*` is any run of characters and
/// a final `$` anchors the end.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let parts: Vec<String> = pattern.split('*').map(regex::escape).collect();
    let re = format!("^{}{}", parts.join(".*"), if anchored { "$" } else { "" });
    regex::Regex::new(&re).is_ok_and(|re| re.is_match(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_group_falls_back_to_star() {
        let r = Robots::parse("User-agent: *\nDisallow: /private\n");
        assert!(r.allows("Googlebot", "/"));
        assert!(!r.allows("Googlebot", "/private/x"));
    }

    #[test]
    fn a_named_group_replaces_star() {
        let r = Robots::parse("User-agent: *\nDisallow: /\n\nUser-agent: googlebot\nAllow: /\n");
        assert!(r.allows("Googlebot", "/"));
        assert!(!r.allows("OAI-SearchBot", "/"));
    }

    #[test]
    fn consecutive_agents_share_one_group() {
        let r = Robots::parse(
            "User-agent: GPTBot\nUser-agent: ClaudeBot\nDisallow: /\n\nUser-agent: *\nAllow: /\n",
        );
        assert!(!r.allows("GPTBot", "/"));
        assert!(!r.allows("ClaudeBot", "/ask"));
        assert!(r.allows("Claude-SearchBot", "/"));
    }

    #[test]
    fn longest_match_wins_and_allow_wins_a_tie() {
        let r =
            Robots::parse("User-agent: *\nDisallow: /a\nAllow: /a/b\nDisallow: /c\nAllow: /c\n");
        assert!(!r.allows("x", "/a/c"));
        assert!(r.allows("x", "/a/b/c"));
        assert!(r.allows("x", "/c"));
    }

    #[test]
    fn wildcards_and_end_anchors() {
        assert!(matches("/*.pdf$", "/files/a.pdf"));
        assert!(!matches("/*.pdf$", "/files/a.pdf?x"));
        assert!(matches("/*?", "/a?b=1"));
        assert!(matches("/", "/anything"));
        assert!(matches("/$", "/"));
        assert!(!matches("/$", "/a"));
        assert!(!matches("/a*b", "/a"));
    }

    #[test]
    fn empty_disallow_allows_everything() {
        let r = Robots::parse("User-agent: *\nDisallow:\n");
        assert!(r.allows("Googlebot", "/"));
    }

    #[test]
    fn reads_sitemaps_and_ignores_comments() {
        let r = Robots::parse(
            "# hello\nUser-agent: * # all\nDisallow: /x # not this\nSitemap: https://a.test/sitemap.xml\n",
        );
        assert_eq!(r.sitemaps, vec!["https://a.test/sitemap.xml"]);
        assert!(!r.allows("Googlebot", "/x"));
    }
}
