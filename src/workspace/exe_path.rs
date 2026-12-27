//! Telling an app's exe path apart from its version: self-updating apps move on every update.

/// A folder named for a version: `app-1.0.9271`, `jdk-21.0.2`, `node-v20.1.0` or a bare
/// `158.0.4370.61`. Its prefix with the separator (`app-`, empty when bare) and its numbers.
fn version_folder(segment: &str) -> Option<(&str, &str)> {
    fn numbers(s: &str) -> Option<&str> {
        Some(s.strip_prefix(['v', 'V']).unwrap_or(s)).filter(|v| dotted(v))
    }
    if let Some(version) = numbers(segment) {
        return Some(("", version));
    }
    segment
        .char_indices()
        .filter(|&(i, c)| i > 0 && matches!(c, '-' | '_'))
        .find_map(|(i, _)| numbers(&segment[i + 1..]).map(|version| (&segment[..=i], version)))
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

/// The path's segments, lowercase, with the version of a folder or Store package left out.
fn unversioned(path: &str) -> Vec<String> {
    let segments: Vec<&str> = path.split(['\\', '/']).collect();
    let mut out: Vec<String> = Vec::new();
    for (i, segment) in segments.iter().enumerate() {
        let lower = segment.to_lowercase();
        let after_windows_apps = out.last().is_some_and(|p| p == "windowsapps");
        let folder = i + 1 < segments.len();
        out.push(if after_windows_apps && let Some(family) = package_family(&lower) {
            family
        } else if folder
            && !after_windows_apps
            && let Some((prefix, _)) = version_folder(&lower)
        {
            format!("{prefix}*")
        } else {
            lower
        });
    }
    out
}

/// Whether two exe paths are the same app, whatever version folder each is in: a
/// folder named for a version (`app-1.0.9271`, `1.0.9271`) or a Store package folder.
/// Case doesn't matter, and any other folder has to match as it is.
pub fn same_exe(a: &str, b: &str) -> bool {
    unversioned(a) == unversioned(b)
}

/// Every version folder in a path, each split into what's above it, its name, and what's
/// below it (`Discord.exe`). The file name is never one, nor a Store package folder.
pub fn version_splits(path: &str) -> Vec<(&str, &str, &str)> {
    let mut found = Vec::new();
    let (mut start, mut previous) = (0, "");
    for segment in path.split_inclusive(['\\', '/']) {
        let name = segment.trim_end_matches(['\\', '/']);
        let end = start + segment.len();
        if end > start + name.len() && !previous.eq_ignore_ascii_case("windowsapps") && version_folder(name).is_some() {
            found.push((&path[..start], name, &path[end..]));
        }
        (start, previous) = (end, name);
    }
    found
}

/// The first version folder in a path, split as `version_splits` does.
pub fn split_version(path: &str) -> Option<(&str, &str, &str)> {
    version_splits(path).into_iter().next()
}

/// Whether two version folder names are the same series: the same prefix, as `app-` in
/// both `app-1.0.9` and `app-1.0.10`.
pub fn same_series(a: &str, b: &str) -> bool {
    matches!((version_folder(a), version_folder(b)), (Some((x, _)), Some((y, _))) if x.eq_ignore_ascii_case(y))
}

/// The newest of the version folders among `names` that `has_exe` accepts, by number
/// and not by letters, so 1.0.10 comes after 1.0.9.
pub fn newest_version<'a>(names: &[&'a str], has_exe: impl Fn(&str) -> bool) -> Option<&'a str> {
    let number = |name: &str| -> Vec<u64> {
        let version = version_folder(name).map_or("", |(_, v)| v);
        version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
    };
    names.iter().copied().filter(|n| version_folder(n).is_some() && has_exe(n)).max_by_key(|n| number(n))
}

/// A Store app's path inside `WindowsApps` as its package family (`Name_PublisherId`) and
/// the path below its package folder.
pub fn windows_apps_split(path: &str) -> Option<(String, &str)> {
    let (mut start, mut previous) = (0, "");
    for segment in path.split_inclusive(['\\', '/']) {
        let name = segment.trim_end_matches(['\\', '/']);
        let end = start + segment.len();
        if previous.eq_ignore_ascii_case("windowsapps") && end > start + name.len() {
            let family = package_family(name)?;
            return Some((family, &path[end..])).filter(|(_, tail)| !tail.is_empty());
        }
        (start, previous) = (end, name);
    }
    None
}

