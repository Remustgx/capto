//! Éditeur vidéo simple : couper, recadrer, changer la vitesse.
//!
//! - Aperçu qui joue la partie gardée, à la vitesse choisie (`lecteur`).
//! - Bande de vignettes de toute la vidéo, avec deux poignées (début, fin)
//!   et une tête de lecture.
//! - « Extraire l'image » ajoute l'image affichée aux captures.
//! - `fusionner` met plusieurs vidéos bout à bout.
//! - « Exporter » crée un nouveau fichier (MP4, WebM ou GIF) avec les
//!   options choisies : qualité, taille, images/s, son.

use crate::icones::Icone;
use crate::lecteur::Lecteur;
use crate::theme::{self, Genre};
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, RichText, Sense, Stroke};
use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver};

const VIGNETTES: usize = 10;
/// Durée minimale gardée, en secondes.
const DUREE_MIN: f64 = 0.3;

/// Durée (secondes) et taille de l'image d'une vidéo, lues dans ce
/// qu'affiche `ffmpeg -i` : pas besoin de ffprobe (absent de certaines
/// installations ; le lecteur et le montage ne marchaient plus).
pub fn infos(mp4: &Path) -> (Option<f64>, Option<(u32, u32)>) {
    lire_infos(&texte_infos(mp4))
}

