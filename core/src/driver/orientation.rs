//! damn.json's `"orientation"`: how a phone app or a game may be held
//! (`"landscape"`, `"portrait"` or `"any"`), in the words of each platform.

use crate::epm::manifest::Orientation;
use crate::error;
use std::path::Path;

/// The orientation the project of `file` asks for. None: it says nothing.
pub fn of(file: &Path) -> Option<Orientation> {
    let dir = file.canonicalize().ok()?.parent()?.to_path_buf();
    crate::epm::manifest::manifest_or_note(&crate::epm::manifest::find_project_root(&dir)?)?.orientation
}

const UPRIGHT: &str = "UIInterfaceOrientationPortrait";
const UPSIDE_DOWN: &str = "UIInterfaceOrientationPortraitUpsideDown";
const LEFT: &str = "UIInterfaceOrientationLandscapeLeft";
const RIGHT: &str = "UIInterfaceOrientationLandscapeRight";

/// iOS's names for the ways an iPhone (or `ipad`) may be held.
pub fn ios(o: Orientation, ipad: bool) -> Vec<&'static str> {
    match (o, ipad) {
        (Orientation::Landscape, _) => vec![LEFT, RIGHT],
        (Orientation::Portrait, false) => vec![UPRIGHT],
        (Orientation::Portrait, true) => vec![UPRIGHT, UPSIDE_DOWN],
        (Orientation::Any, false) => vec![UPRIGHT, LEFT, RIGHT],
        (Orientation::Any, true) => vec![UPRIGHT, UPSIDE_DOWN, LEFT, RIGHT],
    }
}

/// Info.plist's entries for it: (key, value). An iPad app that leaves a way
/// out has to fill the screen, or the App Store turns it down.
pub fn plist(o: Orientation) -> Vec<(&'static str, String)> {
    let list = |ipad| format!("<array>{}</array>", ios(o, ipad).iter().map(|n| format!("<string>{}</string>", n)).collect::<String>());
    let mut out = vec![("UISupportedInterfaceOrientations", list(false)), ("UISupportedInterfaceOrientations~ipad", list(true))];
    if o != Orientation::Any {
        out.push(("UIRequiresFullScreen", "<true/>".to_string()));
    }
    out
}

/// Android's `android:screenOrientation`: landscape on either side.
pub fn android(o: Orientation) -> Option<&'static str> {
    match o {
        Orientation::Landscape => Some("sensorLandscape"),
        Orientation::Portrait => Some("portrait"),
        Orientation::Any => None,
    }
}

/// An Info.plist (Flutter's) with `o`'s entries in place of its own.
fn in_plist(text: &str, o: Orientation) -> String {
    let mut out = text.to_string();
    for key in ["UISupportedInterfaceOrientations", "UISupportedInterfaceOrientations~ipad", "UIRequiresFullScreen"] {
        let Some(at) = out.find(&format!("<key>{}</key>", key)) else { continue };
        let value = &out[at..];
        let ends = if key == "UIRequiresFullScreen" { ["<true/>", "<false/>"] } else { ["</array>", "<array/>"] };
        let Some(end) = ends.iter().filter_map(|e| value.find(e).map(|i| i + e.len())).min() else { continue };
        let from = out[..at].rfind('\n').map_or(at, |i| i + 1);
        let to = at + end + usize::from(out[at + end..].starts_with('\n'));
        out.replace_range(from..to, "");
    }
    let entries: String = plist(o).iter().map(|(k, v)| format!("\t<key>{}</key>\n\t{}\n", k, v)).collect();
    out.replacen("<dict>\n", &format!("<dict>\n{}", entries), 1)
}

/// An AndroidManifest.xml (Flutter's) whose activity follows `o`. A `game`
/// is marked as one: a tablet lets other apps turn, whatever they ask for.
fn in_android(text: &str, o: Orientation, game: bool) -> String {
    const NAME: &str = "android:screenOrientation=\"";
    let mut out = text.to_string();
    if let Some(at) = out.find(NAME) {
        if let Some(end) = out[at + NAME.len()..].find('"') {
            let from = out[..at].trim_end().len();
            out.replace_range(from..at + NAME.len() + end + 1, "");
        }
    }
    const GAME: &str = "\n        android:appCategory=\"game\"";
    out = out.replacen(GAME, "", 1);
    if game && o != Orientation::Any {
        out = out.replacen("<application", &format!("<application{}", GAME), 1);
    }
    match android(o) {
        Some(v) => out.replacen("<activity", &format!("<activity\n            {}{}\"", NAME, v), 1),
        None => out,
    }
}

