//! Data-driven aliases that extend the leftover matcher.
//!
//! Heuristics alone fail on the common cases: "Microsoft Visual Studio Code"
//! installs into `Microsoft VS Code`, "Google Chrome" keeps data under
//! `Google\Chrome`, and vendors often list a product under a completely
//! different registry key. The embedded JSON file maps the product names we
//! know about to those aliases, folders and vendor registry roots.
//!
//! Every hint is additive: it can only cause a *candidate* to be considered.
//! The safety layer still refuses protected paths, and publisher-shared keys
//! are still skipped when another app from the same publisher is installed.

use crate::core::models::AppEntry;
use once_cell::sync::Lazy;
use serde::Deserialize;

#[derive(Deserialize)]
struct RuleSet {
    #[serde(default)]
    products: Vec<ProductRule>,
    #[serde(default)]
    publishers: Vec<PublisherRule>,
}

#[derive(Deserialize)]
struct ProductRule {
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    folders: Vec<String>,
    #[serde(default)]
    vendors: Vec<String>,
}

#[derive(Deserialize)]
struct PublisherRule {
    name: String,
    #[serde(default)]
    aliases: Vec<String>,
}

static RULES: Lazy<RuleSet> = Lazy::new(|| {
    serde_json::from_str(include_str!("../../data/leftover-rules.json")).unwrap_or_else(|error| {
        tracing::error!(%error, "leftover-rules.json is invalid; using no aliases");
        RuleSet {
            products: Vec::new(),
            publishers: Vec::new(),
        }
    })
});

#[derive(Default, Clone, Debug)]
pub struct AppRule {
    pub aliases: Vec<String>,
    pub folders: Vec<String>,
    pub vendors: Vec<String>,
}

/// Lowercase, collapse punctuation and whitespace.
pub fn normalize_name(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut last_space = true;
    for ch in value.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim().to_string()
}

/// Remove a trailing version ("python 3.12.1" → "python").
fn without_version(name: &str) -> &str {
    let mut end = name.len();
    for (index, ch) in name.char_indices().rev() {
        if ch.is_ascii_digit() || ch == '.' {
            end = index;
        } else if ch == ' ' {
            break;
        }
    }
    name[..end].trim_end_matches([' ', '.'])
}

fn lookup_key(name: &str, publisher: Option<&str>) -> Option<&'static ProductRule> {
    let normalized = normalize_name(name);
    if normalized.is_empty() {
        return None;
    }
    let mut candidates = vec![normalized.clone()];
    let stripped = without_version(&normalized).to_string();
    if stripped != normalized && !stripped.is_empty() {
        candidates.push(stripped);
    }
    // "Microsoft Visual Studio Code" with publisher Microsoft should also try
    // the product name without the leading vendor word.
    if let Some(publisher) = publisher {
        let publisher_key = normalize_name(publisher);
        for prefix in publisher_key.split(' ').filter(|part| part.len() >= 4) {
            let prefix_with_space = format!("{prefix} ");
            for candidate in candidates.clone() {
                if let Some(rest) = candidate.strip_prefix(&prefix_with_space)
                    && !rest.is_empty()
                {
                    candidates.push(rest.to_string());
                }
            }
        }
    }

    let mut best: Option<&'static ProductRule> = None;
    let mut best_len = 0;
    for rule in &RULES.products {
        let key = normalize_name(&rule.name);
        if key.is_empty() {
            continue;
        }
        let hit = candidates.iter().any(|candidate| {
            candidate == &key
                || candidate.starts_with(&format!("{key} "))
                || candidate.ends_with(&format!(" {key}"))
        });
        if hit && key.len() > best_len {
            best = Some(rule);
            best_len = key.len();
        }
    }
    best
}

/// Aliases, known folders and vendor roots for an application.
pub fn for_app(app: &AppEntry) -> AppRule {
    let Some(rule) = lookup_key(&app.name, app.publisher.as_deref()) else {
        return AppRule::default();
    };
    let mut aliases = rule.aliases.clone();
    aliases.push(rule.name.clone());
    AppRule {
        aliases: dedupe(aliases),
        folders: dedupe(rule.folders.clone()),
        vendors: dedupe(rule.vendors.clone()),
    }
}

/// Publisher aliases such as "google llc" → "google".
pub fn publisher_aliases(publisher: &str) -> Vec<String> {
    let normalized = normalize_name(publisher);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut result = Vec::new();
    for rule in &RULES.publishers {
        let hit = std::iter::once(&rule.name)
            .chain(rule.aliases.iter())
            .any(|candidate| {
                let candidate = normalize_name(candidate);
                candidate == normalized
                    || normalized.starts_with(&format!("{candidate} "))
                    || candidate.starts_with(&format!("{normalized} "))
            });
        if hit {
            result.push(rule.name.clone());
            result.extend(rule.aliases.iter().cloned());
        }
    }
    dedupe(result)
}

fn dedupe(values: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let value = value.trim().to_ascii_lowercase();
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, publisher: Option<&str>) -> AppEntry {
        AppEntry {
            id: format!("test:{name}"),
            name: name.into(),
            publisher: publisher.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn chrome_gets_folder_and_registry_hints() {
        let rule = for_app(&app("Google Chrome", Some("Google LLC")));
        assert!(rule.aliases.contains(&"chrome".to_string()));
        assert!(rule.folders.iter().any(|f| f == "google\\chrome"));
        assert!(rule.vendors.iter().any(|v| v == "google"));
    }

    #[test]
    fn version_suffixes_do_not_hide_the_product() {
        let rule = for_app(&app("Python 3.12.1", Some("Python Software Foundation")));
        assert!(rule.aliases.contains(&"python".to_string()));
        assert!(rule.folders.iter().any(|f| f == "python"));
    }

    #[test]
    fn publisher_prefix_is_stripped_before_matching() {
        let rule = for_app(&app(
            "Microsoft Visual Studio Code",
            Some("Microsoft Corporation"),
        ));
        assert!(rule.aliases.contains(&"vscode".to_string()));
        assert!(rule.folders.iter().any(|f| f == "microsoft vs code"));
    }

    #[test]
    fn unknown_products_get_no_hints() {
        let rule = for_app(&app("Totally Custom Tool", None));
        assert!(rule.aliases.is_empty());
        assert!(rule.folders.is_empty());
    }

    #[test]
    fn publisher_aliases_normalize_legal_suffixes() {
        let aliases = publisher_aliases("Google LLC");
        assert!(aliases.contains(&"google".to_string()));
        assert!(!aliases.is_empty());
        assert!(publisher_aliases("Unknown Vendor").is_empty());
    }
}