fn texte_infos(mp4: &Path) -> String {
    crate::sortie::commande("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(mp4)
        .output()
        .map(|s| String::from_utf8_lossy(&s.stderr).into_owned())
        .unwrap_or_default()
}

/// Images par seconde, et y a-t-il du son ?
fn lire_flux(texte: &str) -> (Option<f64>, bool) {
    let ips = texte
        .lines()
        .filter(|l| l.contains("Video:"))
        .find_map(|l| l.split(", ").find_map(|m| m.trim().strip_suffix(" fps")?.parse().ok()));
    (ips, texte.lines().any(|l| l.contains("Stream #") && l.contains("Audio:")))
}

fn lire_infos(texte: &str) -> (Option<f64>, Option<(u32, u32)>) {
    let duree = texte.lines().find_map(|l| {
        let hms = l.trim().strip_prefix("Duration: ")?.split(',').next()?;
        let mut p = hms.split(':').map(|x| x.parse::<f64>().ok());
        Some(p.next()?? * 3600.0 + p.next()?? * 60.0 + p.next()??)
    });
    let taille = texte.lines().filter(|l| l.contains("Video:")).find_map(|l| {
        l.split([' ', ',']).find_map(|mot| {
            let (w, h) = mot.split_once('x')?;
            let (w, h) = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
            (w > 0 && h > 0).then_some((w, h))
        })
    });
    (duree, taille)
}

#[cfg(test)]
mod tests_infos {
    #[test]
    fn lit_duree_et_taille_de_ffmpeg() {
        let texte = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'v.mp4':\n  Duration: 00:01:08.60, start: 0.000000, bitrate: 512 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 996x666 [SAR 1:1 DAR 166:111], 30 fps\n";
        assert_eq!(super::lire_infos(texte), (Some(68.6), Some((996, 666))));
        assert_eq!(super::lire_infos("rien"), (None, None));
        assert_eq!(super::lire_flux(texte), (Some(30.0), false));
        assert_eq!(super::lire_flux("  Stream #0:1[0x2](und): Audio: aac (LC), 48000 Hz"), (None, true));
    }

    #[test]
    fn recadrage_pair_et_dans_l_image() {
        use super::*;
        let r = |a, b, c, d| Rect::from_min_max(pos2(a, b), pos2(c, d));
        assert_eq!(zone_pixels(r(0.25, 0.5, 0.75, 1.0), (1920, 1080)), [480, 540, 960, 540]);
        for (w, h) in [(1921, 1081), (101, 77)] {
            for z in [r(0.0, 0.0, 1.0, 1.0), r(0.333, 0.111, 0.999, 0.777), r(0.99, 0.99, 1.0, 1.0)] {
                let [x, y, l, t] = zone_pixels(z, (w, h));
                assert!(l % 2 == 0 && t % 2 == 0 && l >= 16 && t >= 16 && x + l <= w && y + t <= h);
            }
        }
    }

    /// Recadrage, vitesse et fusion sur des vidéos fabriquées par ffmpeg.
    #[test]
    #[ignore]
    fn recadrer_accelerer_fusionner() {
        use super::*;
        let dossier = std::env::temp_dir().join("capto-test-retouches");
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        // a : 4 s avec son, moitié droite bleue ; b : 2 s, plus petite, sans son.
        let creer = |nom: &str, args: &str| {
            let f = dossier.join(nom);
            let ok = std::process::Command::new("ffmpeg").args(["-v", "error"]).args(args.split(' ')).arg(&f).status().unwrap();
            assert!(ok.success());
            f
        };
        let a = creer("a.mp4", "-f lavfi -i color=red:s=640x360:r=30:d=4,drawbox=x=320:w=320:h=360:color=blue:t=fill -f lavfi -i sine=d=4 -pix_fmt yuv420p -c:a aac");
        let b = creer("b.mp4", "-f lavfi -i color=lime:s=300x400:r=15:d=2 -pix_fmt yuv420p");
        let son = |f: &Path| lire_flux(&texte_infos(f)).1;
        for source in [&a, &b] {
            for format in Format::TOUS {
                let partie = Partie { debut: 0.5, fin: 1.5, zone: Some([160, 100, 140, 200]), vitesse: 2.0 };
                let s = exporter(source, &partie, 4.0, &OptionsExport { format, ..Default::default() }).unwrap();
                let (d, t) = infos(&s);
                assert!((d.unwrap() - 0.5).abs() < 0.15, "{format:?} : {d:?}");
                assert_eq!(t, Some((140, 200)), "{format:?}");
                assert_eq!(son(&s), source == &a && format != Format::Gif, "{format:?}");
            }
        }
        // La moitié droite seulement : tout est bleu.
        let partie = Partie { zone: Some([320, 0, 320, 360]), ..Default::default() };
        let s = exporter(&a, &partie, 4.0, &OptionsExport::default()).unwrap();
        assert!(s.ends_with("a_modifiee.mp4"));
        let pixel = image_a(&s, 1.0, 0).unwrap().get_pixel(10, 100).0;
        assert!(pixel[2] > 200 && pixel[0] < 40, "{pixel:?}");

        for (videos, avec_son) in [(vec![a.clone(), b.clone(), a.clone()], true), (vec![b.clone(), b.clone()], false)] {
            let f = fusionner(&videos).unwrap();
            let total: f64 = videos.iter().map(|v| infos(v).0.unwrap()).sum();
            assert!((infos(&f).0.unwrap() - total).abs() < 0.3, "{:?} / {total}", infos(&f).0);
            assert_eq!(infos(&f).1, infos(&videos[0]).1);
            assert_eq!(son(&f), avec_son);
        }
        assert!(fusionner(&[a, dossier.join("absente.mp4")]).is_err());
    }

    /// Couper / Exporter sur une vraie vidéo (avec son), dans les 4 formats.
    /// `CAPTO_VIDEO_TEST=chemin.mp4 cargo test -- --ignored` (ffmpeg dans le PATH) ;
    /// la vidéo est copiée dans un dossier temporaire, l'original n'est pas touché.
    #[test]
    #[ignore]
    fn couper_et_exporter_une_vraie_video() {
        use super::*;
        let Ok(source) = std::env::var("CAPTO_VIDEO_TEST") else { return };
        let dossier = std::env::temp_dir().join("capto-test-montage");
        let _ = std::fs::remove_dir_all(&dossier);
        std::fs::create_dir_all(&dossier).unwrap();
        let mp4 = dossier.join("video.mp4");
        std::fs::copy(&source, &mp4).unwrap();
        let (total, taille) = infos(&mp4);
        let (total, (w, h)) = (total.expect("durée"), taille.expect("taille"));
        assert!(total > 6.0, "il faut une vidéo de plus de 6 s");
        assert!(image_a(&mp4, 3.0, 320).is_some_and(|i| i.width() == 320), "vignette");

        for format in Format::TOUS {
            let o = OptionsExport { format, ..Default::default() };
            let sortie = exporter(&mp4, &Partie { debut: 2.0, fin: 5.0, ..Default::default() }, total, &o).unwrap_or_else(|e| panic!("{format:?} : {e}"));
            let (d, t) = infos(&sortie);
            let d = d.unwrap_or_else(|| panic!("{format:?} : durée illisible"));
            println!("{format:?} → {} : {d:.2} s, {t:?}", sortie.display());
            assert!(sortie.file_name().unwrap().to_string_lossy().contains("_coupee"));
            assert!((d - 3.0).abs() < 0.25, "{format:?} : {d} s au lieu de 3");
            if format != Format::Gif {
                assert_eq!(t, Some((w / 2 * 2, h / 2 * 2)), "{format:?} : taille");
            }
        }
        // Sans couper : « _export », toute la durée ; une 2e fois : « _2 ».
        let o = OptionsExport::default();
        let a = exporter(&mp4, &Partie::default(), total, &o).unwrap();
        let b = exporter(&mp4, &Partie::default(), total, &o).unwrap();
        assert!(a.ends_with("video_export.mp4") && b.ends_with("video_export_2.mp4"), "{a:?} {b:?}");
        assert!((infos(&a).0.unwrap() - total).abs() < 0.25);
        // Plus petit en 720p léger.
        let o = OptionsExport { hauteur: 720, qualite: Qualite::Legere, ..Default::default() };
        let c = exporter(&mp4, &Partie { debut: 2.0, fin: 5.0, ..Default::default() }, total, &o).unwrap();
        assert_eq!(infos(&c).1.map(|t| t.1), Some(720.min(h)));
    }
}

/// L'image de la vidéo à l'instant `t` (secondes). Largeur 0 : taille réelle.
pub fn image_a(mp4: &Path, t: f64, largeur: u32) -> Option<RgbaImage> {
    let sortie = crate::sortie::commande("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{t:.3}"), "-i"])
        .arg(mp4)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &if largeur == 0 { "null".to_string() } else { format!("scale={largeur}:-2") },
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    image::load_from_memory(&sortie.stdout)
        .ok()
        .map(|i| i.to_rgba8())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Format {
    Mp4,
    Mp4Hevc,
    Webm,
    Gif,
}

impl Format {
    pub const TOUS: [Format; 4] = [Format::Mp4, Format::Mp4Hevc, Format::Webm, Format::Gif];

