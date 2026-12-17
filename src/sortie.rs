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
/// Passe par un fichier temporaire puis le renomme : si l'écriture échoue
/// (disque plein, plantage), l'ancienne image reste intacte.
pub fn sauvegarder_sur(image: &RgbaImage, chemin: &Path) -> Result<(), String> {
    let erreur = |e: String| tf!("Échec de l'enregistrement : {e}", "Save failed: {e}");
    let format = image::ImageFormat::from_path(chemin).map_err(|e| erreur(e.to_string()))?;
    // Caché et sans extension d'image : jamais pris pour une capture par la galerie.
    let nom = chemin.file_name().unwrap_or_default().to_string_lossy();
    let tmp = chemin.with_file_name(format!(".{nom}.tmp"));
    let est_jpg = format == image::ImageFormat::Jpeg;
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
        fond.save_with_format(&tmp, format)
    } else {
        image.save_with_format(&tmp, format)
    };
    if let Err(e) = resultat {
        let _ = std::fs::remove_file(&tmp);
        return Err(erreur(e.to_string()));
    }
    std::fs::rename(&tmp, chemin).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        erreur(e.to_string())
    })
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

/// Caméras et micros vus par DirectShow (Windows) : (vidéo, audio).
/// shortcut: liste lue une fois par lancement ; une caméra branchée ensuite demande de relancer Capto.
#[cfg(windows)]
static DSHOW: std::sync::OnceLock<(Vec<String>, Vec<String>)> = std::sync::OnceLock::new();

/// La liste DirectShow (bloquant la première fois : ffmpeg met ~1 s).
#[cfg(windows)]
pub fn dshow() -> &'static (Vec<String>, Vec<String>) {
    DSHOW.get_or_init(|| {
        commande("ffmpeg")
            .args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"])
            .stdin(std::process::Stdio::null())
            .output()
            .map(|s| lire_dshow(&String::from_utf8_lossy(&s.stderr)))
            .unwrap_or_default()
    })
}

/// La liste DirectShow si elle est déjà lue (pour l'interface, sans attendre).
#[cfg(windows)]
pub fn dshow_pret() -> Option<&'static (Vec<String>, Vec<String>)> {
    DSHOW.get()
}

/// Lit la sortie de `ffmpeg -list_devices true -f dshow` (ancien et nouveau format).
#[cfg_attr(not(windows), allow(dead_code))]
fn lire_dshow(texte: &str) -> (Vec<String>, Vec<String>) {
    let (mut video, mut audio) = (Vec::new(), Vec::new());
    let mut section_audio = false;
    for ligne in texte.lines() {
        if ligne.contains("DirectShow video devices") {
            section_audio = false;
            continue;
        }
        if ligne.contains("DirectShow audio devices") {
            section_audio = true;
            continue;
        }
        if ligne.contains("Alternative name") {
            continue;
        }
        let Some(debut) = ligne.find('"') else { continue };
        let Some(longueur) = ligne[debut + 1..].find('"') else { continue };
        let nom = ligne[debut + 1..debut + 1 + longueur].to_string();
        let genre = &ligne[debut + 2 + longueur..];
        // Nouveau format : « "Nom" (video) » ; ancien : rangé par section.
        let (v, a) = if genre.contains('(') {
            (genre.contains("video"), genre.contains("audio"))
        } else {
            (!section_audio, section_audio)
        };
        if v {
            video.push(nom.clone());
        }
        if a {
            audio.push(nom);
        }
    }
    (video, audio)
}

#[cfg(test)]
mod tests {
    use super::{lire_dshow, sauvegarder_sur};

    #[test]
    fn reecrire_une_capture_ne_laisse_ni_trou_ni_temporaire() {
        let d = std::env::temp_dir().join(format!("capto_sortie_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let png = d.join("capture.png");
        let rouge = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
        let bleu = image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 0, 255, 255]));
        sauvegarder_sur(&rouge, &png).unwrap();
        sauvegarder_sur(&bleu, &png).unwrap();
        assert_eq!(image::open(&png).unwrap().to_rgba8(), bleu);
        // Format inconnu : erreur, et l'image existante n'est pas touchée.
        assert!(sauvegarder_sur(&rouge, &d.join("capture.xyz")).is_err());
        let restants: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect();
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(restants, vec![std::ffi::OsString::from("capture.png")]);
    }

    #[test]
    fn liste_dshow_deux_formats() {
        let nouveau = r#"[dshow @ 0] "Integrated Camera" (video)
[dshow @ 0]   Alternative name "@device_pnp_\\?\usb#vid"
[dshow @ 0] "Microphone (Realtek(R) Audio)" (audio)
[dshow @ 0] "OBS Virtual" (none)"#;
        assert_eq!(
            lire_dshow(nouveau),
            (vec!["Integrated Camera".into()], vec!["Microphone (Realtek(R) Audio)".into()])
        );
        let ancien = r#"[dshow @ 0] DirectShow video devices (some may be both video and audio devices)
[dshow @ 0]  "USB Cam"
[dshow @ 0]     Alternative name "@device"
[dshow @ 0] DirectShow audio devices
[dshow @ 0]  "Micro USB""#;
        assert_eq!(lire_dshow(ancien), (vec!["USB Cam".into()], vec!["Micro USB".into()]));
    }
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
