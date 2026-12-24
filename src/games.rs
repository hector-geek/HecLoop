// Storefronts are not targets. Match complete image names, never window titles.
use crate::profiles::Binding;

const POE: &str = "Path of Exile";
const POE2: &str = "Path of Exile 2";
const SHARED: &str = "Path of Exile / 2";
const D2: &str = "Diablo II";

pub fn excluded(file: &str) -> bool {
    let s = file.to_ascii_lowercase();
    !s.ends_with(".exe")
        || s.matches(".exe").count() != 1
        || [
            "launcher",
            "setup",
            "install",
            "patch",
            "update",
            "bootstrap",
            "crash",
            "reporter",
            "packcheck",
            "unins",
            "helper",
            "repair",
            "editor",
            "downloader",
        ]
        .iter()
        .any(|part| s.contains(part))
        || matches!(
            s.as_str(),
            "battle.net.exe"
                | "battle.net beta.exe"
                | "agent.exe"
                | "steam.exe"
                | "xbox.exe"
                | "gamingservices.exe"
                | "galaxyclient.exe"
                | "gog galaxy.exe"
                | "explorer.exe"
        )
}

fn image(file: &str) -> Option<&'static str> {
    let known = |variants: &[&str]| variants.iter().any(|v| file.eq_ignore_ascii_case(v));
    Some(if known(&["Diablo.exe"]) {
        "Diablo"
    } else if known(&["Hellfire.exe"]) {
        "Hellfire"
    } else if known(&["devilutionx.exe", "devilution.exe"]) {
        "DevilutionX"
    } else if known(&["Belzebub.exe"]) {
        "Diablo: Belzebub"
    } else if known(&["Diablo II.exe"]) {
        D2
    } else if known(&["D2R.exe"]) {
        "Diablo II: Resurrected"
    } else if known(&["Diablo III.exe", "Diablo III64.exe"]) {
        "Diablo III"
    } else if known(&["Diablo IV.exe", "DiabloIV.exe"]) {
        "Diablo IV"
    } else if known(&["DiabloImmortal.exe", "Diablo Immortal.exe"]) {
        "Diablo Immortal"
    } else if known(&[
        "PathOfExile2.exe",
        "PathOfExile2Steam.exe",
        "PathOfExile2_x64.exe",
        "PathOfExile2_x64Steam.exe",
        "PathOfExile2EGS.exe",
        "PathOfExile2_x64EGS.exe",
        "PathOfExile2_KG.exe",
    ]) {
        POE2
    } else if known(&[
        "PathOfExile.exe",
        "PathOfExileSteam.exe",
        "PathOfExile_x64.exe",
        "PathOfExile_x64Steam.exe",
        "PathOfExileSteam_x64.exe",
        "PathOfExileEGS.exe",
        "PathOfExile_x64EGS.exe",
        "PathOfExileEGS_x64.exe",
        "PathOfExile_KG.exe",
        "PathOfExile_x64_KG.exe",
        "PathOfExile_KG_x64.exe",
        "PathOfExile_TW.exe",
        "PathOfExile_x64_TW.exe",
    ]) {
        SHARED
    } else {
        return None;
    })
}
pub fn is_poe(file: &str) -> bool {
    known(file).is_some_and(|title| accepts(&Binding::Poe, title))
}
pub fn accepts(binding: &Binding, name: &str) -> bool {
    let poe = matches!(name, POE | POE2 | SHARED);
    matches!(
        (binding, poe),
        (Binding::Poe, true) | (Binding::Diablo, false)
    )
}
pub fn known(path: &str) -> Option<&'static str> {
    let mut parts = path.rsplit(['\\', '/']);
    let title = image(parts.next()?)?;
    if title == SHARED {
        // Shared binaries: a directory is only a display hint.
        for dir in parts {
            if dir.eq_ignore_ascii_case(POE2) || dir.eq_ignore_ascii_case("PathOfExile2") {
                return Some(POE2);
            }
            if dir.eq_ignore_ascii_case(POE) || dir.eq_ignore_ascii_case("PathOfExile") {
                return Some(POE);
            }
        }
    }
    Some(title)
}
fn product(s: &str) -> Option<&'static str> {
    let v = s.replace(['®', '™'], "").to_ascii_lowercase();
    Some(match v.trim() {
        "diablo" => "Diablo",
        "diablo: hellfire" | "hellfire" => "Hellfire",
        "devilutionx" => "DevilutionX",
        "diablo: belzebub" => "Diablo: Belzebub",
        "diablo ii" | "diablo ii: lord of destruction" | "diablo ii lord of destruction" => D2,
        "diablo ii: resurrected" | "diablo ii resurrected" => "Diablo II: Resurrected",
        "diablo iii" | "diablo iii: reaper of souls" => "Diablo III",
        "diablo iv" => "Diablo IV",
        "diablo immortal" => "Diablo Immortal",
        "path of exile" => POE,
        "path of exile 2" => POE2,
        _ => return None,
    })
}
// A generic or renamed executable needs independent matching resource fields.
// Version resources are compatibility hints, not proof of publisher identity.
pub fn metadata(
    product_name: &str,
    original: &str,
    description: &str,
    company: &str,
) -> Option<&'static str> {
    let title = product(product_name)?;
    if (!original.is_empty() && excluded(original)) || excluded(&format!("{description}.exe")) {
        return None;
    }
    if let Some(old) = image(original) {
        return (old == title || (old == SHARED && matches!(title, POE | POE2))).then_some(title);
    }
    let classic = title == D2 && original.eq_ignore_ascii_case("game.exe");
    let publisher = company.trim().trim_end_matches('.').to_ascii_lowercase();
    let vendor = match title {
        POE | POE2 => matches!(
            publisher.as_str(),
            "grinding gear games" | "grinding gear games limited" | "grinding gear games ltd"
        ),
        _ => matches!(
            publisher.as_str(),
            "blizzard entertainment"
                | "blizzard entertainment, inc"
                | "blizzard entertainment inc"
                | "blizzard north"
        ),
    };
    ((classic && (vendor || product(description) == Some(D2)))
        || (vendor && product(description) == Some(title)))
    .then_some(title)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stores_ports_and_shared_images() {
        for file in [
            "PathOfExileEGS.exe",
            "PathOfExile_x64EGS.exe",
            "PathOfExile_KG.exe",
            "PATHOFEXILESTEAM.EXE",
        ] {
            assert_eq!(known(file), Some(SHARED));
            assert_eq!(known(&format!(r"C:\Path of Exile 2\{file}")), Some(POE2));
            assert_eq!(known(&format!(r"D:\Path of Exile\{file}")), Some(POE));
        }
        for file in [
            "DevilutionX.exe",
            "Belzebub.exe",
            "D2R.exe",
            "Hellfire.exe",
            "Diablo III64.exe",
            "Diablo IV.exe",
            "DiabloImmortal.exe",
        ] {
            assert!(accepts(&Binding::Diablo, known(file).unwrap()));
            assert!(!accepts(&Binding::Poe, known(file).unwrap()));
        }
        for file in [
            "Client.exe",
            "Game.exe",
            "Diablo IV Launcher.exe",
            "PathOfExileInstaller.exe",
            "PathOfExile.exe.bak",
            "EpicGamesLauncher.exe",
            "Updater.exe",
            "steam.exe",
            "Diablo III.exe.exe",
        ] {
            assert!(known(&format!(r"C:\Path of Exile 2\{file}")).is_none());
        }
    }
    #[test]
    fn generic_images_need_corroboration() {
        assert_eq!(
            metadata(
                "Diablo® II: Lord of Destruction",
                "Game.exe",
                "Diablo II",
                ""
            ),
            Some(D2)
        );
        assert_eq!(metadata("Diablo II", "Game.exe", "", ""), None);
        assert_eq!(metadata(POE2, "PathOfExileSteam.exe", "", ""), Some(POE2));
        assert_eq!(
            metadata(POE, "Client.exe", POE, "Grinding Gear Games"),
            Some(POE)
        );
        assert_eq!(
            metadata(
                "Diablo IV",
                "Diablo IV Launcher.exe",
                "Diablo IV",
                "Blizzard Entertainment"
            ),
            None
        );
        assert_eq!(
            metadata("Diablo IV", "Diablo IV.exe", "Diablo IV Updater", ""),
            None
        );
        assert_eq!(metadata("Diablo IV", "D2R.exe", "", ""), None);
        assert_eq!(
            metadata("Other", "Game.exe", "Diablo II", "Blizzard Entertainment"),
            None
        );
    }
}