    pub fn nom(self) -> &'static str {
        match self {
            Format::Mp4 => t!("MP4 (H.264) — compatible partout", "MP4 (H.264) — plays everywhere"),
            Format::Mp4Hevc => t!("MP4 (H.265) — plus léger", "MP4 (H.265) — smaller"),
            Format::Webm => t!("WebM (VP9) — pour le web", "WebM (VP9) — for the web"),
            Format::Gif => t!("GIF animé", "Animated GIF"),
        }
    }

    pub fn court(self) -> &'static str {
        match self {
            Format::Mp4 => "MP4",
            Format::Mp4Hevc => "MP4 H.265",
            Format::Webm => "WebM",
            Format::Gif => "GIF",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Format::Mp4 | Format::Mp4Hevc => "mp4",
            Format::Webm => "webm",
            Format::Gif => "gif",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Qualite {
    Haute,
    Normale,
    Legere,
}

impl Qualite {
    pub const TOUTES: [Qualite; 3] = [Qualite::Haute, Qualite::Normale, Qualite::Legere];

    pub fn nom(self) -> &'static str {
        match self {
            Qualite::Haute => t!("Haute", "High"),
            Qualite::Normale => t!("Normale", "Normal"),
            Qualite::Legere => t!("Légère", "Light"),
        }
    }

    /// Une valeur parmi trois (haute, normale, légère).
    fn choix<T: Copy>(self, valeurs: [T; 3]) -> T {
        match self {
            Qualite::Haute => valeurs[0],
            Qualite::Normale => valeurs[1],
            Qualite::Legere => valeurs[2],
        }
    }

    /// Réglage « CRF » de x264 (plus petit = meilleure qualité).
    pub fn crf_h264(self) -> u32 {
        self.choix([18, 23, 28])
    }
}

/// Hauteurs proposées (0 = originale).
pub const RESOLUTIONS: [u32; 4] = [0, 1080, 720, 480];
/// Images par seconde proposées (0 = originales).
pub const IPS: [u32; 5] = [0, 60, 30, 24, 15];

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OptionsExport {
    pub format: Format,
    pub qualite: Qualite,
    /// Hauteur maximale en pixels (0 = originale).
    pub hauteur: u32,
    /// Images par seconde (0 = originales).
    pub ips: u32,
    pub son: bool,
}

impl Default for OptionsExport {
    fn default() -> Self {
        Self {
            format: Format::Mp4,
            qualite: Qualite::Normale,
            hauteur: 0,
            ips: 0,
            son: true,
        }
    }
}

/// `video.mp4` → `video_coupee.webm` (ou `…_2`… s'il existe déjà).
fn nom_sortie(mp4: &Path, suffixe: &str, extension: &str) -> PathBuf {
    let dossier = mp4.parent().map(Path::to_path_buf).unwrap_or_default();
    let base = mp4
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "video".to_string());
    let mut chemin = dossier.join(format!("{base}_{suffixe}.{extension}"));
    let mut n = 2;
    while chemin.exists() {
        chemin = dossier.join(format!("{base}_{suffixe}_{n}.{extension}"));
        n += 1;
    }
    chemin
}

/// Ce qu'on garde de la vidéo, et à quelle vitesse.
pub struct Partie {
    pub debut: f64,
    /// Infinie : jusqu'au bout de la vidéo.
    pub fin: f64,
    /// Recadrage en pixels : x, y, largeur, hauteur.
    pub zone: Option<[u32; 4]>,
    pub vitesse: f64,
}

impl Default for Partie {
    fn default() -> Self {
        Self { debut: 0.0, fin: f64::INFINITY, zone: None, vitesse: 1.0 }
    }
}

/// Recadrage (fractions de l'image) en pixels : dimensions paires, 16 au
/// moins, toujours dans l'image.
fn zone_pixels(r: Rect, (w, h): (u32, u32)) -> [u32; 4] {
    let axe = |a: f32, b: f32, total: u32| {
        let taille = (((b - a) * total as f32).round() as u32 & !1).max(16).min(total & !1);
        let debut = ((a * total as f32).round() as u32).min(total - taille);
        (debut, taille)
    };
    let ((x, l), (y, t)) = (axe(r.min.x, r.max.x, w), axe(r.min.y, r.max.y, h));
    [x, y, l, t]
}

/// Exporte la partie choisie de la vidéo avec les options choisies.
pub fn exporter(mp4: &Path, partie: &Partie, duree_totale: f64, o: &OptionsExport) -> Result<PathBuf, String> {
    let suffixe = if partie.debut > 0.05 || partie.fin < duree_totale - 0.05 {
        "coupee"
    } else if partie.zone.is_some() || partie.vitesse != 1.0 {
        "modifiee"
    } else {
        "export"
    };
    let sortie = nom_sortie(mp4, suffixe, o.format.extension());
    exporter_vers(mp4, partie, o, sortie)
}

/// Met les vidéos bout à bout dans un nouveau MP4, à la taille et à la cadence
/// de la première (les autres sont ajustées, avec des bandes noires au besoin).
pub fn fusionner(videos: &[PathBuf]) -> Result<PathBuf, String> {
    let textes: Vec<String> = videos.iter().map(|v| texte_infos(v)).collect();
    let illisible = |v: &Path| tf!("Vidéo illisible : {}", "Unreadable video: {}", v.display());
    let premiere = videos.first().ok_or_else(|| illisible(Path::new("")))?;
    let (w, h) = lire_infos(&textes[0]).1.ok_or_else(|| illisible(premiere))?;
    let (w, h) = (w & !1, h & !1);
    let ips = lire_flux(&textes[0]).0.unwrap_or(30.0).clamp(1.0, 60.0);
    let avec_son = textes.iter().any(|t| lire_flux(t).1);

    let mut args: Vec<String> = ["-y", "-v", "error"].map(String::from).to_vec();
    let (mut filtre, mut entrees) = (String::new(), String::new());
    for (i, (video, texte)) in videos.iter().zip(&textes).enumerate() {
        let duree = lire_infos(texte).0.ok_or_else(|| illisible(video))?;
        args.extend(["-i".into(), video.display().to_string()]);
        filtre += &format!(
            "[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={ips},format=yuv420p[v{i}];"
        );
        entrees += &format!("[v{i}]");
        if avec_son {
            let son = "aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo";
            filtre += &if lire_flux(texte).1 {
                format!("[{i}:a]{son}[a{i}];")
            } else {
                format!("anullsrc=r=48000:cl=stereo,atrim=0:{duree:.3},{son}[a{i}];")
            };
            entrees += &format!("[a{i}]");
        }
    }
    filtre += &format!("{entrees}concat=n={}:v=1:a={}[v]", videos.len(), avec_son as u8);
    if avec_son {
        filtre += "[a]";
    }
    args.extend(["-filter_complex".into(), filtre, "-map".into(), "[v]".into()]);
    if avec_son {
        args.extend(["-map", "[a]", "-c:a", "aac", "-b:a", "192k"].map(String::from));
    }
    args.extend(["-c:v", "libx264", "-crf", "18", "-movflags", "+faststart"].map(String::from));
    lancer_ffmpeg(args, nom_sortie(premiere, "fusion", "mp4"))
}