/// The Flutter project in `dir`, following `o`.
pub fn flutter(dir: &Path, o: Orientation, game: bool) -> error::Result<()> {
    change(&dir.join("ios/Runner/Info.plist"), |t| Ok(in_plist(t, o)))?;
    change(&dir.join("android/app/src/main/AndroidManifest.xml"), |t| Ok(in_android(t, o, game)))
}

/// The installed web app's manifest in the site `dir`, following `o`.
pub fn web(dir: &Path, o: Orientation) -> error::Result<()> {
    change(&dir.join("manifest.webmanifest"), |t| {
        let bad = |why: String| error::CompileError::new(format!("manifest.webmanifest can't take damn.json's orientation: {}", why));
        let mut v: serde_json::Value = serde_json::from_str(t).map_err(|e| bad(e.to_string()))?;
        let all = v.as_object_mut().ok_or_else(|| bad("it isn't a JSON object".to_string()))?;
        all.insert("orientation".to_string(), serde_json::json!(o));
        Ok(serde_json::to_string_pretty(&v).unwrap_or_default() + "\n")
    })
}

/// The file at `path` changed by `f`, written only when it's different. (One
/// that isn't there, such as a platform the project leaves out, is no error.)
fn change(path: &Path, f: impl Fn(&str) -> error::Result<String>) -> error::Result<()> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    let new = f(&text)?;
    if new != text {
        std::fs::write(path, new).map_err(|e| error::CompileError::new(format!("couldn't write {}: {}", path.display(), e)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLIST: &str = "<plist>\n<dict>\n\t<key>CFBundleName</key>\n\t<string>app</string>\n\t<key>UISupportedInterfaceOrientations</key>\n\t<array>\n\t\t<string>UIInterfaceOrientationPortrait</string>\n\t</array>\n\t<key>UISupportedInterfaceOrientations~ipad</key>\n\t<array>\n\t\t<string>UIInterfaceOrientationPortrait</string>\n\t</array>\n\t<key>Last</key>\n\t<true/>\n</dict>\n</plist>\n";

    #[test]
    fn a_plist_takes_an_orientation_and_gives_it_back() {
        let land = in_plist(PLIST, Orientation::Landscape);
        assert!(land.contains(LEFT) && land.contains(RIGHT) && !land.contains(UPRIGHT) && land.contains("UIRequiresFullScreen"), "{}", land);
        assert_eq!(land.matches("<key>UISupportedInterfaceOrientations").count(), 2);
        assert!(land.contains("<key>CFBundleName</key>\n\t<string>app</string>\n\t<key>Last</key>\n\t<true/>\n"), "{}", land);
        assert_eq!(in_plist(&land, Orientation::Landscape), land);
        let any = in_plist(&land, Orientation::Any);
        assert!(any.contains(UPRIGHT) && any.contains(LEFT) && !any.contains("UIRequiresFullScreen"), "{}", any);
    }

    #[test]
    fn an_android_manifest_takes_an_orientation_and_gives_it_back() {
        let plain = "<manifest>\n    <application>\n        <activity\n            android:name=\".MainActivity\"\n            android:configChanges=\"orientation|screenSize\">\n";
        let land = in_android(plain, Orientation::Landscape, true);
        assert!(land.contains("android:appCategory=\"game\""));
        assert_eq!(land.matches("android:screenOrientation=\"sensorLandscape\"").count(), 1, "{}", land);
        assert_eq!(in_android(&land, Orientation::Landscape, true), land);
        assert!(in_android(&land, Orientation::Portrait, false).contains("android:screenOrientation=\"portrait\""));
        assert_eq!(in_android(&land, Orientation::Any, true), plain);
    }
}
