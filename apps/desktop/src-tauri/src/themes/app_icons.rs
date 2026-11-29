//! The app icons Settings → General offers for the Dock and Finder.
//!
//! Every build offers Classic (the original Orbit icon, the default) plus ten
//! more. Production builds use the production art (Classic is
//! `icons/icon.png`); dev builds use the "DEV MODE" art (Classic is
//! `icons/app-icons/dev/classic.png`), so a dev Orbit never looks like the
//! installed one. Each pack lives in `icons/app-icons/<pack>/<id>.png`; only
//! the running build's pack is embedded (about 2 MB).
use serde::Serialize;

/// One app icon a build offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct AppIcon {
    pub id: &'static str,
    pub name: &'static str,
}

const CLASSIC: AppIcon = AppIcon {
    id: "classic",
    name: "Classic",
};

/// Both packs carry these icons, in this order.
const PACK: [AppIcon; 10] = [
    AppIcon {
        id: "obsidian",
        name: "Obsidian",
    },
    AppIcon {
        id: "prism",
        name: "Prism",
    },
    AppIcon {
        id: "pixel",
        name: "Pixel",
    },
    AppIcon {
        id: "glass",
        name: "Glass",
    },
    AppIcon {
        id: "hazard",
        name: "Hazard",
    },
    AppIcon {
        id: "synthwave",
        name: "Synthwave",
    },
    AppIcon {
        id: "boulevard",
        name: "Boulevard",
    },
    AppIcon {
        id: "crimson",
        name: "Crimson",
    },
    AppIcon {
        id: "relic",
        name: "Relic",
    },
    AppIcon {
        id: "overworld",
        name: "Overworld",
    },
];

/// The icons Orbit offers, in picker order.
pub fn catalog() -> Vec<AppIcon> {
    std::iter::once(CLASSIC).chain(PACK).collect()
}

/// The icon every bundle already carries (`tauri.conf.json`, or
/// `tauri.dev.conf.json` for dev builds): choosing it needs no custom icon.
pub const DEFAULT_ID: &str = CLASSIC.id;

/// The offered icon with this id. Ids come from the webview, so this is the
/// whitelist every choice goes through.
pub fn find(id: &str) -> Option<AppIcon> {
    catalog().into_iter().find(|icon| icon.id == id)
}

/// A stored choice, or Classic when it is unset or Orbit no longer offers it.
pub fn resolve(stored: Option<&str>) -> AppIcon {
    stored
        .and_then(find)
        .or_else(|| find(DEFAULT_ID))
        .expect("the default app icon is in the catalog")
}

macro_rules! embed_pack {
    ($pack:literal) => {
        fn pack_png(id: &str) -> Option<&'static [u8]> {
            macro_rules! icon {
                ($id:literal) => {
                    include_bytes!(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/icons/app-icons/",
                        $pack,
                        "/",
                        $id,
                        ".png"
                    ))
                    .as_slice()
                };
            }
            Some(match id {
                "obsidian" => icon!("obsidian"),
                "prism" => icon!("prism"),
                "pixel" => icon!("pixel"),
                "glass" => icon!("glass"),
                "hazard" => icon!("hazard"),
                "synthwave" => icon!("synthwave"),
                "boulevard" => icon!("boulevard"),
                "crimson" => icon!("crimson"),
                "relic" => icon!("relic"),
                "overworld" => icon!("overworld"),
                _ => return None,
            })
        }
    };
}

#[cfg(orbit_dev_mode)]
embed_pack!("dev");
#[cfg(not(orbit_dev_mode))]
embed_pack!("production");

#[cfg(orbit_dev_mode)]
fn classic_png() -> &'static [u8] {
    include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/icons/app-icons/dev/classic.png"
    ))
}
#[cfg(not(orbit_dev_mode))]
fn classic_png() -> &'static [u8] {
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/icons/icon.png"))
}

/// The PNG of an icon the running build offers.
pub fn png(id: &str) -> Option<&'static [u8]> {
    if id == CLASSIC.id {
        return Some(classic_png());
    }
    pack_png(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";

    #[test]
    fn every_build_offers_the_original_icon_first() {
        let icons = catalog();
        assert_eq!(icons.len(), 11);
        assert_eq!(icons[0].id, "classic");
    }

    #[test]
    fn every_build_defaults_to_classic() {
        assert_eq!(resolve(None).id, "classic");
        assert_eq!(find(DEFAULT_ID), Some(CLASSIC));
    }

    #[test]
    fn unknown_or_unoffered_choices_fall_back_to_the_default() {
        assert_eq!(resolve(Some("crimson")).id, "crimson");
        assert_eq!(resolve(Some("gone")).id, "classic");
        assert_eq!(resolve(Some("../../etc/passwd")).id, "classic");
        assert!(find("").is_none());
        assert!(find("Crimson").is_none());
    }

    #[test]
    fn the_running_build_embeds_every_icon_it_offers() {
        for icon in catalog() {
            let bytes = png(icon.id).unwrap_or_else(|| panic!("{} is not embedded", icon.id));
            assert!(bytes.starts_with(PNG_MAGIC), "{} is not a PNG", icon.id);
        }
        assert!(png("missing").is_none());
    }

    #[test]
    fn both_packs_ship_every_icon_on_disk() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/app-icons");
        for pack in ["production", "dev"] {
            for icon in PACK {
                let path = root.join(pack).join(format!("{}.png", icon.id));
                let bytes = std::fs::read(&path).unwrap_or_else(|_| panic!("{path:?} is missing"));
                assert!(bytes.starts_with(PNG_MAGIC), "{path:?} is not a PNG");
            }
        }
        let dev_classic =
            std::fs::read(root.join("dev/classic.png")).expect("the dev Classic icon");
        assert!(dev_classic.starts_with(PNG_MAGIC));
    }
}
