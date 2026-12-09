//! Prise de la capture, selon le système.
//!
//! - Linux (Wayland) : portail XDG.
//!   - Zone / Écran : capture plein écran sans dialogue (la zone est ensuite
//!     tracée dans notre propre sélecteur, voir `selection.rs`).
//!   - Fenêtre : sélecteur interactif de GNOME.
//! - Windows : capture du premier écran avec `xcap`.

use image::RgbaImage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ModeCapture {
    Zone,
    Fenetre,
    Ecran,
    /// Choix de la zone à filmer (même capture que Zone).
    Video,
}

impl ModeCapture {
    pub fn depuis_texte(texte: &str) -> Option<Self> {
        match texte {
            "zone" => Some(Self::Zone),
            "fenetre" => Some(Self::Fenetre),
            "ecran" => Some(Self::Ecran),
            "video" => Some(Self::Video),
            _ => None,
        }
    }
}

/// Bloquant : à appeler depuis un thread, pas depuis l'interface.
pub fn capturer(mode: ModeCapture) -> Result<RgbaImage, String> {
    imp::capturer(mode)
}

#[cfg(target_os = "linux")]
mod imp {
    use super::ModeCapture;
    use ashpd::desktop::screenshot::Screenshot;
    use image::RgbaImage;

    pub fn capturer(mode: ModeCapture) -> Result<RgbaImage, String> {
        let interactif = mode == ModeCapture::Fenetre;

        let uri = pollster::block_on(async {
            let reponse = Screenshot::request()
                .interactive(interactif)
                .send()
                .await?
                .response()?;
            Ok::<_, ashpd::Error>(reponse.uri().clone())
        })
        .map_err(|e| tf!("Capture annulée ou refusée ({e})", "Capture cancelled or denied ({e})"))?;

        let chemin = uri
            .to_file_path()
            .map_err(|_| tf!("Adresse de fichier inattendue : {uri}", "Unexpected file address: {uri}"))?;

        let image = image::open(&chemin)
            .map_err(|e| tf!("Impossible de lire {} : {e}", "Cannot read {}: {e}", chemin.display()))?
            .to_rgba8();

        // Le portail dépose son propre fichier : on le supprime,
        // c'est nous qui gérons la sauvegarde.
        let _ = std::fs::remove_file(&chemin);

        Ok(image)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::ModeCapture;
    use image::RgbaImage;

    pub fn capturer(_mode: ModeCapture) -> Result<RgbaImage, String> {
        // L'écran principal (le premier de la liste ne l'est pas toujours) ;
        // à défaut, le premier trouvé.
        let ecrans = xcap::Monitor::all().map_err(|e| tf!("Écrans introuvables : {e}", "No screens found: {e}"))?;
        let principal = ecrans.iter().position(|m| m.is_primary().unwrap_or(false));
        let ecran = ecrans
            .into_iter()
            .nth(principal.unwrap_or(0))
            .ok_or_else(|| t!("Aucun écran trouvé", "No screen found").to_string())?;

        let brute = ecran
            .capture_image()
            .map_err(|e| tf!("Échec de la capture : {e}", "Capture failed: {e}"))?;

        // On reconstruit l'image avec notre version du crate `image`
        // (xcap peut en utiliser une autre).
        let (largeur, hauteur) = (brute.width(), brute.height());
        RgbaImage::from_raw(largeur, hauteur, brute.into_raw())
            .ok_or_else(|| t!("Image capturée invalide", "Invalid captured image").to_string())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod imp {
    use super::ModeCapture;
    use image::RgbaImage;

    pub fn capturer(_mode: ModeCapture) -> Result<RgbaImage, String> {
        Err(t!("Système non pris en charge", "Unsupported system").to_string())
    }
}
