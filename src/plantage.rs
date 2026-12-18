//! Rapport de plantage : quand Capto plante, le message est gardé dans un
//! fichier ; au lancement suivant, il part tout seul vers un formulaire
//! Google (option « envoi automatique », cochée par défaut), sinon une
//! bannière propose de l'envoyer d'un clic.

use std::path::PathBuf;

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

/// Formulaire Google qui reçoit les rapports (son champ « Rapport »).
const FORMULAIRE: &str =
    "https://docs.google.com/forms/d/e/1FAIpQLSeDVpyrscvpXPnLJTWnLLtdvrGpiGKVR8eD8VwQal3_joVc4A/formResponse";
const CHAMP: &str = "entry.696534396";

/// Envoie le rapport au formulaire, sans rien montrer (bloquant : à lancer
/// dans un fil). Vrai si Google l'a reçu.
pub fn envoyer(rapport: &str) -> bool {
    use std::io::Write;
    use std::process::Stdio;
    // Le rapport passe par l'entrée standard : ni limite de longueur ni
    // caractère spécial à craindre sur la ligne de commande.
    let Ok(mut p) = crate::sortie::commande("curl")
        .args(["-fsS", "--max-time", "20", "-o"])
        .arg(if cfg!(windows) { "NUL" } else { "/dev/null" })
        .args(["--data-urlencode", &format!("{CHAMP}@-"), FORMULAIRE])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut entree) = p.stdin.take() {
        let _ = entree.write_all(rapport.as_bytes());
    }
    p.wait().is_ok_and(|s| s.success())
}

/// Au lancement : envoie en arrière-plan le rapport en attente ; il n'est
/// effacé qu'une fois reçu (sinon, nouvel essai au prochain lancement).
pub fn envoyer_en_arriere_plan(rapport: String) {
    std::thread::spawn(move || {
        if envoyer(&rapport) {
            effacer();
        }
    });
}

pub fn effacer() {
    if let Some(f) = fichier() {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Envoie un vrai rapport d'essai au formulaire : `cargo test -- --ignored envoi_reel`.
    #[test]
    #[ignore]
    fn envoi_reel() {
        assert!(envoyer("Essai d'envoi automatique (test) — accents é & = ok\nligne 2"));
    }
}
