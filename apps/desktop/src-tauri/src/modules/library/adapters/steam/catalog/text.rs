//! Catalog titles and descriptions: placeholders and HTML cleanup.
use super::*;

pub fn placeholder_title(app_id: &str) -> String {
    format!("Steam {app_id}")
}

pub fn is_placeholder_title(title: &str, app_id: &str) -> bool {
    let trimmed = title.trim();
    trimmed.is_empty() || trimmed == placeholder_title(app_id)
}

/// Owned Steam apps that belong in the game library (see `steam_app_types`).
pub fn is_game(entry: &SteamCatalogEntry, installed: bool) -> bool {
    steam_app_types::is_playable(
        entry.app_type.as_deref(),
        installed || entry.playtime_seconds > 0,
    )
}

pub fn is_thin_description(description: Option<&str>) -> bool {
    crate::modules::metadata::helpers::merge::is_placeholder_description(description)
        || description
            .map(|text| text.trim().chars().count() < THIN_DESCRIPTION)
            .unwrap_or(true)
}

pub(super) fn clean_title(app_id: &str, title: &str) -> Option<String> {
    let trimmed: String = title.trim().chars().take(TITLE_LIMIT).collect();
    if trimmed.is_empty() || is_placeholder_title(&trimmed, app_id) {
        None
    } else {
        Some(trimmed)
    }
}

pub(super) fn clean_html_description(text: &str) -> Option<String> {
    let stripped = strip_html(text);
    let trimmed: String = stripped.trim().chars().take(DESCRIPTION_LIMIT).collect();
    (!trimmed.is_empty()).then_some(trimmed)
}

pub(super) fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    let mut tag = String::new();
    for character in input.chars() {
        if character == '<' {
            in_tag = true;
            tag.clear();
            continue;
        }
        if character == '>' && in_tag {
            in_tag = false;
            let name = tag
                .trim()
                .trim_start_matches('/')
                .split(|c: char| c.is_ascii_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "br" | "p" | "li" | "div" | "h1" | "h2" | "h3"
            ) {
                out.push(' ');
            }
            continue;
        }
        if in_tag {
            if tag.len() < 32 {
                tag.push(character);
            }
            continue;
        }
        out.push(character);
    }
    collapse_whitespace(&decode_entities(&out))
}

pub(super) fn decode_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&rsquo;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

pub(super) fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pending_space = false;
    for character in input.chars() {
        if character.is_whitespace() {
            pending_space = true;
            continue;
        }
        if pending_space && !out.is_empty() {
            out.push(' ');
        }
        pending_space = false;
        out.push(character);
    }
    out
}