/// The program to start for a window that belongs to a helper: Steam's windows are its web
/// helper's, in a folder under the one with `steam.exe`. `None` for any other program.
pub fn main_exe(exe: &str) -> Option<String> {
    let lower = exe.to_ascii_lowercase();
    let at = lower.find(r"\bin\cef\").filter(|_| lower.ends_with(r"\steamwebhelper.exe"))?;
    Some(format!(r"{}\steam.exe", &exe[..at]))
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

    #[test]
    fn any_version_folder_shape_is_the_same_app() {
        let webview =
            |v: &str| format!(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\{v}\msedgewebview2.exe");
        assert!(same_exe(&webview("158.0.4370.61"), &webview("159.0.1.2")));
        let cloudflared = |v: &str| format!(r"C:\Users\u\.t3\tools\cloudflared\{v}\win32-x64\cloudflared.exe");
        assert!(same_exe(&cloudflared("2026.10.4"), &cloudflared("2026.11.0")));
        assert!(same_exe(r"C:\NodeJS\20.20.2\node.exe", r"C:\NodeJS\22.1.0\node.exe"));
        assert!(same_exe(r"C:\Java\jdk-21.0.2\bin\java.exe", r"C:\Java\jdk-21.0.3\bin\java.exe"));
        assert!(same_exe(r"C:\Tools\node-v20.1.0\node.exe", r"C:\Tools\node-v22.0.0\node.exe"));
        assert!(same_exe(r"C:\Tools\v1.0\x.exe", r"C:\Tools\v1.1\x.exe"));
        assert!(same_exe(r"C:\Toolbox\ch-0\233.11799.241\bin\idea64.exe", r"C:\Toolbox\ch-0\241.1.2\bin\idea64.exe"));
        assert!(!same_exe(r"C:\Java\jdk-21.0.2\java.exe", r"C:\Java\node-21.0.2\java.exe"));
        assert!(!same_exe(r"C:\Tools\2022\x.exe", r"C:\Tools\2023\x.exe"));
        assert!(!same_exe(
            &webview("158.0.4370.61"),
            r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\158.0.4370.61\other.exe"
        ));
        // The file itself is never a version folder.
        assert!(!same_exe(r"C:\Tools\1.0", r"C:\Tools\1.1"));
    }

    #[test]
    fn every_version_folder_of_a_path_is_found() {
        let path = r"C:\Toolbox\ch-0\233.11799.241\bin\idea64.exe";
        assert_eq!(split_version(path), Some((r"C:\Toolbox\ch-0\", "233.11799.241", r"bin\idea64.exe")));
        let two = r"C:\Tools\jdk-21.0.2\1.4.5\x.exe";
        let found: Vec<&str> = version_splits(two).iter().map(|s| s.1).collect();
        assert_eq!(found, ["jdk-21.0.2", "1.4.5"]);
        assert_eq!(split_version(r"C:\Tools\node-v20.1.0\node.exe").map(|s| s.1), Some("node-v20.1.0"));
        // A Store package folder is not a version folder.
        assert!(version_splits(r"C:\Program Files\WindowsApps\1.0.0.0\x.exe").is_empty());
    }

    #[test]
    fn the_newest_sibling_has_the_same_prefix_and_goes_by_number() {
        assert!(same_series("jdk-21.0.2", "JDK-22.0.1"));
        assert!(!same_series("jdk-21.0.2", "node-21.0.2"));
        assert!(!same_series("jdk-21.0.2", "21.0.2"));
        assert!(same_series("20.1.0", "v20.2.0"));
        let names = ["node-v20.1.0", "node-v20.10.0", "node-v20.9.0", "jdk-99.0.0"];
        let like: Vec<&str> = names.iter().copied().filter(|n| same_series(n, "node-v1.0")).collect();
        assert_eq!(newest_version(&like, |_| true), Some("node-v20.10.0"));
        assert_eq!(newest_version(&["1.9", "v1.10", "1.2"], |_| true), Some("v1.10"));
    }

    #[test]
    fn a_windows_apps_path_splits_into_family_and_tail() {
        assert_eq!(
            windows_apps_split(WAVE),
            Some(("Elgato.WaveLink_g54w8ztgkx496".to_string(), "Elgato.WaveLink.exe"))
        );
        let deep = r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.20.1_x64__8wekyb3d8bbwe\a\wt.exe";
        assert_eq!(
            windows_apps_split(deep),
            Some(("Microsoft.WindowsTerminal_8wekyb3d8bbwe".to_string(), r"a\wt.exe"))
        );
        assert_eq!(windows_apps_split(DISCORD), None);
        assert_eq!(windows_apps_split(r"C:\Program Files\WindowsApps\Other\x.exe"), None);
        assert_eq!(windows_apps_split(r"C:\Program Files\WindowsApps\A_1.0_x64__p"), None);
    }

    #[test]
    fn steams_helper_starts_steam() {
        let helper = r"C:\Program Files (x86)\Steam\bin\cef\cef.win64\steamwebhelper.exe";
        assert_eq!(main_exe(helper).as_deref(), Some(r"C:\Program Files (x86)\Steam\steam.exe"));
        assert_eq!(main_exe(r"C:\Steam\steam.exe"), None);
        assert_eq!(main_exe(r"C:\Steam\steamwebhelper.exe"), None);
        assert_eq!(main_exe(r"C:\App\bin\cef\app.exe"), None);
    }
}
