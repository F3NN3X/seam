//! Telling an app's exe path apart from its version: self-updating apps move on every update.

/// `app-1.0.9271`, the folder a Squirrel app installs each version in: its version.
fn squirrel_version(segment: &str) -> Option<&str> {
    let version = segment.get(..4).filter(|p| p.eq_ignore_ascii_case("app-")).map(|_| &segment[4..])?;
    dotted(version).then_some(version)
}

/// A version of two or more numbers with dots between them, as `1.0.9271`.
fn dotted(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// A Store package folder, `Name_Version_Arch__PublisherId`, as its family: `Name_PublisherId`.
fn package_family(segment: &str) -> Option<String> {
    let fields: Vec<&str> = segment.split('_').collect();
    match fields.as_slice() {
        [name, version, _, .., publisher] if dotted(version) && !name.is_empty() && !publisher.is_empty() => {
            Some(format!("{name}_{publisher}"))
        }
        _ => None,
    }
}

/// The path's segments, lowercase, with the version of a Squirrel folder or Store package left out.
fn unversioned(path: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for segment in path.split(['\\', '/']) {
        let lower = segment.to_lowercase();
        let after_windows_apps = out.last().is_some_and(|p| p == "windowsapps");
        out.push(match (squirrel_version(&lower), after_windows_apps.then(|| package_family(&lower)).flatten()) {
            (Some(_), _) => "app-*".to_string(),
            (None, Some(family)) => family,
            (None, None) => lower,
        });
    }
    out
}

/// Whether two exe paths are the same app, whatever version folder each is in: a
/// Squirrel `app-<version>` folder or a Store package folder. Case doesn't matter, and
/// any other folder has to match as it is.
pub fn same_exe(a: &str, b: &str) -> bool {
    unversioned(a) == unversioned(b)
}

/// A path split around its Squirrel version folder: what's above it, the folder's
/// name, and what's below it (`Discord.exe`).
pub fn split_version(path: &str) -> Option<(&str, &str, &str)> {
    let mut start = 0;
    for segment in path.split_inclusive(['\\', '/']) {
        let name = segment.trim_end_matches(['\\', '/']);
        let end = start + segment.len();
        if squirrel_version(name).is_some() && end > start + name.len() {
            return Some((&path[..start], name, &path[end..]));
        }
        start = end;
    }
    None
}

/// The newest of the `app-<version>` folders among `names` that `has_exe` accepts, by
/// number and not by letters, so 1.0.10 comes after 1.0.9.
pub fn newest_version<'a>(names: &[&'a str], has_exe: impl Fn(&str) -> bool) -> Option<&'a str> {
    let number = |name: &str| -> Vec<u64> {
        squirrel_version(name).unwrap_or_default().split('.').map(|n| n.parse().unwrap_or(0)).collect()
    };
    names.iter().copied().filter(|n| squirrel_version(n).is_some() && has_exe(n)).max_by_key(|n| number(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISCORD: &str = r"C:\Users\u\AppData\Local\Discord\app-1.0.9271\Discord.exe";
    const WAVE: &str =
        r"C:\Program Files\WindowsApps\Elgato.WaveLink_3.5.0.4892_x64__g54w8ztgkx496\Elgato.WaveLink.exe";

    #[test]
    fn squirrel_versions_are_the_same_app() {
        assert!(same_exe(DISCORD, r"C:\Users\u\AppData\Local\Discord\app-1.0.9273\Discord.exe"));
        assert!(!same_exe(DISCORD, r"C:\Users\u\AppData\Local\Slack\app-1.0.9271\Discord.exe"));
        assert!(!same_exe(DISCORD, r"C:\Users\u\AppData\Local\Discord\app-1.0.9271\Update.exe"));
    }

    #[test]
    fn store_package_versions_are_the_same_app() {
        let new = WAVE.replace("3.5.0.4892", "3.5.0.5259");
        assert!(same_exe(WAVE, &new));
        let resource = WAVE.replace("x64__g", "x64_en-us_g");
        assert!(same_exe(WAVE, &resource));
        assert!(!same_exe(WAVE, &WAVE.replace("g54w8ztgkx496", "other")));
        assert!(!same_exe(WAVE, &WAVE.replace("Elgato.WaveLink_", "Elgato.Other_")));
    }

    #[test]
    fn other_paths_match_exactly_but_for_case() {
        assert!(same_exe(r"C:\Tools\x.exe", r"c:\tools\X.EXE"));
        assert!(!same_exe(r"C:\Tools\v2\x.exe", r"C:\Tools\v3\x.exe"));
        assert!(!same_exe(r"C:\Tools\app-x\x.exe", r"C:\Tools\app-y\x.exe"));
        assert!(!same_exe(r"C:\Games\app-1\Game.exe", r"C:\Games\app-2\Game.exe"));
        // A package-shaped folder elsewhere than under WindowsApps is a plain folder.
        assert!(!same_exe(r"C:\A_1.0_x64__p\x.exe", r"C:\A_2.0_x64__p\x.exe"));
    }

    #[test]
    fn a_path_splits_around_its_version_folder() {
        assert_eq!(split_version(DISCORD), Some((r"C:\Users\u\AppData\Local\Discord\", "app-1.0.9271", "Discord.exe")));
        assert_eq!(split_version(WAVE), None);
        assert_eq!(split_version(r"C:\Tools\app-1.0"), None);
    }

    #[test]
    fn the_newest_version_wins_by_number() {
        let names = ["app-1.0.9", "app-1.0.10", "app-1.0.2", "packages", "app-x"];
        assert_eq!(newest_version(&names, |_| true), Some("app-1.0.10"));
        assert_eq!(newest_version(&names, |n| n != "app-1.0.10"), Some("app-1.0.9"));
        assert_eq!(newest_version(&names, |_| false), None);
        assert_eq!(newest_version(&["packages"], |_| true), None);
    }
}
