//! Petits outils de sécurité : dossiers et fichiers lisibles par
//! l'utilisateur seul (réglages, jeton de partage d'écran, tube du micro…).

use std::io::Write;
use std::path::{Path, PathBuf};

/// Crée le dossier s'il manque et le réserve à l'utilisateur (droits 700).
pub fn dossier_prive(dossier: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dossier)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dossier, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Écrit un fichier lisible par l'utilisateur seul (droits 600), en passant
/// par un fichier temporaire : jamais de fichier à moitié écrit.
pub fn ecrire_prive(chemin: &Path, contenu: &[u8]) -> std::io::Result<()> {
    if let Some(d) = chemin.parent() {
        dossier_prive(d)?;
    }
    let tmp = chemin.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    f.write_all(contenu)?;
    f.sync_all()?;
    std::fs::rename(&tmp, chemin)
}

/// `~/.cache/capto`, réservé à l'utilisateur. Jamais un dossier partagé
/// comme /tmp, où un autre compte pourrait préparer un piège.
pub fn dossier_cache() -> Option<PathBuf> {
    let d = dirs::cache_dir()?.join("capto");
    dossier_prive(&d).ok()?;
    Some(d)
}

/// `~/.config/capto`, réservé à l'utilisateur.
pub fn dossier_config() -> Option<PathBuf> {
    let d = dirs::config_dir()?.join("capto");
    dossier_prive(&d).ok()?;
    Some(d)
}

/// Au démarrage : resserre les droits des fichiers déjà créés par une
/// version précédente (réglages, jeton de partage d'écran).
pub fn resserrer_existants() {
    #[cfg(unix)]
    std::thread::spawn(|| {
        use std::os::unix::fs::PermissionsExt;
        for d in [dossier_config(), dossier_cache()].into_iter().flatten() {
            for nom in ["reglages.json", "jeton-partage-ecran", "jeton-ipc"] {
                let f = d.join(nom);
                if f.is_file() {
                    let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
    });
}
