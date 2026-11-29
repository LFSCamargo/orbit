use super::*;

#[test]
fn incomplete_api_responses_cannot_erase_a_saved_library() {
    for body in [
        r#"{}"#,
        r#"{"response":{}}"#,
        r#"{"response":{"game_count":61}}"#,
    ] {
        assert!(parse_owned_games(body).is_err());
    }
    assert!(parse_owned_games(r#"{"response":{"game_count":0}}"#)
        .unwrap()
        .is_empty());
}

#[test]
fn api_ownership_refresh_preserves_metadata_but_removes_unowned_games() {
    let mut gow = SteamCatalogEntry::from_app_id("1593500").unwrap();
    gow.description = Some("Saved description".into());
    gow.last_hydrated_at = Some("2026-11-15T00:00:00Z".into());
    let old = vec![gow.clone(), SteamCatalogEntry::from_app_id("570").unwrap()];
    let mut fetched = SteamCatalogEntry::from_app_id("1593500").unwrap();
    fetched.title = "God of War".into();
    let merged = merge_api_snapshot(&old, vec![fetched]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].title, "God of War");
    assert_eq!(merged[0].description, gow.description);
    assert_eq!(merged[0].last_hydrated_at, gow.last_hydrated_at);
}

#[test]
fn owned_games_keep_steam_titles_from_appinfo() {
    let games = parse_owned_games(
        r#"{"response":{"games":[{"appid":550,"name":"Left 4 Dead 2"},{"appid":0},{"name":"skip"},{"appid":730}]}}"#,
    )
    .unwrap();
    assert_eq!(games[0].app_id, "550");
    assert_eq!(games[0].title, "Left 4 Dead 2");
    assert_eq!(games[1].app_id, "730");
    assert_eq!(games[1].title, "Steam 730");
    assert!(games.iter().all(|game| game.description.is_none()));
}

#[test]
fn owned_games_keep_playtime_minutes_and_last_played() {
    let games = parse_owned_games(
        r#"{"response":{"games":[{"appid":883710,"name":"Resident Evil 2","playtime_forever":125,"rtime_last_played":1700000000},{"appid":730,"playtime_forever":0,"rtime_last_played":0}]}}"#,
    )
    .unwrap();
    assert_eq!(games[0].playtime_seconds, 7500);
    assert_eq!(
        games[0].last_played_at.as_deref(),
        Some("2023-11-14T22:13:20Z")
    );
    assert_eq!(games[1].playtime_seconds, 0);
    assert_eq!(games[1].last_played_at, None);
}

#[test]
fn stored_library_reads_legacy_ids_and_named_objects() {
    let parsed = parse_stored_library(Some(json!([
        "550",
        {"appId": "220", "title": "Half-Life 2", "description": "The right man in the wrong place."},
        {"appId": "nope", "title": "skip"}
    ])));
    assert_eq!(parsed[0].title, "Steam 550");
    assert_eq!(parsed[1].title, "Half-Life 2");
    assert_eq!(
        parsed[1].description.as_deref(),
        Some("The right man in the wrong place.")
    );
    assert_eq!(parsed.len(), 2);
}

#[test]
fn stored_library_keeps_playtime_from_owned_games() {
    let parsed = parse_stored_library(Some(json!([{
        "appId": "883710",
        "title": "Resident Evil 2",
        "playtimeSeconds": 7500,
        "lastPlayedAt": "2023-11-14T22:13:20Z"
    }])));
    assert_eq!(parsed[0].playtime_seconds, 7500);
    assert_eq!(
        parsed[0].last_played_at.as_deref(),
        Some("2023-11-14T22:13:20Z")
    );
}

#[test]
fn local_partial_or_empty_ids_never_erase_the_saved_library() {
    let saved = vec![SteamCatalogEntry {
        app_id: "1593500".into(),
        title: "God of War".into(),
        ..Default::default()
    }];
    assert_eq!(merge_owned_ids(&saved, &[]), saved);
    let merged = merge_owned_ids(&saved, &["570".into()]);
    assert!(merged
        .iter()
        .any(|game| game.app_id == "1593500" && game.title == "God of War"));
    assert!(merged.iter().any(|game| game.app_id == "570"));
}

