//! The icons the window draws: the kit's default set, plus the few from its catalog that Seam uses.
//! The whole catalog is some 1,800 SVGs, which would all ship in the exe.

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

// An icon missing from here and from the default set draws blank, which the test below catches.
icon_assets!(
    Extra,
    [AppWindow, CircleQuestionMark, GripVertical, Keyboard, Layers, LayoutGrid, Monitor, SlidersHorizontal, X]
);

pub struct Glyphs;

impl AssetSource for Glyphs {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        // First, because the default set answers a path it doesn't have with an error.
        match Extra.load(path)? {
            Some(bytes) => Ok(Some(bytes)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = Assets.list(path)?;
        paths.extend(Extra.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::Glyphs;
    use gpui_kit::AssetSource as _;
    use gpui_kit::assets::IconName;
    use std::collections::BTreeSet;
    use std::path::Path;

    /// The name of every `IconName::…` in the source under `dir`.
    fn icons_used(dir: &Path, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                icons_used(&path, found);
            } else if path.file_name().is_some_and(|n| n != "glyphs.rs") {
                let source = std::fs::read_to_string(&path).unwrap();
                found.extend(
                    source
                        .split("IconName::")
                        .skip(1)
                        .map(|rest| rest.chars().take_while(char::is_ascii_alphanumeric).collect::<String>()),
                );
            }
        }
    }

    #[test]
    fn every_icon_drawn_is_in_the_exe() {
        let mut used = BTreeSet::new();
        icons_used(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut used);
        assert!(used.contains("Monitor"), "found no icons: {used:?}");
        for name in used {
            let icon = IconName::ALL.iter().find(|icon| format!("{icon:?}") == name);
            let icon = icon.unwrap_or_else(|| panic!("the catalog has no icon {name}"));
            let loaded = Glyphs.load(&icon.path());
            assert!(matches!(loaded, Ok(Some(_))), "IconName::{name} would draw blank");
        }
    }
}