/// Comme `exporter`, mais vers un chemin imposé (écrasé s'il existe).
pub(crate) fn exporter_vers(
    mp4: &Path,
    partie: &Partie,
    o: &OptionsExport,
    sortie: PathBuf,
) -> Result<PathBuf, String> {
    let Partie { debut, fin, zone, vitesse } = *partie;
    let mut args: Vec<String> = vec!["-y".into(), "-v".into(), "error".into()];
    if debut > 0.0 {
        args.extend(["-ss".into(), format!("{debut:.3}")]);
    }
    args.extend(["-i".into(), mp4.display().to_string()]);
    if fin.is_finite() {
        args.extend(["-t".into(), format!("{:.3}", (fin - debut).max(DUREE_MIN) / vitesse)]);
    }

    // Filtres image : recadrage, vitesse, cadence, puis taille.
    let mut filtres: Vec<String> = Vec::new();
    if let Some([x, y, l, h]) = zone {
        filtres.push(format!("crop={l}:{h}:{x}:{y}"));
    }
    if vitesse != 1.0 {
        filtres.push(format!("setpts=PTS/{vitesse}"));
    }
    let ips = match (o.format, o.ips) {
        (Format::Gif, 0) => 12, // un GIF à pleine cadence serait énorme
        (_, n) => n,
    };
    if ips > 0 {
        filtres.push(format!("fps={ips}"));
    }
    match (o.format, o.hauteur) {
        (Format::Gif, 0) => filtres.push("scale='min(960,iw)':-1:flags=lanczos".into()),
        (Format::Gif, h) => filtres.push(format!("scale=-1:'min({h},ih)':flags=lanczos")),
        (_, 0) => filtres.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into()),
        (_, h) => filtres.push(format!("scale=-2:'min({h},ih)':flags=lanczos")),
    }

    let q = o.qualite;
    match o.format {
        Format::Gif => {
            let couleurs = q.choix([256, 128, 64]);
            filtres.push(format!(
                "split[a][b];[a]palettegen=max_colors={couleurs}:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4"
            ));
            args.extend(["-vf".into(), filtres.join(",")]);
            args.push("-an".into());
        }
        Format::Mp4 => {
            args.extend(["-vf".into(), filtres.join(",")]);
            args.extend(
                [
                    "-c:v", "libx264", "-preset", "medium", "-pix_fmt", "yuv420p", "-crf",
                ]
                .map(String::from),
            );
            args.push(q.crf_h264().to_string());
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        Format::Mp4Hevc => {
            args.extend(["-vf".into(), filtres.join(",")]);
            args.extend(
                [
                    "-c:v", "libx265", "-preset", "medium", "-pix_fmt", "yuv420p", "-tag:v",
                    "hvc1", "-crf",
                ]
                .map(String::from),
            );
            args.push(q.choix([22, 27, 32]).to_string());
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        Format::Webm => {
            args.extend(["-vf".into(), filtres.join(",")]);
            args.extend(
                [
                    "-c:v",
                    "libvpx-vp9",
                    "-b:v",
                    "0",
                    "-row-mt",
                    "1",
                    "-deadline",
                    "good",
                    "-cpu-used",
                    "4",
                    "-crf",
                ]
                .map(String::from),
            );
            args.push(q.choix([28, 33, 38]).to_string());
        }
    }

    if vitesse != 1.0 && o.son && o.format != Format::Gif {
        args.extend(["-af".into(), format!("atempo={vitesse}")]);
    }
    // Son : AAC pour le MP4, Opus pour le WebM, rien pour le GIF.
    match o.format {
        Format::Gif => {}
        _ if !o.son => args.push("-an".into()),
        Format::Webm => args.extend([
            "-c:a".into(),
            "libopus".into(),
            "-b:a".into(),
            "128k".into(),
        ]),
        _ => {
            args.extend(["-c:a".into(), "aac".into(), "-b:a".into()]);
            args.push(q.choix(["192k", "128k", "96k"]).into());
        }
    }
    lancer_ffmpeg(args, sortie)
}

/// Lance ffmpeg vers `sortie` ; un fichier raté est effacé.
fn lancer_ffmpeg(mut args: Vec<String>, sortie: PathBuf) -> Result<PathBuf, String> {
    args.push(sortie.display().to_string());
    let resultat = crate::sortie::commande("ffmpeg")
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg introuvable ({e})"))?;
    if resultat.status.success() && sortie.exists() {
        Ok(sortie)
    } else {
        let _ = std::fs::remove_file(&sortie);
        Err(tf!(
            "Export impossible : {}",
            "Export failed: {}",
            String::from_utf8_lossy(&resultat.stderr).trim()
        ))
    }
}

/// « 01:07.4 »
pub fn temps(t: f64) -> String {
    let t = t.max(0.0);
    format!("{:02}:{:04.1}", (t / 60.0) as u32, t % 60.0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Poignee {
    Debut,
    Fin,
    Position,
}

/// Vitesses proposées.
const VITESSES: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 4.0];

/// Recadrage à la souris : ce qu'on tient (coin opposé fixe, ou toute la zone).
#[derive(Clone, Copy)]
enum Cadrage {
    Coin(Pos2),
    Deplacer { depart: Pos2, origine: Rect },
}

pub enum Action {
    Rien,
    Fermer,
    /// Nouvelle vidéo créée.
    Fini(PathBuf),
    /// Image extraite, à ajouter aux captures.
    Image(RgbaImage),
}

pub struct Montage {
    pub chemin: PathBuf,
    /// 0 tant que la vidéo n'est pas lue.
    duree: f64,
    source: (u32, u32),
    debut: f64,
    fin: f64,
    lecteur: Lecteur,
    /// Prochaine position à montrer (la plus récente demandée).
    cible: Option<f64>,
    vitesse: f64,
    /// Zone gardée, en fractions de l'image (0 à 1).
    zone: Option<Rect>,
    cadrage: Option<Cadrage>,
    bande: Vec<Option<egui::TextureHandle>>,
    bande_rx: Option<Receiver<(usize, RgbaImage)>>,
    export: Option<Receiver<Result<PathBuf, String>>>,
    extraite: Option<Receiver<Option<RgbaImage>>>,
    erreur: Option<String>,
    poignee: Option<Poignee>,
    /// Options d'export (format, qualité…), relues par l'appli à la fermeture.
    pub options: OptionsExport,
}

impl Montage {
    pub fn ouvrir(chemin: &Path, options: OptionsExport) -> Self {
        let mut lecteur = Lecteur::ouvrir(chemin);
        lecteur.pause();
        Self {
            chemin: chemin.to_path_buf(),
            duree: 0.0,
            source: (0, 0),
            debut: 0.0,
            fin: 0.0,
            lecteur,
            cible: None,
            vitesse: 1.0,
            zone: None,
            cadrage: None,
            bande: vec![None; VIGNETTES],
            bande_rx: None,
            export: None,
            extraite: None,
            erreur: None,
            poignee: None,
            options,
        }
    }

    /// Arrête la lecture (fenêtre fermée, autre onglet, capture…).
    pub fn pause(&mut self) {
        if self.lecteur.en_lecture() {
            self.lecteur.pause();
        }
    }

    /// Montre l'image à `t`, en pause.
    fn voir(&mut self, t: f64) {
        self.pause();
        self.cible = Some(t.clamp(0.0, self.duree));
    }

    fn position(&self) -> f64 {
        self.cible.unwrap_or_else(|| self.lecteur.maintenant())
    }

    /// Joue la partie gardée.
    fn basculer(&mut self) {
        if self.lecteur.en_lecture() {
            self.lecteur.pause();
            return;
        }
        let t = self.position();
        self.lecteur.pause();
        self.cible = None;
        let dedans = t >= self.debut - 0.05 && t < self.fin - 0.1;
        self.lecteur.aller(if dedans { t } else { self.debut });
        self.lecteur.lire();
    }

    fn avancer(&mut self, ctx: &egui::Context) {
        self.lecteur.regler(self.vitesse, !self.options.son || self.options.format == Format::Gif);
        self.lecteur.avancer(ctx);
        if self.duree == 0.0 {
            let Some((duree, source)) = self.lecteur.infos() else { return };
            (self.duree, self.fin, self.source) = (duree, duree, source);
            self.bande_rx = Some(vignettes(&self.chemin, duree, ctx));
        }
        if self.lecteur.en_lecture() && self.lecteur.maintenant() >= self.fin {
            self.voir(self.fin);
        }
        // Une image à la fois : ffmpeg finit celle d'avant, puis on saute à la dernière demandée.
        if !self.lecteur.attend_image() {
            if let Some(t) = self.cible.take() {
                self.lecteur.aller(t);
                ctx.request_repaint();
            }
        }
        for (k, image) in self.bande_rx.iter().flat_map(|rx| rx.try_iter()) {
            self.bande[k] = Some(texture(ctx, &image, "montage-bande"));
        }
    }

    fn zone_px(&self) -> Option<[u32; 4]> {
        self.zone.map(|z| zone_pixels(z, self.source))
    }

    fn lancer_export(&mut self, ctx: &egui::Context) {
        self.pause();
        let (tx, rx) = mpsc::channel();
        let partie = Partie { debut: self.debut, fin: self.fin, zone: self.zone_px(), vitesse: self.vitesse };
        let (chemin, duree, options) = (self.chemin.clone(), self.duree, self.options);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(exporter(&chemin, &partie, duree, &options));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        self.export = Some(rx);
        self.erreur = None;
    }

    /// L'image affichée, en taille réelle (et recadrée).
    fn extraire(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (chemin, zone) = (self.chemin.clone(), self.zone_px());
        let t = self.position().min(self.duree - 0.1).max(0.0);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let image = image_a(&chemin, t, 0).map(|i| match zone {
                Some([x, y, l, h]) => image::imageops::crop_imm(&i, x, y, l, h).to_image(),
                None => i,
            });
            let _ = tx.send(image);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        self.extraite = Some(rx);
        self.erreur = None;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let ctx = ui.ctx().clone();
        self.avancer(&ctx);
        let mut action = Action::Rien;

        if let Some(Ok(resultat)) = self.export.as_ref().map(|rx| rx.try_recv()) {
            self.export = None;
            match resultat {
                Ok(chemin) => return Action::Fini(chemin),
                Err(e) => self.erreur = Some(e),
            }
        }
        if let Some(Ok(image)) = self.extraite.as_ref().map(|rx| rx.try_recv()) {
            self.extraite = None;
            match image {
                Some(i) => action = Action::Image(i),
                None => self.erreur = Some(t!("Image impossible à extraire", "Can't extract this frame").to_string()),
            }
        }
        let occupe = self.export.is_some();

        // ── En-tête ──
        ui.horizontal(|ui| {
            if !occupe
                && theme::bouton(ui, Icone::Fermer, None, Genre::Nu)
                    .on_hover_text(t!("Fermer sans exporter", "Close without exporting"))
                    .clicked()
            {
                action = Action::Fermer;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if occupe {
                    ui.label(theme::discret(tf!("Export {} en cours…", "Exporting {}…", self.options.format.court())));
                    ui.spinner();
                } else if self.duree > 0.0
                    && theme::bouton(ui, Icone::Enregistrer, Some(t!("Exporter", "Export")), Genre::Pilule)
                        .on_hover_text(t!("Crée un nouveau fichier ; l'originale est gardée", "Creates a new file; the original is kept"))
                        .clicked()
                {
                    self.lancer_export(&ctx);
                }
                let nom = self.chemin.file_name().unwrap_or_default().to_string_lossy();
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(theme::discret(nom)).truncate());
                });
            });
        });
        ui.add_space(8.0);

        if self.duree == 0.0 {
            let texte = if self.lecteur.infos_lues() {
                t!(
                    "Vidéo illisible (ffmpeg est-il installé ? sudo apt install ffmpeg)",
                    "Can't read this video (is ffmpeg installed? sudo apt install ffmpeg)"
                )
            } else {
                t!("Ouverture…", "Opening…")
            };
            ui.centered_and_justified(|ui| ui.label(theme::discret(texte)));
            return action;
        }

        if !ctx.wants_keyboard_input() {
            let (espace, gauche, droite, grand) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Space),
                    i.key_pressed(egui::Key::ArrowLeft),
                    i.key_pressed(egui::Key::ArrowRight),
                    i.modifiers.shift,
                )
            });
            let pas = if grand { 1.0 } else { 1.0 / 30.0 };
            if espace {
                self.basculer();
            } else if gauche != droite {
                self.voir(self.position() + if droite { pas } else { -pas });
            }
        }

        let zone = ui.available_rect_before_wrap();
        // Fenêtre étroite : les deux rangées de réglages passent sur deux lignes.
        let hauteur_bas = if zone.width() < 690.0 { 268.0 } else { 196.0 };
        let haut = Rect::from_min_max(zone.min, pos2(zone.max.x, (zone.max.y - hauteur_bas).max(zone.min.y + 60.0)));
        self.apercu(ui, haut);
        let bande = Rect::from_min_size(pos2(zone.min.x + 8.0, haut.max.y + 20.0), vec2(zone.width() - 16.0, 52.0));
        self.ligne_de_temps(ui, bande);
        let bas = Rect::from_min_max(pos2(zone.min.x, bande.max.y + 16.0), zone.max);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bas), |ui| {
            ui.spacing_mut().interact_size.y = 34.0; // tout centré sur la même ligne
            self.outils(ui);
            ui.add_space(2.0);
            self.sortie(ui);
            if let Some(e) = &self.erreur {
                ui.label(RichText::new(e).color(Color32::from_rgb(235, 90, 80)));
            }
        });
        if occupe {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        action
    }

    /// L'image, et la zone gardée quand on recadre.
    fn apercu(&mut self, ui: &mut egui::Ui, place: Rect) {
        let taille = vec2(self.source.0 as f32, self.source.1 as f32);
        let s = (place.width() / taille.x).min(place.height() / taille.y);
        let r = Rect::from_center_size(place.center(), taille * s);
        match self.lecteur.image() {
            Some(t) => egui::Image::new(egui::load::SizedTexture::from_handle(t)).rounding(8.0).paint_at(ui, r),
            None => drop(ui.painter().rect_filled(r, 8.0, theme::PANNEAU)),
        }
        // (Un peu plus large que l'image : les coins restent faciles à prendre.)
        let rep = ui.interact(r.expand(8.0), ui.id().with("montage-image"), Sense::click_and_drag());
        let Some(z) = self.zone else {
            if rep.clicked() {
                self.basculer();
            }
            return;
        };
        let ecran = |p: Pos2| r.min + p.to_vec2() * r.size();
        let fraction = |p: Pos2| ((p - r.min) / r.size()).to_pos2().clamp(Pos2::ZERO, pos2(1.0, 1.0));
        let coin_sous = |p: Pos2| {
            let coins = [z.left_top(), z.right_top(), z.right_bottom(), z.left_bottom()];
            let k = coins.iter().position(|c| ecran(*c).distance(p) < 14.0)?;
            Some((k, coins[(k + 2) % 4]))
        };
        let ze = Rect::from_min_max(ecran(z.min).round(), ecran(z.max).round());
        if let Some(p) = rep.hover_pos() {
            ui.ctx().set_cursor_icon(match coin_sous(p) {
                Some((0 | 2, _)) => egui::CursorIcon::ResizeNwSe,
                Some(_) => egui::CursorIcon::ResizeNeSw,
                None if ze.contains(p) => egui::CursorIcon::Move,
                None => egui::CursorIcon::Crosshair,
            });
        }
        if rep.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                self.cadrage = Some(match coin_sous(p) {
                    Some((_, oppose)) => Cadrage::Coin(oppose),
                    None if ze.contains(p) => Cadrage::Deplacer { depart: fraction(p), origine: z },
                    None => Cadrage::Coin(fraction(p)),
                });
            }
        }
        if let (true, Some(p), Some(c)) = (rep.dragged(), rep.interact_pointer_pos(), self.cadrage) {
            let p = fraction(p);
            let nouvelle = match c {
                Cadrage::Coin(oppose) => Rect::from_two_pos(oppose, p),
                Cadrage::Deplacer { depart, origine } => {
                    let d = (p - depart).clamp(-origine.min.to_vec2(), pos2(1.0, 1.0) - origine.max);
                    origine.translate(d)
                }
            };
            if nouvelle.width() > 0.03 && nouvelle.height() > 0.03 {
                self.zone = Some(nouvelle);
            }
        }
        if rep.drag_stopped() {
            self.cadrage = None;
        }

        // Voile autour de la zone gardée, coins ronds comme dans l'éditeur d'images.
        let p = ui.painter();
        let voile = Color32::from_black_alpha(150);
        for v in [
            Rect::from_min_max(r.min, pos2(r.max.x, ze.min.y)),
            Rect::from_min_max(pos2(r.min.x, ze.max.y), r.max),
            Rect::from_min_max(pos2(r.min.x, ze.min.y), pos2(ze.min.x, ze.max.y)),
            Rect::from_min_max(pos2(ze.max.x, ze.min.y), pos2(r.max.x, ze.max.y)),
        ] {
            p.rect_filled(v, 0.0, voile);
        }
        let trait_ = Stroke::new(1.5_f32, theme::accent());
        p.rect_stroke(ze, 0.0, trait_);
        for c in [ze.left_top(), ze.right_top(), ze.right_bottom(), ze.left_bottom()] {
            p.circle(c, 6.0, Color32::WHITE, trait_);
        }
    }

    /// Bande de vignettes, poignées de début et de fin, tête de lecture.
    fn ligne_de_temps(&mut self, ui: &mut egui::Ui, bande: Rect) {
        let duree = self.duree;
        let x_de = |t: f64| bande.min.x + (t / duree) as f32 * bande.width();
        let t_de = |x: f32| ((x - bande.min.x) / bande.width()).clamp(0.0, 1.0) as f64 * duree;

        let rep = ui.interact(
            bande.expand2(vec2(10.0, 10.0)),
            ui.id().with("bande-montage"),
            Sense::click_and_drag(),
        );
        let (xd, xf) = (x_de(self.debut), x_de(self.fin));
        if let Some(p) = rep.hover_pos() {
            let pres = (p.x - xd).abs() <= 12.0 || (p.x - xf).abs() <= 12.0;
            ui.ctx().set_cursor_icon(if pres {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::PointingHand
            });
        }
        if rep.drag_started() {
            if let Some(p) = ui.input(|i| i.pointer.press_origin()) {
                self.poignee = Some(if (p.x - xd).abs() <= 12.0 {
                    Poignee::Debut
                } else if (p.x - xf).abs() <= 12.0 {
                    Poignee::Fin
                } else {
                    Poignee::Position
                });
            }
        }
        if let (true, Some(p), Some(poignee)) = (rep.dragged(), rep.interact_pointer_pos(), self.poignee) {
            let t = t_de(p.x);
            match poignee {
                Poignee::Debut => {
                    self.debut = t.min(self.fin - DUREE_MIN).max(0.0);
                    self.voir(self.debut);
                }
                Poignee::Fin => {
                    self.fin = t.max(self.debut + DUREE_MIN).min(duree);
                    self.voir(self.fin);
                }
                Poignee::Position => self.voir(t),
            }
        }
        if rep.drag_stopped() {
            self.poignee = None;
        }
        if let (true, Some(p)) = (rep.clicked(), rep.interact_pointer_pos()) {
            self.voir(t_de(p.x));
        }

        let (xd, xf, xp) = (x_de(self.debut), x_de(self.fin), x_de(self.position()));
        let p = ui.painter();
        p.rect_filled(bande, 8.0, theme::PANNEAU);
        let largeur = bande.width() / VIGNETTES as f32;
        for (k, case) in self.bande.iter().enumerate() {
            let r = Rect::from_min_size(pos2(bande.min.x + k as f32 * largeur, bande.min.y), vec2(largeur, bande.height()));
            if let Some(t) = case {
                p.image(t.id(), r, uv_couvrant(t.size_vec2(), r.size()), Color32::WHITE);
            }
        }
        let voile = Color32::from_black_alpha(180);
        p.rect_filled(Rect::from_min_max(bande.min, pos2(xd, bande.max.y)), 0.0, voile);
        p.rect_filled(Rect::from_min_max(pos2(xf, bande.min.y), bande.max), 0.0, voile);
        let gardee = Rect::from_min_max(pos2(xd, bande.min.y), pos2(xf, bande.max.y));
        p.rect_stroke(gardee.expand(1.0), 4.0, Stroke::new(2.0_f32, theme::accent()));
        for x in [xd, xf] {
            let poignee = Rect::from_center_size(pos2(x, bande.center().y), vec2(10.0, bande.height() + 4.0));
            p.rect_filled(poignee, 5.0, theme::accent());
            p.vline(x, bande.center().y - 7.0..=bande.center().y + 7.0, Stroke::new(1.5_f32, Color32::WHITE));
        }
        p.vline(xp, bande.min.y - 8.0..=bande.max.y + 4.0, Stroke::new(2.0_f32, Color32::WHITE));
        p.circle_filled(pos2(xp, bande.min.y - 8.0), 5.0, Color32::WHITE);
    }

    /// Lecture et retouches.
    fn outils(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            theme::sans_boites(ui);
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 8.0;
            let icone = if self.lecteur.en_lecture() { Icone::Pause } else { Icone::Lire };
            if theme::bouton(ui, icone, None, Genre::Pilule)
                .on_hover_text(t!("Lire la partie gardée (Espace) · ← → image par image", "Play the kept part (Space) · ← → frame by frame"))
                .clicked()
            {
                self.basculer();
            }
            ui.add_space(8.0);
            // (Largeur fixe : les boutons ne bougent pas pendant la lecture.)
            let temps = format!("{} / {}", temps(self.position()), temps(self.duree));
            ui.add_sized([118.0, 34.0], egui::Label::new(RichText::new(temps).color(theme::TEXTE)));
            ui.add_space(8.0);
            if ui
                .button(t!("Début ici", "Start here"))
                .on_hover_text(t!("Place le début sur l'image affichée", "Sets the start at the current frame"))
                .clicked()
            {
                self.debut = self.position().min(self.fin - DUREE_MIN).max(0.0);
            }
            if ui
                .button(t!("Fin ici", "End here"))
                .on_hover_text(t!("Place la fin sur l'image affichée", "Sets the end at the current frame"))
                .clicked()
            {
                self.fin = self.position().max(self.debut + DUREE_MIN).min(self.duree);
            }
            let genre = if self.zone.is_some() { Genre::Choisi } else { Genre::Nu };
            if theme::bouton(ui, Icone::Recadrer, Some(t!("Recadrer", "Crop")), genre)
                .on_hover_text(t!("Garder seulement une zone de l'image", "Keep only an area of the picture"))
                .clicked()
            {
                self.zone = match self.zone {
                    Some(_) => None,
                    None => Some(Rect::from_min_max(pos2(0.1, 0.1), pos2(0.9, 0.9))),
                };
            }
            if theme::bouton(ui, Icone::Galerie, Some(t!("Extraire l'image", "Extract frame")), Genre::Nu)
                .on_hover_text(t!("Ajoute l'image affichée à tes captures", "Adds the current frame to your screenshots"))
                .clicked()
                && self.extraite.is_none()
            {
                self.extraire(&ctx);
            }
            let nom = |v: f64| format!("{v}×").replace('.', t!(",", "."));
            liste(ui, "vitesse", t!("Vitesse", "Speed"), &VITESSES, &mut self.vitesse, nom);
        });
    }

    /// Le fichier créé : format, qualité, taille, cadence, son.
    fn sortie(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            theme::sans_boites(ui);
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 8.0;
            let gif = self.options.format == Format::Gif;
            let o = &mut self.options;
            liste(ui, "format", "Format", &Format::TOUS, &mut o.format, |f| f.nom().to_string());
            liste(ui, "qualite", t!("Qualité", "Quality"), &Qualite::TOUTES, &mut o.qualite, |q| q.nom().to_string());
            liste(ui, "hauteur", t!("Taille", "Size"), &RESOLUTIONS, &mut o.hauteur, |h| match h {
                0 => t!("Originale", "Original").to_string(),
                h => format!("{h}p"),
            });
            liste(ui, "ips", t!("Images/s", "Frames/s"), &IPS, &mut o.ips, |n| match n {
                0 if gif => "12 (auto)".to_string(),
                0 => t!("Originales", "Original").to_string(),
                n => n.to_string(),
            });
            if !gif {
                let genre = if o.son { Genre::Choisi } else { Genre::Nu };
                if theme::bouton(ui, Icone::Son, Some(t!("Son", "Sound")), genre)
                    .on_hover_text(t!("Garder le son de la vidéo", "Keep the sound"))
                    .clicked()
                {
                    o.son = !o.son;
                }
            }
        });
        let [_, _, l, h] = self.zone_px().unwrap_or([0, 0, self.source.0, self.source.1]);
        ui.label(theme::discret(tf!(
            "Gardé : {} sur {} · {l} × {h} px",
            "Kept: {} of {} · {l} × {h} px",
            temps((self.fin - self.debut) / self.vitesse),
            temps(self.duree)
        )));
    }
}

