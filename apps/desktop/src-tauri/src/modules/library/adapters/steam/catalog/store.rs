//! Steam Store and ProtonDB details for one catalog entry.
use super::*;

/// `full` / `partial` from the store; anything else (absent) is `none`.
pub fn controller_support_of(data: &Value) -> String {
    match data.get("controller_support").and_then(Value::as_str) {
        Some("full") => "full".into(),
        Some("partial") => "partial".into(),
        _ => "none".into(),
    }
}

pub fn apply_store_details(entry: &mut SteamCatalogEntry, value: &Value) -> bool {
    let Some(payload) = parse_store_payload(&entry.app_id, value) else {
        let delisted = value
            .get(&entry.app_id)
            .and_then(|item| item.get("success"))
            .and_then(Value::as_bool)
            == Some(false);
        if delisted && (entry.app_type.is_none() || entry.controller_support.is_none()) {
            entry
                .app_type
                .get_or_insert_with(|| steam_app_types::UNLISTED.into());
            entry
                .controller_support
                .get_or_insert_with(|| "none".into());
            return true;
        }
        return false;
    };
    let mut changed = apply_details(entry, Some(payload.title), payload.description);
    changed |= apply_requirements(entry, payload.minimum, payload.recommended);
    if payload.app_type.is_some() && payload.app_type != entry.app_type {
        entry.app_type = payload.app_type;
        changed = true;
    }
    if entry.controller_support.as_deref() != Some(payload.controller_support.as_str()) {
        entry.controller_support = Some(payload.controller_support);
        changed = true;
    }
    // The local depot list is more exact than the store flag; fill only gaps.
    if entry.mac_build.is_none() && payload.mac_build.is_some() {
        entry.mac_build = payload.mac_build;
        changed = true;
    }
    changed
}

pub fn parse_store_details(app_id: &str, value: &Value) -> Option<(String, Option<String>)> {
    parse_store_payload(app_id, value).map(|payload| (payload.title, payload.description))
}

pub(super) fn parse_store_payload(app_id: &str, value: &Value) -> Option<StorePayload> {
    let entry = value.get(app_id)?;
    if entry.get("success").and_then(Value::as_bool) != Some(true) {
        return None;
    }
    let data = entry.get("data")?;
    let title = clean_title(app_id, data.get("name").and_then(Value::as_str)?)?;
    let description = [
        "about_the_game",
        "detailed_description",
        "short_description",
    ]
    .iter()
    .find_map(|field| {
        data.get(*field)
            .and_then(Value::as_str)
            .and_then(clean_html_description)
    });
    let (minimum, recommended) = parse_requirements(data);
    Some(StorePayload {
        title,
        description,
        minimum,
        recommended,
        app_type: data
            .get("type")
            .and_then(Value::as_str)
            .and_then(steam_app_types::clean),
        controller_support: controller_support_of(data),
        mac_build: data
            .get("platforms")
            .and_then(|platforms| platforms.get("mac"))
            .and_then(Value::as_bool),
    })
}

pub(super) fn parse_requirements(data: &Value) -> (Option<String>, Option<String>) {
    let mac = requirement_pair(data.get("mac_requirements"));
    if mac.0.is_some() || mac.1.is_some() {
        return mac;
    }
    requirement_pair(data.get("pc_requirements"))
}

pub(super) fn requirement_pair(value: Option<&Value>) -> (Option<String>, Option<String>) {
    let Some(object) = value.filter(|value| value.is_object()) else {
        return (None, None);
    };
    (
        object
            .get("minimum")
            .and_then(Value::as_str)
            .and_then(clean_html_description),
        object
            .get("recommended")
            .and_then(Value::as_str)
            .and_then(clean_html_description),
    )
}

pub(super) fn apply_requirements(
    entry: &mut SteamCatalogEntry,
    minimum: Option<String>,
    recommended: Option<String>,
) -> bool {
    let mut changed = false;
    if entry.minimum_requirements.is_none() {
        if let Some(text) = minimum {
            entry.minimum_requirements = Some(text);
            changed = true;
        }
    }
    if entry.recommended_requirements.is_none() {
        if let Some(text) = recommended {
            entry.recommended_requirements = Some(text);
            changed = true;
        }
    }
    changed
}

pub(super) fn apply_proton_tier(entry: &mut SteamCatalogEntry, tier: String) -> bool {
    if entry.proton_tier.as_deref() == Some(tier.as_str()) {
        return false;
    }
    entry.proton_tier = Some(tier);
    true
}

pub fn parse_proton_tier(value: &Value) -> Option<String> {
    let tier = value
        .get("tier")
        .and_then(Value::as_str)?
        .to_ascii_lowercase();
    matches!(
        tier.as_str(),
        "platinum" | "gold" | "silver" | "bronze" | "borked" | "pending"
    )
    .then_some(tier)
}

pub async fn fetch_store_catalog(app_id: &str) -> Result<Value, String> {
    if !valid_app_id(app_id) {
        return Err("Invalid Steam app ID".into());
    }
    crate::utils::http::orbit_client()?
        .get(STORE_DETAILS)
        .query(&[("appids", app_id), ("l", "english")])
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|err| err.without_url().to_string())?
        .error_for_status()
        .map_err(|err| err.without_url().to_string())?
        .json()
        .await
        .map_err(|err| err.to_string())
}

pub(super) async fn fetch_proton_tier(app_id: &str) -> Result<String, String> {
    if !valid_app_id(app_id) {
        return Err("Invalid Steam app ID".into());
    }
    let value: Value = crate::utils::http::orbit_client()?
        .get(format!("{PROTONDB_SUMMARIES}/{app_id}.json"))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .map_err(|err| err.without_url().to_string())?
        .error_for_status()
        .map_err(|err| err.without_url().to_string())?
        .json()
        .await
        .map_err(|err| err.to_string())?;
    parse_proton_tier(&value).ok_or_else(|| "ProtonDB has no summary".into())
}

pub(super) fn apply_details(
    entry: &mut SteamCatalogEntry,
    title: Option<String>,
    description: Option<String>,
) -> bool {
    let mut changed = false;
    if let Some(title) = title {
        if is_placeholder_title(&entry.title, &entry.app_id) && title != entry.title {
            entry.title = title;
            changed = true;
        }
    }
    if let Some(description) = description {
        let incoming = description.chars().count();
        let current = entry
            .description
            .as_deref()
            .map(|text| text.trim().chars().count())
            .unwrap_or(0);
        if is_thin_description(entry.description.as_deref()) && incoming > current {
            entry.description = Some(description);
            changed = true;
        }
    }
    changed
}

pub(super) fn apply_cover(entry: &mut SteamCatalogEntry, url: String) -> bool {
    if !steamgrid::sgdb_cdn_url(&url) || entry.cover_url.as_deref() == Some(url.as_str()) {
        return false;
    }
    if has_square_cover(entry) {
        return false;
    }
    entry.cover_url = Some(url);
    true
}
