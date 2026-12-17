//! Rapport de plantage : quand Capto plante, le message est gardé dans un
//! fichier ; au lancement suivant, une bannière propose de l'envoyer par
//! courriel. Rien ne part sans un clic.

use std::path::PathBuf;

pub const ADRESSE: &str = "adresse-retiree@example.invalid";

fn fichier() -> Option<PathBuf> {
    Some(crate::securite::dossier_cache()?.join("plantage.txt"))
}

/// À appeler au tout début : garde chaque plantage dans le fichier, puis
/// laisse Rust faire comme d'habitude.
pub fn installer() {
    let defaut = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let texte = format!(
            "Capto {} · {} {}\n{info}\n",
            crate::maj::VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
        );
        if let Some(f) = fichier() {
            let _ = std::fs::write(f, texte);
        }
        defaut(info);
    }));
}

/// Le dernier plantage pas encore envoyé ni ignoré.
pub fn lire() -> Option<String> {
    std::fs::read_to_string(fichier()?).ok().filter(|t| !t.trim().is_empty())
}

pub fn effacer() {
    if let Some(f) = fichier() {
        let _ = std::fs::remove_file(f);
    }
}

/// Lien `mailto:` avec le rapport déjà écrit.
pub fn lien_courriel(rapport: &str) -> String {
    // Les liens trop longs sont refusés par certains logiciels de courriel.
    let rapport: String = rapport.chars().take(1500).collect();
    let corps = format!(
        "{}\n\n{rapport}",
        t!(
            "Ce que je faisais quand Capto a planté (facultatif) :",
            "What I was doing when Capto crashed (optional):"
        )
    );
    format!(
        "mailto:{ADRESSE}?subject={}&body={}",
        encoder(&format!("Capto {} : plantage", crate::maj::VERSION)),
        encoder(&corps)
    )
}

/// Encodage des adresses web : tout sauf lettres, chiffres et « -_.~ ».
fn encoder(texte: &str) -> String {
    texte
        .bytes()
        .map(|o| match o {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (o as char).to_string(),
            _ => format!("%{o:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn courriel_bien_encode() {
        assert_eq!(encoder("a b&c=é\n"), "a%20b%26c%3D%C3%A9%0A");
        let lien = lien_courriel(&"x".repeat(5000));
        assert!(lien.starts_with("mailto:adresse-retiree@example.invalid?subject="));
        // Aucun caractère qui couperait le lien (espace, &, retour à la ligne).
        let corps = lien.split("&body=").nth(1).unwrap();
        assert!(!corps.contains([' ', '&', '\n']));
        assert!(lien.len() < 2000);
    }
}
