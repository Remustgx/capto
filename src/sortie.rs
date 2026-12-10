//! Ce qu'on fait d'une capture : sauvegarde sur disque, ouverture du dossier.

use image::RgbaImage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

/// Prépare le lancement d'un outil externe (ffmpeg, ffplay…).
///
/// Sous Windows :
///   - on prend d'abord `ffmpeg.exe` & co. livrés à côté de `capto.exe` ;
///   - aucune fenêtre de console noire ne s'ouvre (CREATE_NO_WINDOW).
pub fn commande(programme: &str) -> std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let livre = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join(format!("{programme}.exe"))))
            .filter(|c| c.is_file());
        let mut c = match livre {
            Some(chemin) => std::process::Command::new(chemin),
            None => std::process::Command::new(programme),
        };
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new(programme)
    }
}

/// ~/Images/Captures (ou ~/Pictures/Captures selon la langue du système).
pub fn dossier_captures() -> PathBuf {
    dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default()
        .join("Captures")
}

/// Format des nouvelles captures (choisi dans les réglages).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum FormatImage {
    #[default]
    Png,
    Jpg,
    Webp,
}

impl FormatImage {
    pub const TOUS: [FormatImage; 3] = [FormatImage::Png, FormatImage::Jpg, FormatImage::Webp];

    pub fn nom(self) -> &'static str {
        match self {
            FormatImage::Png => t!("PNG — net, sans perte", "PNG — sharp, lossless"),
            FormatImage::Jpg => t!("JPG — plus léger", "JPG — smaller"),
            FormatImage::Webp => t!("WebP — pour le web", "WebP — for the web"),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            FormatImage::Png => "png",
            FormatImage::Jpg => "jpg",
            FormatImage::Webp => "webp",
        }
    }

    fn code(self) -> u8 {
        self as u8
    }

    fn depuis_code(c: u8) -> Self {
        match c {
            1 => FormatImage::Jpg,
            2 => FormatImage::Webp,
            _ => FormatImage::Png,
        }
    }
}

static FORMAT: AtomicU8 = AtomicU8::new(0);

pub fn definir_format(f: FormatImage) {
    FORMAT.store(f.code(), Ordering::Relaxed);
}

pub fn format_actuel() -> FormatImage {
    FormatImage::depuis_code(FORMAT.load(Ordering::Relaxed))
}

/// Les extensions d'image que Capto relit dans son dossier.
pub const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

pub fn sauvegarder(image: &RgbaImage) -> Result<PathBuf, String> {
    let dossier = dossier_captures();
    std::fs::create_dir_all(&dossier)
        .map_err(|e| tf!("Impossible de créer {} : {e}", "Cannot create {}: {e}", dossier.display()))?;

    let nom = format!(
        "capture_{}.{}",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S%.3f"),
        format_actuel().extension()
    );
    let chemin = dossier.join(nom);
    sauvegarder_sur(image, &chemin)?;
    Ok(chemin)
}

/// Écrit l'image ; le format suit l'extension du fichier. Le JPG n'ayant pas
/// de transparence, on l'aplatit sur du blanc.
pub fn sauvegarder_sur(image: &RgbaImage, chemin: &Path) -> Result<(), String> {
    let est_jpg = chemin
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    let resultat = if est_jpg {
        let mut fond =
            image::RgbImage::from_pixel(image.width(), image.height(), image::Rgb([255, 255, 255]));
        for (x, y, p) in image.enumerate_pixels() {
            let a = p.0[3] as u32;
            let q = fond.get_pixel_mut(x, y);
            for k in 0..3 {
                q.0[k] = ((p.0[k] as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
        }
        fond.save(chemin)
    } else {
        image.save(chemin)
    };
    resultat.map_err(|e| tf!("Échec de l'enregistrement : {e}", "Save failed: {e}"))
}

pub fn ouvrir_dossier(chemin: &Path) {
    let _ = std::fs::create_dir_all(chemin);
    ouvrir(chemin);
}

/// Ouvre un fichier ou un dossier avec le programme par défaut, sans que
/// celui-ci écrive dans le terminal de Capto.
pub fn ouvrir(chemin: &Path) {
    #[cfg(target_os = "windows")]
    let programme = "explorer";
    #[cfg(not(target_os = "windows"))]
    let programme = "xdg-open";

    let _ = crate::sortie::commande(programme)
        .arg(chemin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Ouvre une adresse web dans le navigateur par défaut.
pub fn ouvrir_lien(url: &str) {
    // explorer.exe ouvre « Documents » quand l'adresse contient « ? » ou « & ».
    #[cfg(target_os = "windows")]
    let mut c = {
        let mut c = commande("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut c = {
        let mut c = commande("xdg-open");
        c.arg(url);
        c
    };
    let _ = c
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Lit une vidéo avec ffplay (décodage logiciel, fiable partout) ;
/// à défaut, avec le lecteur par défaut.
pub fn lire_video(chemin: &Path) {
    let titre = chemin
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let lance = crate::sortie::commande("ffplay")
        .args(["-autoexit", "-loglevel", "quiet", "-window_title", &titre])
        .arg(chemin)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if lance.is_err() {
        ouvrir(chemin);
    }
}