#[test]
fn merge_keeps_saved_titles_when_local_ids_refresh() {
    let existing = vec![SteamCatalogEntry {
        app_id: "550".into(),
        title: "Left 4 Dead 2".into(),
        description: Some("Zombies.".into()),
        cover_url: Some("https://cdn.steamgriddb.com/grid/l4d2.png".into()),
        ..SteamCatalogEntry::default()
    }];
    let merged = merge_owned_ids(&existing, &["550".into(), "8850".into()]);
    assert_eq!(merged[0].title, "Left 4 Dead 2");
    assert_eq!(merged[0].description.as_deref(), Some("Zombies."));
    assert_eq!(
        merged[0].cover_url.as_deref(),
        Some("https://cdn.steamgriddb.com/grid/l4d2.png")
    );
    assert_eq!(merged[1].title, "Steam 8850");
}

#[test]
fn empty_web_library_keeps_local_tickets_and_saved_titles() {
    let existing = vec![SteamCatalogEntry {
        app_id: "1593500".into(),
        title: "God of War".into(),
        ..SteamCatalogEntry::default()
    }];
    let local = vec!["1593500".into(), "883710".into()];
    let kept = apply_owned_snapshot(&existing, &local, Some(&[]));
    assert!(kept
        .iter()
        .any(|game| game.app_id == "1593500" && game.title == "God of War"));
    assert!(kept.iter().any(|game| game.app_id == "883710"));
    let api = vec![SteamCatalogEntry {
        app_id: "883710".into(),
        title: "Resident Evil 2".into(),
        playtime_seconds: 120,
        ..SteamCatalogEntry::default()
    }];
    let merged = apply_owned_snapshot(&existing, &local, Some(&api));
    assert!(merged
        .iter()
        .any(|game| game.app_id == "883710" && game.title == "Resident Evil 2"));
    assert!(merged
        .iter()
        .any(|game| game.app_id == "1593500" && game.title == "God of War"));
}

#[test]
fn store_details_take_the_official_title_and_short_description() {
    let value = json!({
        "550": {
            "success": true,
            "data": {
                "name": "Left 4 Dead 2",
                "short_description": "Too short.",
                "about_the_game": "<p>Set in the zombie apocalypse, Left 4 Dead 2 (L4D2) is the highly anticipated sequel to the award-winning Left 4 Dead, the #1 co-op game of 2008.</p><br>You&rsquo;ll play as one of four new survivors."
            }
        }
    });
    let mut entry = SteamCatalogEntry::from_app_id("550").unwrap();
    assert!(apply_store_details(&mut entry, &value));
    assert_eq!(entry.title, "Left 4 Dead 2");
    assert_eq!(
        entry.description.as_deref(),
        Some("Set in the zombie apocalypse, Left 4 Dead 2 (L4D2) is the highly anticipated sequel to the award-winning Left 4 Dead, the #1 co-op game of 2008. You'll play as one of four new survivors.")
    );
    assert!(!apply_store_details(&mut entry, &value));
}

#[test]
fn store_details_keep_windows_requirements_and_protondb_tiers() {
    let value = json!({
        "550": {
            "success": true,
            "data": {
                "name": "Left 4 Dead 2",
                "short_description": "Zombie co-op.",
                "about_the_game": "<p>Set in the zombie apocalypse.</p>",
                "mac_requirements": [],
                "pc_requirements": {
                    "minimum": "<strong>Minimum:</strong><br><ul><li>OS: Windows 7</li></ul>",
                    "recommended": "<strong>Recommended:</strong><br>8 GB RAM"
                }
            }
        }
    });
    let mut entry = SteamCatalogEntry::from_app_id("550").unwrap();
    assert!(apply_store_details(&mut entry, &value));
    assert_eq!(
        entry.minimum_requirements.as_deref(),
        Some("Minimum: OS: Windows 7")
    );
    assert_eq!(
        entry.recommended_requirements.as_deref(),
        Some("Recommended: 8 GB RAM")
    );
    assert_eq!(
        parse_proton_tier(&json!({ "tier": "gold" })).as_deref(),
        Some("gold")
    );
    assert!(parse_proton_tier(&json!({ "tier": "unknown" })).is_none());
}

