//! A profile name that is typed and not yet applied. The service holds it, so
//! that closing the window can ask about it.

use alien_core::{ProfileError, Profiles};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameDraft {
    /// The profile's name now.
    pub from: String,
    /// What the field holds.
    pub to: String,
}

/// Renames a profile. The default stays the default under its new name.
pub fn renamed(profiles: &Profiles, from: &str, to: &str) -> Result<Profiles, ProfileError> {
    let mut list = profiles.list().to_vec();
    if let Some(profile) = list.iter_mut().find(|profile| profile.name == from) {
        profile.name = to.to_string();
    }
    let default = profiles.default_name();
    let default = if default == from { to } else { default };
    Profiles::new(list, default.to_string())
}
