//! Recognise Windows processes Orbit launched: the game versus Steam and
//! Wine's own services. Wine rewrites a process's `argv[0]` to its Windows
//! path, which `ps` and `KERN_PROCARGS2` report.

const HELPERS: [&str; 17] = [
    "steam.exe",
    "steamwebhelper.exe",
    "steamwebhelper-orbit-original.exe",
    "steamservice.exe",
    "steamerrorreporter.exe",
    "steam-session-helper.exe",
    "crs-handler.exe",
    "explorer.exe",
    "services.exe",
    "winedevice.exe",
    "plugplay.exe",
    "svchost.exe",
    "rpcss.exe",
    "lsass.exe",
    "tabtip.exe",
    "conhost.exe",
    "start.exe",
];

/// The `.exe` name of a Windows command line, lowercased.
pub fn exe_name(argv0: &str) -> Option<String> {
    let name = argv0
        .rsplit(['\\', '/'])
        .next()?
        .trim()
        .to_ascii_lowercase();
    name.ends_with(".exe").then_some(name)
}

/// A Windows process that is not Steam or a Wine service.
pub fn is_game_process(argv0: &str) -> bool {
    exe_name(argv0).is_some_and(|name| !HELPERS.contains(&name.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_and_wine_services_are_not_the_game() {
        assert!(is_game_process(
            "C:\\Program Files (x86)\\Steam\\steamapps\\common\\GodOfWar\\GoW.exe"
        ));
        for helper in [
            "C:\\Program Files (x86)\\Steam\\steam.exe",
            "C:\\Program Files (x86)\\Steam\\bin\\cef\\cef.win64\\steamwebhelper.exe",
            "C:\\windows\\system32\\explorer.exe",
            "C:\\windows\\system32\\winedevice.exe",
            "./exec\\crs-handler.exe",
            "C:\\WINDOWS\\SYSTEM32\\SERVICES.EXE",
        ] {
            assert!(!is_game_process(helper), "{helper}");
        }
        // Unix processes (wineserver, Orbit) are never picked.
        assert!(!is_game_process("/opt/wine/bin/wineserver"));
        assert_eq!(exe_name("C:\\a\\B.EXE").as_deref(), Some("b.exe"));
    }
}
