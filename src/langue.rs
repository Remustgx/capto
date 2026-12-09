//! Langue de l'interface : français ou anglais.
//!
//! Chaque texte est écrit dans les deux langues là où il sert :
//!   - `t!("Texte", "Text")`            → &'static str (sans {…})
//!   - `tf!("{n} captures", "{n} shots")` → String (avec valeurs, comme format!)

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static ANGLAIS: AtomicBool = AtomicBool::new(false);

/// L'interface est-elle en anglais ?
pub fn en() -> bool {
    ANGLAIS.load(Ordering::Relaxed)
}

/// Texte fixe dans la langue choisie.
macro_rules! t {
    ($fr:literal, $en:literal $(,)?) => {
        if $crate::langue::en() {
            $en
        } else {
            $fr
        }
    };
}

/// Texte avec des valeurs (mêmes règles que format!).
macro_rules! tf {
    ($fr:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::langue::en() {
            format!($en $(, $arg)*)
        } else {
            format!($fr $(, $arg)*)
        }
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Langue {
    /// Celle du système : français s'il est en français, anglais sinon.
    #[default]
    Systeme,
    Francais,
    Anglais,
}

impl Langue {
    pub const TOUTES: [Langue; 3] = [Langue::Systeme, Langue::Francais, Langue::Anglais];

    pub fn nom(self) -> &'static str {
        match self {
            Langue::Systeme => t!("Celle du système", "System language"),
            Langue::Francais => "Français",
            Langue::Anglais => "English",
        }
    }

    fn anglais(self) -> bool {
        match self {
            Langue::Systeme => !systeme_en_francais(),
            Langue::Francais => false,
            Langue::Anglais => true,
        }
    }
}

pub fn definir(l: Langue) {
    ANGLAIS.store(l.anglais(), Ordering::Relaxed);
}

#[cfg(not(windows))]
fn systeme_en_francais() -> bool {
    // Même ordre que gettext : LANGUAGE, LC_ALL, LC_MESSAGES, LANG.
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.is_empty())
        .is_some_and(|v| v.starts_with("fr"))
}

#[cfg(windows)]
fn systeme_en_francais() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // Langue principale = 10 bits du bas ; 0x0C = français (toutes régions).
    (unsafe { GetUserDefaultUILanguage() } & 0x3FF) == 0x0C
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choix_explicite() {
        assert!(!Langue::Francais.anglais());
        assert!(Langue::Anglais.anglais());
    }
}