/// Liste déroulante sans boîte, précédée de son nom.
fn liste<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id: &str,
    titre: &str,
    valeurs: &[T],
    choix: &mut T,
    nom: impl Fn(T) -> String,
) {
    // Le nom et sa valeur restent ensemble : à la ligne s'il manque de la place.
    if ui.available_size_before_wrap().x < 160.0 {
        ui.end_row();
    }
    ui.add_space(8.0);
    ui.label(theme::discret(titre));
    egui::ComboBox::from_id_salt(("montage", id))
        .width(0.0)
        .height(320.0)
        // « MP4 (H.264) — compatible partout » : l'explication reste dans la liste.
        .selected_text(nom(*choix).split(" — ").next().unwrap_or_default())
        .show_ui(ui, |ui| {
            for v in valeurs {
                ui.selectable_value(choix, *v, nom(*v));
            }
        });
}

/// Bande de vignettes, calculée une fois dans un fil.
fn vignettes(mp4: &Path, duree: f64, ctx: &egui::Context) -> Receiver<(usize, RgbaImage)> {
    let (tx, rx) = mpsc::channel();
    let (mp4, ctx) = (mp4.to_path_buf(), ctx.clone());
    std::thread::spawn(move || {
        for k in 0..VIGNETTES {
            let t = duree * (k as f64 + 0.5) / VIGNETTES as f64;
            if let Some(image) = image_a(&mp4, t, 160) {
                if tx.send((k, image)).is_err() {
                    break;
                }
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        }
    });
    rx
}

/// Coordonnées de texture pour remplir `case` sans déformer l'image (recadrage).
fn uv_couvrant(image: egui::Vec2, case: egui::Vec2) -> Rect {
    let ri = image.x / image.y.max(1.0);
    let rc = case.x / case.y.max(1.0);
    if ri > rc {
        let l = rc / ri;
        Rect::from_min_max(pos2((1.0 - l) / 2.0, 0.0), pos2((1.0 + l) / 2.0, 1.0))
    } else {
        let h = ri / rc;
        Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
    }
}

fn texture(ctx: &egui::Context, image: &RgbaImage, nom: &str) -> egui::TextureHandle {
    let taille = [image.width() as usize, image.height() as usize];
    ctx.load_texture(
        nom,
        egui::ColorImage::from_rgba_unmultiplied(taille, image.as_raw()),
        egui::TextureOptions::LINEAR,
    )
}