#[test]
fn importer_placeholders_count_as_thin_even_when_long() {
    let long = format!(
        "Imported from GameHub — {}",
        "/Users/me/GameHub/steamapps/common/a-really-long-game-folder".repeat(4)
    );
    assert!(is_thin_description(Some(&long)));
    assert!(is_thin_description(Some("Imported from GameHub.")));
    assert!(!is_thin_description(Some(
        "Set in the zombie apocalypse, Left 4 Dead 2 is the highly anticipated sequel to the award-winning Left 4 Dead."
    )));
}

#[test]
fn placeholder_catalog_needs_store_details() {
    let placeholders = vec![SteamCatalogEntry::from_app_id("883710").unwrap()];
    assert!(catalog_needs_hydrate(&placeholders));
    let mut named = SteamCatalogEntry::from_app_id("1593500").unwrap();
    named.title = "God of War".into();
    named.last_hydrated_at = Some(chrono::Utc::now().to_rfc3339());
    named.description = Some(
        "From Santa Monica Studio comes the reimagining of God of War, following Kratos and Atreus."
            .into(),
    );
    named.cover_url =
        Some("https://cdn.akamai.steamstatic.com/steam/apps/1593500/header.jpg".into());
    named.app_type = Some("game".into());
    assert!(!catalog_needs_hydrate(&[named]));
}

#[test]
fn hydrate_prefers_installed_then_favorites_and_covers_the_full_catalog() {
    let mut complete = SteamCatalogEntry {
        app_id: "730".into(),
        title: "Counter-Strike 2".into(),
        description: Some(
            "Counter-Strike 2 is a tactical team-based shooter with bomb defusal and hostage rescue modes."
                .into(),
        ),
        cover_url: Some("https://cdn.steamgriddb.com/grid/cs2.png".into()),
        last_hydrated_at: Some(chrono::Utc::now().to_rfc3339()),
        app_type: Some("game".into()),
        controller_support: Some("full".into()),
        ..SteamCatalogEntry::default()
    };
    let mut installed_thin = SteamCatalogEntry::from_app_id("570").unwrap();
    installed_thin.app_id = "570".into();
    let favorite = SteamCatalogEntry::from_app_id("550").unwrap();
    let rest: Vec<_> = (0..32)
        .map(|index| SteamCatalogEntry::from_app_id(&format!("{}", 10_000 + index)).unwrap())
        .collect();
    let mut entries = vec![complete.clone(), installed_thin, favorite];
    entries.extend(rest);
    complete.last_hydrated_at = Some(chrono::Utc::now().to_rfc3339());
    let installed = HashSet::from(["570".into(), "730".into()]);
    let favorites = HashSet::from(["550".into()]);
    let indices = hydrate_indices(&entries, &installed, &favorites, true, false);
    assert_eq!(indices[0], 1);
    assert_eq!(indices[1], 2);
    assert_eq!(indices.len(), 34);
    let forced = hydrate_indices(&entries, &installed, &favorites, true, true);
    assert_eq!(forced.len(), entries.len());
}

#[test]
fn original_steam_capsule_urls_use_the_app_id() {
    assert_eq!(
        cover_url("550"),
        "https://cdn.akamai.steamstatic.com/steam/apps/550/library_600x900_2x.jpg"
    );
    assert_eq!(
        hero_url("550"),
        "https://cdn.akamai.steamstatic.com/steam/apps/550/library_hero.jpg"
    );
    assert_eq!(
        logo_url("1593500"),
        "https://cdn.akamai.steamstatic.com/steam/apps/1593500/logo.png"
    );
}

#[test]
fn include_installed_adds_extra_library_ids_missing_from_owned_catalog() {
    let owned = SteamCatalogEntry {
        app_id: "730".into(),
        title: "Counter-Strike 2".into(),
        last_hydrated_at: Some(chrono::Utc::now().to_rfc3339()),
        description: Some(
            "Counter-Strike 2 is a tactical team-based shooter with bomb defusal and hostage rescue modes."
                .into(),
        ),
        ..SteamCatalogEntry::default()
    };
    let installed = HashSet::from(["730".into(), "447040".into()]);
    let entries = include_installed(vec![owned], &installed);
    assert!(entries.iter().any(|entry| entry.app_id == "447040"));
    assert!(catalog_needs_hydrate(&entries));
    assert_eq!(entries.len(), 2);
}

