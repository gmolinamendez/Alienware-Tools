//! Changes to the profile list. Each one goes through `Profiles::new`, so a
//! change the file could not hold is refused.

use alien_core::{Profile, ProfileError, Profiles};

/// Changes one profile, found by name.
pub fn update(
    profiles: &Profiles,
    name: &str,
    change: impl FnOnce(&mut Profile),
) -> Result<Profiles, ProfileError> {
    let mut list = profiles.list().to_vec();
    if let Some(profile) = list.iter_mut().find(|profile| profile.name == name) {
        change(profile);
    }
    Profiles::new(list, profiles.default_name().to_string())
}

/// Adds a copy of `name` after the last profile and returns its name.
pub fn add_copy(profiles: &Profiles, name: &str) -> Result<(Profiles, String), ProfileError> {
    let mut list = profiles.list().to_vec();
    let taken = |candidate: &str| list.iter().any(|profile| profile.name == candidate);
    let mut number = 2;
    let mut copy_name = format!("{name} copy");
    while taken(&copy_name) {
        copy_name = format!("{name} copy {number}");
        number += 1;
    }
    let mut copy = list
        .iter()
        .find(|profile| profile.name == name)
        .cloned()
        .unwrap_or_else(|| Profile::new(name));
    copy.name.clone_from(&copy_name);
    list.push(copy);
    let profiles = Profiles::new(list, profiles.default_name().to_string())?;
    Ok((profiles, copy_name))
}

/// The default profile and the last one stay.
pub fn can_remove(profiles: &Profiles, name: &str) -> bool {
    profiles.list().len() > 1 && profiles.default_name() != name
}

pub fn remove(profiles: &Profiles, name: &str) -> Result<Profiles, ProfileError> {
    let mut list = profiles.list().to_vec();
    if can_remove(profiles, name) {
        list.retain(|profile| profile.name != name);
    }
    Profiles::new(list, profiles.default_name().to_string())
}

/// Renames a profile. The default stays the default under its new name.
pub fn rename(profiles: &Profiles, from: &str, to: &str) -> Result<Profiles, ProfileError> {
    let mut list = profiles.list().to_vec();
    if let Some(profile) = list.iter_mut().find(|profile| profile.name == from) {
        profile.name = to.to_string();
    }
    let default = profiles.default_name();
    let default = if default == from { to } else { default };
    Profiles::new(list, default.to_string())
}

pub fn set_default(profiles: &Profiles, name: &str) -> Result<Profiles, ProfileError> {
    Profiles::new(profiles.list().to_vec(), name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_get_free_names_and_the_default_stays() {
        let start = Profiles::default();
        let (once, first) = add_copy(&start, "Default").unwrap_or_default_pair();
        let (twice, second) = add_copy(&once, "Default").unwrap_or_default_pair();
        assert_eq!(
            (first.as_str(), second.as_str()),
            ("Default copy", "Default copy 2")
        );
        assert!(!can_remove(&twice, "Default"));
        assert_eq!(remove(&twice, "Default").map(|p| p.list().len()), Ok(3));
        assert_eq!(remove(&twice, &first).map(|p| p.list().len()), Ok(2));
    }

    #[test]
    fn renaming_keeps_the_default_and_refuses_bad_names() {
        let (profiles, copy) = add_copy(&Profiles::default(), "Default").unwrap_or_default_pair();
        let renamed = rename(&profiles, "Default", "Everyday");
        assert_eq!(
            renamed.map(|p| p.default_name().to_string()),
            Ok("Everyday".into())
        );
        assert_eq!(rename(&profiles, &copy, " "), Err(ProfileError::EmptyName));
        assert!(rename(&profiles, &copy, "Default").is_err());
    }

    trait Pair {
        fn unwrap_or_default_pair(self) -> (Profiles, String);
    }

    impl Pair for Result<(Profiles, String), ProfileError> {
        fn unwrap_or_default_pair(self) -> (Profiles, String) {
            self.unwrap_or_default()
        }
    }
}
