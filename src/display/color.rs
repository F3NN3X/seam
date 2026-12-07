//! The color profiles of a screen, as `color.list` reports them. Reading what Windows keeps is in
//! `wcs`; this is what is made of it.

use serde::{Deserialize, Serialize};

/// Whose association a profile is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Set for the signed-in account.
    User,
    /// Set for every account.
    System,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileView {
    /// The file's name in Windows' color folder.
    pub file: String,
    pub name: String,
    /// The profile Windows uses on the screen: the default of its list, SDR or HDR.
    pub default: bool,
    pub scope: Scope,
    /// Listed as the screen's HDR (advanced color) profile.
    pub hdr: bool,
}

/// `color.list`.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ColorList {
    /// The screen uses the account's own profiles, not the ones Windows picks for every account.
    pub per_user: bool,
    pub profiles: Vec<ProfileView>,
    pub hdr_capable: bool,
}

/// What Windows says a screen has, file names only, in its order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Raw {
    pub per_user: bool,
    pub user: Vec<String>,
    pub system: Vec<String>,
    pub user_default: Option<String>,
    pub system_default: Option<String>,
    pub hdr: Vec<String>,
    pub hdr_default: Option<String>,
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn has(list: &[String], file: &str) -> bool {
    list.iter().any(|f| same(f, file))
}

impl Raw {
    /// The profile Windows uses: the account's own when the screen uses them, else the one for
    /// every account.
    pub fn default_file(&self) -> Option<&String> {
        match self.per_user {
            true => self.user_default.as_ref().or(self.system_default.as_ref()),
            false => self.system_default.as_ref(),
        }
    }

    /// The profiles by file name, the account's before the ones for every account, a file in both
    /// shown once as the account's, and then the HDR ones in Windows' order. `name` gives a file's name.
    pub fn view(&self, name: impl Fn(&str) -> String) -> Vec<ProfileView> {
        let default = self.default_file();
        let mut out: Vec<ProfileView> = Vec::new();
        let mut sdr: Vec<(&String, Scope)> = self
            .user
            .iter()
            .map(|f| (f, Scope::User))
            .chain(self.system.iter().filter(|f| !has(&self.user, f)).map(|f| (f, Scope::System)))
            .collect();
        // Windows moves the default to the end of its list, so in its order the rows swap on every
        // change and the next profile's Make default lands under the pointer.
        sdr.sort_by_cached_key(|(file, scope)| (*scope == Scope::System, file.to_lowercase()));
        for (file, scope) in sdr {
            let default = default.is_some_and(|d| same(d, file));
            out.push(ProfileView { file: file.clone(), name: name(file), default, scope, hdr: false });
        }
        // Listed or not, the default is a profile the screen has.
        if let Some(file) = default.filter(|d| !out.iter().any(|p| same(&p.file, d))) {
            let scope = if self.per_user && self.user_default.is_some() { Scope::User } else { Scope::System };
            out.push(ProfileView { file: file.clone(), name: name(file), default: true, scope, hdr: false });
        }
        for file in &self.hdr {
            let default = self.hdr_default.as_ref().is_some_and(|d| same(d, file));
            out.push(ProfileView { file: file.clone(), name: name(file), default, scope: Scope::User, hdr: true });
        }
        out
    }

    /// Whether the screen has this file in any list.
    pub fn uses(&self, file: &str) -> bool {
        [&self.user, &self.system, &self.hdr].into_iter().any(|list| has(list, file))
            || [&self.user_default, &self.system_default, &self.hdr_default]
                .into_iter()
                .any(|d| d.as_ref().is_some_and(|d| same(d, file)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(f: &str) -> String {
        f.trim_end_matches(".icm").to_string()
    }

    fn raw() -> Raw {
        Raw {
            per_user: true,
            user: vec!["cal.icm".into()],
            system: vec!["sRGB.icm".into(), "CAL.icm".into()],
            user_default: Some("cal.icm".into()),
            system_default: Some("sRGB.icm".into()),
            ..Raw::default()
        }
    }

    #[test]
    fn the_account_s_profiles_come_first_and_a_file_in_both_scopes_shows_once() {
        let view = raw().view(names);
        let files: Vec<_> = view.iter().map(|p| (p.file.as_str(), p.scope, p.default)).collect();
        assert_eq!(files, [("cal.icm", Scope::User, true), ("sRGB.icm", Scope::System, false)]);
        assert_eq!(view[0].name, "cal");
    }

    #[test]
    fn the_rows_keep_their_order_whichever_profile_is_the_default() {
        let order = |user: [&str; 3]| {
            let r = Raw {
                user: user.map(String::from).to_vec(),
                user_default: Some(user[2].into()),
                system: Vec::new(),
                ..raw()
            };
            r.view(names).iter().map(|p| p.file.clone()).collect::<Vec<_>>()
        };
        let before = order(["sRGB.icm", "b.icm", "PG32.icm"]);
        assert_eq!(before, ["b.icm", "PG32.icm", "sRGB.icm"]);
        assert_eq!(order(["PG32.icm", "b.icm", "sRGB.icm"]), before);
    }

    #[test]
    fn a_screen_that_doesn_t_use_the_account_s_profiles_has_the_system_default() {
        let view = Raw { per_user: false, ..raw() }.view(names);
        let default: Vec<_> = view.iter().filter(|p| p.default).map(|p| p.file.as_str()).collect();
        assert_eq!(default, ["sRGB.icm"]);
    }

    #[test]
    fn with_no_default_of_its_own_the_account_falls_back_to_the_system_one() {
        let view = Raw { user_default: None, ..raw() }.view(names);
        assert_eq!(view.iter().find(|p| p.default).map(|p| p.file.as_str()), Some("sRGB.icm"));
    }

    #[test]
    fn a_default_that_is_in_no_list_is_still_shown() {
        let only = Raw { per_user: false, system_default: Some("Windows.icm".into()), ..Raw::default() };
        let view = only.view(names);
        assert_eq!((view.len(), view[0].default, view[0].scope), (1, true, Scope::System));
        assert!(Raw::default().view(names).is_empty());
    }

    #[test]
    fn hdr_profiles_follow_with_their_own_default() {
        let hdr = Raw { hdr: vec!["wide.icm".into(), "cal.icm".into()], hdr_default: Some("wide.icm".into()), ..raw() };
        let view = hdr.view(names);
        let tail: Vec<_> = view.iter().filter(|p| p.hdr).map(|p| (p.file.as_str(), p.default)).collect();
        assert_eq!(tail, [("wide.icm", true), ("cal.icm", false)]);
        // The SDR default stays the SDR one.
        assert_eq!(view.iter().filter(|p| p.default && !p.hdr).count(), 1);
    }

    #[test]
    fn a_screen_uses_a_file_that_is_listed_or_its_default() {
        let r = raw();
        assert!(r.uses("CAL.ICM") && r.uses("srgb.icm") && !r.uses("other.icm"));
        let only_default = Raw { hdr_default: Some("h.icm".into()), ..Raw::default() };
        assert!(only_default.uses("H.icm"));
    }
}