#[test]
fn store_details_record_the_steam_app_type() {
    let details = |kind: &str| json!({ "1": { "success": true, "data": { "name": "Driver Booster for Steam", "type": kind } } });
    let mut tool = SteamCatalogEntry::from_app_id("1").unwrap();
    assert!(apply_store_details(&mut tool, &details("Application")));
    assert_eq!(tool.app_type.as_deref(), Some("application"));
    assert!(!is_game(&tool, true));

    let mut game = SteamCatalogEntry::from_app_id("1").unwrap();
    apply_store_details(&mut game, &details("game"));
    assert!(is_game(&game, false));

    // Unclassified entries stay visible until the store says otherwise.
    assert!(is_game(
        &SteamCatalogEntry::from_app_id("2").unwrap(),
        false
    ));
    // Garbage types are ignored rather than stored.
    let mut odd = SteamCatalogEntry::from_app_id("1").unwrap();
    apply_store_details(&mut odd, &details("<script>"));
    assert_eq!(odd.app_type, None);
}

#[test]
fn missing_types_trigger_a_batched_lookup_not_per_app_refetches() {
    let mut entry = SteamCatalogEntry::from_app_id("7").unwrap();
    entry.title = "Steam".into();
    entry.description = Some("x".repeat(THIN_DESCRIPTION + 1));
    entry.last_hydrated_at = Some(chrono::Utc::now().to_rfc3339());
    entry.controller_support = Some("none".into());
    assert!(catalog_needs_hydrate(std::slice::from_ref(&entry)));
    assert!(!needs_metadata(&entry, false));

    let mut entries = vec![entry, SteamCatalogEntry::from_app_id("920490").unwrap()];
    let types = HashMap::from([
        ("7".to_string(), steam_app_types::UNLISTED.to_string()),
        ("920490".to_string(), "application".to_string()),
    ]);
    assert!(apply_app_types(&mut entries, &types));
    assert!(
        !apply_app_types(&mut entries, &types),
        "known types are kept"
    );
    assert!(!catalog_needs_hydrate(&entries[..1]));
    // Steam's own client has no store item and no play history.
    assert!(!is_game(&entries[0], false));
    assert!(!is_game(&entries[1], false));
}

#[test]
fn delisted_games_with_history_stay_visible() {
    let mut entry = SteamCatalogEntry::from_app_id("224060").unwrap();
    assert!(apply_store_details(
        &mut entry,
        &json!({ "224060": { "success": false } })
    ));
    assert_eq!(entry.app_type.as_deref(), Some(steam_app_types::UNLISTED));
    assert!(!is_game(&entry, false));
    assert!(is_game(&entry, true), "installed");
    entry.playtime_seconds = 60;
    assert!(is_game(&entry, false), "played");
}

#[test]
fn stored_and_refreshed_entries_keep_their_app_type() {
    let stored = parse_stored_library(Some(json!([
        { "appId": "1", "title": "Tool", "appType": "application" },
        { "appId": "2", "title": "Odd", "appType": "../../etc" }
    ])));
    assert_eq!(stored[0].app_type.as_deref(), Some("application"));
    assert_eq!(stored[1].app_type, None);
    let refreshed = merge_api_snapshot(&stored, vec![SteamCatalogEntry::from_app_id("1").unwrap()]);
    assert_eq!(refreshed[0].app_type.as_deref(), Some("application"));
}

#[test]
fn store_details_record_controller_support() {
    let mut entry = SteamCatalogEntry::from_app_id("1593500").unwrap();
    assert!(needs_metadata(&entry, false), "never asked yet");
    let value = json!({ "1593500": { "success": true, "data": {
        "name": "God of War", "controller_support": "full"
    }}});
    assert!(apply_store_details(&mut entry, &value));
    assert_eq!(entry.controller_support.as_deref(), Some("full"));
    let none = json!({ "type": "game" });
    assert_eq!(controller_support_of(&none), "none");
    assert_eq!(
        controller_support_of(&json!({ "controller_support": "partial" })),
        "partial"
    );
}

