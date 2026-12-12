//! A Store package's `AppxManifest.xml`: which of its applications runs a given exe.

/// The value of attribute `name` in a start tag, in single or double quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(i) = tag[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let Some(after) = tag[from..].trim_start().strip_prefix('=') else { continue };
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        if tag[..at].ends_with(char::is_whitespace) {
            return after[1..].split_once(quote).map(|(value, _)| value);
        }
    }
    None
}

/// The `Id` of the `<Application>` whose `Executable` is `executable`, the path below the
/// package folder. Case and `\` against `/` don't matter.
pub fn application_id<'a>(manifest: &'a str, executable: &str) -> Option<&'a str> {
    let same = |a: &str| a.replace('/', "\\").eq_ignore_ascii_case(&executable.replace('/', "\\"));
    manifest.split("<Application").skip(1).find_map(|rest| {
        let tag = rest.split_once('>')?.0;
        tag.starts_with(char::is_whitespace).then_some(())?;
        attribute(tag, "Executable").filter(|e| same(e))?;
        attribute(tag, "Id")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
  <Identity Name="Elgato.WaveLink" Version="3.5.0.5259" />
  <Applications>
    <Application Id="App" Executable="Elgato.WaveLink.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="Wave Link" Id="not-this" />
    </Application>
    <Application EntryPoint='Windows.FullTrustApplication' Executable='sub/Helper.exe' Id='Helper'>
    </Application>
  </Applications>
</Package>"#;

    #[test]
    fn the_application_running_an_exe_is_found() {
        assert_eq!(application_id(MANIFEST, "Elgato.WaveLink.exe"), Some("App"));
        assert_eq!(application_id(MANIFEST, "elgato.wavelink.EXE"), Some("App"));
        assert_eq!(application_id(MANIFEST, r"sub\Helper.exe"), Some("Helper"));
        assert_eq!(application_id(MANIFEST, "sub/helper.exe"), Some("Helper"));
        assert_eq!(application_id(MANIFEST, "Other.exe"), None);
    }

    #[test]
    fn only_application_start_tags_count() {
        let manifest = r#"<Applications><Application Id="A" Executable="a.exe"/></Applications>"#;
        assert_eq!(application_id(manifest, "a.exe"), Some("A"));
        assert_eq!(application_id("<Applications Executable=\"a.exe\" Id=\"X\">", "a.exe"), None);
        assert_eq!(application_id("", "a.exe"), None);
        // A namespaced attribute isn't the one asked for.
        let namespaced = r#"<Application Id="B" uap10:Executable="b.exe" Executable="c.exe">"#;
        assert_eq!(application_id(namespaced, "b.exe"), None);
        assert_eq!(application_id(namespaced, "c.exe"), Some("B"));
    }
}