#[test]
fn local_catalog_entries_add_newly_bought_games_and_preserve_existing_playtime_and_copy() {
    let existing = vec![
        SteamCatalogEntry {
            app_id: "1593500".into(),
            title: "God of War".into(),
            description: Some("Saved store copy.".into()),
            cover_url: Some("https://cdn.steamgriddb.com/grid/gow.png".into()),
            playtime_seconds: 7200,
            last_played_at: Some("2026-11-20T12:00:00Z".into()),
            app_type: Some("game".into()),
            controller_support: Some("full".into()),
            ..SteamCatalogEntry::default()
        },
        SteamCatalogEntry::from_app_id("2322010").unwrap(),
    ];
    let local_entries = vec![
        SteamCatalogEntry {
            app_id: "1593500".into(),
            title: "God of War".into(),
            app_type: Some("game".into()),
            ..SteamCatalogEntry::default()
        },
        SteamCatalogEntry {
            app_id: "2322010".into(),
            title: "God of War Ragnarök".into(),
            app_type: Some("game".into()),
            ..SteamCatalogEntry::default()
        },
        SteamCatalogEntry {
            app_id: "1808500".into(),
            title: "ARC Raiders".into(),
            app_type: Some("game".into()),
            ..SteamCatalogEntry::default()
        },
    ];
    let merged = apply_owned_snapshot_with_local(&existing, &[], &local_entries, None);
    let gow = merged.iter().find(|e| e.app_id == "1593500").unwrap();
    assert_eq!(gow.playtime_seconds, 7200);
    assert_eq!(gow.last_played_at.as_deref(), Some("2026-11-20T12:00:00Z"));
    assert_eq!(gow.description.as_deref(), Some("Saved store copy."));
    assert_eq!(gow.controller_support.as_deref(), Some("full"));

    let ragnarok = merged.iter().find(|e| e.app_id == "2322010").unwrap();
    assert_eq!(ragnarok.title, "God of War Ragnarök");
    assert_eq!(ragnarok.app_type.as_deref(), Some("game"));

    let arc = merged.iter().find(|e| e.app_id == "1808500").unwrap();
    assert_eq!(arc.title, "ARC Raiders");
    assert_eq!(arc.app_type.as_deref(), Some("game"));
}

#[test]
fn store_details_record_a_mac_build_without_overriding_the_depot_list() {
    let mut entry = SteamCatalogEntry::from_app_id("1091500").unwrap();
    let value = json!({ "1091500": { "success": true, "data": {
        "name": "Cyberpunk 2077", "type": "game", "platforms": { "mac": true, "windows": true }
    }}});
    assert!(apply_store_details(&mut entry, &value));
    assert_eq!(entry.mac_build, Some(true));
    let mut known = SteamCatalogEntry {
        mac_build: Some(false),
        ..SteamCatalogEntry::from_app_id("1091500").unwrap()
    };
    apply_store_details(&mut known, &value);
    assert_eq!(known.mac_build, Some(false));
}

#[test]
fn a_local_scan_replaces_the_windows_size_with_the_mac_build_size() {
    let saved = vec![SteamCatalogEntry {
        title: "Cyberpunk 2077".into(),
        install_size_bytes: Some(70_000),
        ..SteamCatalogEntry::from_app_id("1091500").unwrap()
    }];
    let local = vec![SteamCatalogEntry {
        title: "Cyberpunk 2077".into(),
        install_size_bytes: Some(90_000),
        mac_build: Some(true),
        ..SteamCatalogEntry::from_app_id("1091500").unwrap()
    }];
    let merged = apply_owned_snapshot_with_local(&saved, &[], &local, None);
    assert_eq!(merged[0].install_size_bytes, Some(90_000));
    assert_eq!(merged[0].mac_build, Some(true));
    let refreshed = merge_api_snapshot(
        &merged,
        vec![SteamCatalogEntry::from_app_id("1091500").unwrap()],
    );
    assert_eq!(refreshed[0].mac_build, Some(true));
    assert_eq!(refreshed[0].install_size_bytes, Some(90_000));
}
