//! Éditeur vidéo simple : couper le début et la fin.
//!
//! - Grand aperçu de l'image à l'endroit choisi (extrait par ffmpeg).
//! - Bande de vignettes de toute la vidéo, avec deux poignées (début, fin)
//!   et une tête de lecture.
//! - « Aperçu » joue la partie gardée (ffplay).
//! - « Exporter » crée un nouveau fichier (MP4, WebM ou GIF) avec les
//!   options choisies : qualité, taille, images/s, son.

use crate::icones::Icone;
use crate::theme::{self, Genre};
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke};
use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{self, Receiver, Sender};

const VIGNETTES: usize = 10;
/// Durée minimale gardée, en secondes.
const DUREE_MIN: f64 = 0.3;

/// Durée d'une vidéo, en secondes.
pub fn duree(mp4: &Path) -> Option<f64> {
    infos(mp4).0
}

/// Durée (secondes) et taille de l'image d'une vidéo, lues dans ce
/// qu'affiche `ffmpeg -i` : pas besoin de ffprobe (absent de certaines
/// installations ; le lecteur et le montage ne marchaient plus).
pub fn infos(mp4: &Path) -> (Option<f64>, Option<(u32, u32)>) {
    let Ok(sortie) = crate::sortie::commande("ffmpeg").args(["-hide_banner", "-i"]).arg(mp4).output() else {
        return (None, None);
    };
    lire_infos(&String::from_utf8_lossy(&sortie.stderr))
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
            let sortie = exporter(&mp4, 2.0, 5.0, total, &o).unwrap_or_else(|e| panic!("{format:?} : {e}"));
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
        let a = exporter(&mp4, 0.0, total, total, &o).unwrap();
        let b = exporter(&mp4, 0.0, total, total, &o).unwrap();
        assert!(a.ends_with("video_export.mp4") && b.ends_with("video_export_2.mp4"), "{a:?} {b:?}");
        assert!((infos(&a).0.unwrap() - total).abs() < 0.25);
        // Plus petit en 720p léger.
        let o = OptionsExport { hauteur: 720, qualite: Qualite::Legere, ..Default::default() };
        let c = exporter(&mp4, 2.0, 5.0, total, &o).unwrap();
        assert_eq!(infos(&c).1.map(|t| t.1), Some(720.min(h)));
    }
}

/// L'image de la vidéo à l'instant `t` (secondes).
pub fn image_a(mp4: &Path, t: f64, largeur: u32) -> Option<RgbaImage> {
    let sortie = crate::sortie::commande("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{t:.3}"), "-i"])
        .arg(mp4)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={largeur}:-2"),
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

/// Exporte la partie [debut, fin] de la vidéo avec les options choisies.
pub fn exporter(
    mp4: &Path,
    debut: f64,
    fin: f64,
    duree_totale: f64,
    o: &OptionsExport,
) -> Result<PathBuf, String> {
    let coupee = debut > 0.05 || fin < duree_totale - 0.05;
    let suffixe = if coupee { "coupee" } else { "export" };
    let sortie = nom_sortie(mp4, suffixe, o.format.extension());
    exporter_vers(mp4, debut, fin, o, sortie)
}

/// Comme `exporter`, mais vers un chemin imposé (écrasé s'il existe).
/// `fin` infinie : jusqu'au bout de la vidéo.
pub(crate) fn exporter_vers(
    mp4: &Path,
    debut: f64,
    fin: f64,
    o: &OptionsExport,
    sortie: PathBuf,
) -> Result<PathBuf, String> {
    let mut args: Vec<String> = vec!["-y".into(), "-v".into(), "error".into()];
    if debut > 0.0 {
        args.extend(["-ss".into(), format!("{debut:.3}")]);
    }
    args.extend(["-i".into(), mp4.display().to_string()]);
    if fin.is_finite() {
        args.extend(["-t".into(), format!("{:.3}", (fin - debut).max(DUREE_MIN))]);
    }

    // Filtres image : cadence, puis taille.
    let mut filtres: Vec<String> = Vec::new();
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

pub enum Action {
    Rien,
    Fermer,
    /// Vidéo coupée créée.
    Fini(PathBuf),
}

pub struct Montage {
    pub chemin: PathBuf,
    duree: f64,
    debut: f64,
    fin: f64,
    position: f64,
    apercu: Option<egui::TextureHandle>,
    bande: Vec<Option<egui::TextureHandle>>,
    demandes: Sender<f64>,
    images: Receiver<(f64, RgbaImage)>,
    bande_rx: Receiver<(usize, RgbaImage)>,
    coupe: Option<Receiver<Result<PathBuf, String>>>,
    erreur: Option<String>,
    poignee: Option<Poignee>,
    /// Options d'export (format, qualité…), relues par l'appli à la fermeture.
    pub options: OptionsExport,
}

impl Montage {
    pub fn ouvrir(
        chemin: &Path,
        ctx: &egui::Context,
        options: OptionsExport,
    ) -> Result<Self, String> {
        let duree = duree(chemin).filter(|d| *d > 0.0).ok_or_else(|| {
            t!(
                "Durée de la vidéo illisible (ffmpeg est-il installé ? sudo apt install ffmpeg)",
                "Can't read the video length (is ffmpeg installed? sudo apt install ffmpeg)"
            )
            .to_string()
        })?;

        // Aperçu : un fil qui extrait toujours l'image la plus récemment demandée.
        let (tx_demandes, rx_demandes) = mpsc::channel::<f64>();
        let (tx_images, rx_images) = mpsc::channel();
        {
            let chemin = chemin.to_path_buf();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                while let Ok(mut t) = rx_demandes.recv() {
                    while let Ok(plus_recent) = rx_demandes.try_recv() {
                        t = plus_recent;
                    }
                    if let Some(image) = image_a(&chemin, t, 960) {
                        if tx_images.send((t, image)).is_err() {
                            break;
                        }
                        ctx.request_repaint_of(egui::ViewportId::ROOT);
                    }
                }
            });
        }

        // Bande de vignettes, calculée une fois.
        let (tx_bande, rx_bande) = mpsc::channel();
        {
            let chemin = chemin.to_path_buf();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                for k in 0..VIGNETTES {
                    let t = duree * (k as f64 + 0.5) / VIGNETTES as f64;
                    if let Some(image) = image_a(&chemin, t, 160) {
                        if tx_bande.send((k, image)).is_err() {
                            break;
                        }
                        ctx.request_repaint_of(egui::ViewportId::ROOT);
                    }
                }
            });
        }

        let _ = tx_demandes.send(0.0);
        Ok(Self {
            chemin: chemin.to_path_buf(),
            duree,
            debut: 0.0,
            fin: duree,
            position: 0.0,
            apercu: None,
            bande: vec![None; VIGNETTES],
            demandes: tx_demandes,
            images: rx_images,
            bande_rx: rx_bande,
            coupe: None,
            erreur: None,
            poignee: None,
            options,
        })
    }

    fn voir(&mut self, t: f64) {
        self.position = t.clamp(0.0, self.duree);
        let _ = self.demandes.send(self.position);
    }

    fn recevoir(&mut self, ctx: &egui::Context) {
        let images: Vec<(f64, RgbaImage)> = self.images.try_iter().collect();
        if let Some((_, image)) = images.into_iter().last() {
            self.apercu = Some(texture(ctx, &image, "montage-apercu"));
        }
        let vignettes: Vec<(usize, RgbaImage)> = self.bande_rx.try_iter().collect();
        for (k, image) in vignettes {
            if let Some(case) = self.bande.get_mut(k) {
                *case = Some(texture(ctx, &image, "montage-bande"));
            }
        }
    }

    fn lancer_coupe(&mut self, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let (chemin, debut, fin) = (self.chemin.clone(), self.debut, self.fin);
        let (duree, options) = (self.duree, self.options);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(exporter(&chemin, debut, fin, duree, &options));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        self.coupe = Some(rx);
        self.erreur = None;
    }

    fn apercu_selection(&self) {
        let lancement = crate::sortie::commande("ffplay")
            .args([
                "-autoexit",
                "-loglevel",
                "quiet",
                "-window_title",
                t!("Capto – aperçu de la coupe", "Capto – trim preview"),
                "-ss",
                &format!("{:.3}", self.debut),
                "-t",
                &format!("{:.3}", self.fin - self.debut),
            ])
            .arg(&self.chemin)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let _ = lancement;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Action {
        let ctx = ui.ctx().clone();
        self.recevoir(&ctx);

        // Coupe terminée ?
        if let Some(rx) = &self.coupe {
            if let Ok(resultat) = rx.try_recv() {
                self.coupe = None;
                match resultat {
                    Ok(chemin) => return Action::Fini(chemin),
                    Err(e) => self.erreur = Some(e),
                }
            }
        }
        let en_coupe = self.coupe.is_some();
        let mut action = Action::Rien;
        let mut coupe_demandee = false;

        // ── En-tête : titre, puis actions (de gauche à droite, toujours visibles) ──
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t!("Couper et exporter", "Trim and export"))
                    .size(18.0)
                    .strong()
                    .color(theme::TEXTE),
            );
            ui.label(theme::discret(
                self.chemin
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
            ));
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if en_coupe {
                ui.spinner();
                ui.label(theme::discret(tf!(
                    "Export {} en cours…",
                    "Exporting {}…",
                    self.options.format.court()
                )));
            } else {
                if theme::bouton(ui, Icone::Enregistrer, Some(t!("Exporter", "Export")), Genre::Principal)
                    .on_hover_text(t!("Crée un nouveau fichier ; l'originale est gardée", "Creates a new file; the original is kept"))
                    .clicked()
                {
                    coupe_demandee = true;
                }
                if theme::bouton(ui, Icone::Lire, Some(t!("Aperçu", "Preview")), Genre::Normal)
                    .on_hover_text(t!("Joue seulement la partie gardée", "Plays only the kept part"))
                    .clicked()
                {
                    self.apercu_selection();
                }
                if theme::bouton(ui, Icone::Fermer, Some(t!("Annuler", "Cancel")), Genre::Normal).clicked() {
                    action = Action::Fermer;
                }
            }
        });
        ui.add_space(8.0);

        // ── Aperçu ──
        let zone = ui.available_rect_before_wrap();
        let hauteur_bas = 230.0;
        let zone_image = Rect::from_min_max(
            zone.min,
            pos2(
                zone.max.x,
                (zone.max.y - hauteur_bas).max(zone.min.y + 60.0),
            ),
        );
        match &self.apercu {
            Some(t) => {
                let taille = t.size_vec2();
                let s = (zone_image.width() / taille.x).min(zone_image.height() / taille.y);
                let r = Rect::from_center_size(zone_image.center(), taille * s);
                egui::Image::new(egui::load::SizedTexture::from_handle(t))
                    .rounding(8.0)
                    .paint_at(ui, r);
            }
            None => {
                ui.painter()
                    .rect_filled(zone_image.shrink(40.0), 8.0, theme::CARTE);
            }
        }

        // ── Bande de vignettes + poignées ──
        let bande = Rect::from_min_size(
            pos2(zone.min.x + 8.0, zone_image.max.y + 18.0),
            vec2(zone.width() - 16.0, 56.0),
        );
        let duree = self.duree;
        let x_de = |t: f64| bande.min.x + (t / duree) as f32 * bande.width();
        let t_de = |x: f32| ((x - bande.min.x) / bande.width()).clamp(0.0, 1.0) as f64 * duree;

        let peintre = ui.painter().clone();
        peintre.rect_filled(bande, 6.0, theme::FOND);
        let largeur_case = bande.width() / VIGNETTES as f32;
        for (k, case) in self.bande.iter().enumerate() {
            let r = Rect::from_min_size(
                pos2(bande.min.x + k as f32 * largeur_case, bande.min.y),
                vec2(largeur_case, bande.height()),
            );
            match case {
                Some(t) => {
                    peintre.image(
                        t.id(),
                        r,
                        uv_couvrant(t.size_vec2(), r.size()),
                        Color32::WHITE,
                    );
                }
                None => {
                    peintre.rect_filled(r.shrink(1.0), 2.0, theme::CARTE);
                }
            }
        }
        let (xd, xf) = (x_de(self.debut), x_de(self.fin));
        let voile = Color32::from_black_alpha(170);
        peintre.rect_filled(
            Rect::from_min_max(bande.min, pos2(xd, bande.max.y)),
            0.0,
            voile,
        );
        peintre.rect_filled(
            Rect::from_min_max(pos2(xf, bande.min.y), bande.max),
            0.0,
            voile,
        );
        let gardee = Rect::from_min_max(pos2(xd, bande.min.y), pos2(xf, bande.max.y));
        peintre.rect_stroke(gardee.expand(1.0), 4.0, Stroke::new(2.5_f32, theme::accent()));
        for x in [xd, xf] {
            let poignee = Rect::from_center_size(
                pos2(x, bande.center().y),
                vec2(12.0, bande.height() + 10.0),
            );
            peintre.rect_filled(poignee, 4.0, theme::accent());
            for dy in [-6.0, 0.0, 6.0] {
                peintre.line_segment(
                    [
                        pos2(x - 2.5, bande.center().y + dy),
                        pos2(x + 2.5, bande.center().y + dy),
                    ],
                    Stroke::new(1.5_f32, Color32::WHITE),
                );
            }
        }
        let xp = x_de(self.position);
        peintre.line_segment(
            [pos2(xp, bande.min.y - 8.0), pos2(xp, bande.max.y + 8.0)],
            Stroke::new(2.0_f32, Color32::WHITE),
        );
        peintre.circle_filled(pos2(xp, bande.min.y - 8.0), 4.0, Color32::WHITE);

        let rep = ui.interact(
            bande.expand2(vec2(10.0, 8.0)),
            ui.id().with("bande-montage"),
            Sense::click_and_drag(),
        );
        if let Some(p) = rep.hover_pos() {
            let pres = (p.x - xd).abs() <= 12.0 || (p.x - xf).abs() <= 12.0;
            ctx.set_cursor_icon(if pres {
                egui::CursorIcon::ResizeHorizontal
            } else {
                egui::CursorIcon::PointingHand
            });
        }
        if rep.drag_started() {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
                self.poignee = Some(if (p.x - xd).abs() <= 12.0 {
                    Poignee::Debut
                } else if (p.x - xf).abs() <= 12.0 {
                    Poignee::Fin
                } else {
                    Poignee::Position
                });
            }
        }
        if rep.dragged() {
            if let (Some(p), Some(poignee)) = (rep.interact_pointer_pos(), self.poignee) {
                let t = t_de(p.x);
                match poignee {
                    Poignee::Debut => {
                        self.debut = t.min(self.fin - DUREE_MIN).max(0.0);
                        self.voir(self.debut);
                    }
                    Poignee::Fin => {
                        self.fin = t.max(self.debut + DUREE_MIN).min(self.duree);
                        self.voir(self.fin);
                    }
                    Poignee::Position => self.voir(t),
                }
            }
        }
        if rep.drag_stopped() {
            self.poignee = None;
        }
        if rep.clicked() {
            if let Some(p) = rep.interact_pointer_pos() {
                self.voir(t_de(p.x));
            }
        }

        // ── Options d'export (encadré), puis infos ──
        let bas = Rect::from_min_max(pos2(zone.min.x, bande.max.y + 14.0), zone.max);
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bas), |ui| {
            egui::Frame::none()
                .fill(theme::CARTE)
                .rounding(10.0)
                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        let o = &mut self.options;
                        ui.label(RichText::new(t!("Rendu", "Output")).strong().color(theme::TEXTE));
                        ui.add_space(6.0);
                        ui.label(theme::discret("Format"));
                        egui::ComboBox::from_id_salt("export-format")
                            .width(230.0)
                            .selected_text(o.format.nom())
                            .show_ui(ui, |ui| {
                                for f in Format::TOUS {
                                    ui.selectable_value(&mut o.format, f, f.nom());
                                }
                            });
                        ui.label(theme::discret(t!("Qualité", "Quality")));
                        egui::ComboBox::from_id_salt("export-qualite")
                            .width(90.0)
                            .selected_text(o.qualite.nom())
                            .show_ui(ui, |ui| {
                                for q in Qualite::TOUTES {
                                    ui.selectable_value(&mut o.qualite, q, q.nom());
                                }
                            });
                        ui.label(theme::discret(t!("Taille", "Size")));
                        let nom_hauteur = |h: u32| {
                            if h == 0 {
                                t!("Originale", "Original").to_string()
                            } else {
                                format!("{h}p")
                            }
                        };
                        egui::ComboBox::from_id_salt("export-hauteur")
                            .width(90.0)
                            .selected_text(nom_hauteur(o.hauteur))
                            .show_ui(ui, |ui| {
                                for h in RESOLUTIONS {
                                    ui.selectable_value(&mut o.hauteur, h, nom_hauteur(h));
                                }
                            });
                        ui.label(theme::discret(t!("Images/s", "Frames/s")));
                        let gif = o.format == Format::Gif;
                        let nom_ips = |n: u32| {
                            if n == 0 {
                                if gif {
                                    "12 (auto)".to_string()
                                } else {
                                    t!("Originales", "Original").to_string()
                                }
                            } else {
                                n.to_string()
                            }
                        };
                        egui::ComboBox::from_id_salt("export-ips")
                            .width(90.0)
                            .selected_text(nom_ips(o.ips))
                            .show_ui(ui, |ui| {
                                for n in IPS {
                                    ui.selectable_value(&mut o.ips, n, nom_ips(n));
                                }
                            });
                        ui.add_enabled(!gif, egui::Checkbox::new(&mut o.son, t!("Son", "Sound")))
                            .on_disabled_hover_text(t!("Un GIF n'a pas de son", "A GIF has no sound"));
                    });
                });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(t!("Début ici", "Start here"))
                    .on_hover_text(t!("Place le début sur l'image affichée", "Sets the start at the current frame"))
                    .clicked()
                {
                    self.debut = self.position.min(self.fin - DUREE_MIN).max(0.0);
                }
                if ui
                    .button(t!("Fin ici", "End here"))
                    .on_hover_text(t!("Place la fin sur l'image affichée", "Sets the end at the current frame"))
                    .clicked()
                {
                    self.fin = self.position.max(self.debut + DUREE_MIN).min(self.duree);
                }
                ui.add_space(10.0);
                ui.label(RichText::new(tf!("Début {}", "Start {}", temps(self.debut))).color(theme::TEXTE));
                ui.label(theme::discret("·"));
                ui.label(RichText::new(tf!("Fin {}", "End {}", temps(self.fin))).color(theme::TEXTE));
                ui.label(theme::discret("·"));
                ui.label(
                    RichText::new(tf!(
                        "Gardé {:.1} s sur {:.1} s",
                        "Kept {:.1} s of {:.1} s",
                        self.fin - self.debut,
                        self.duree
                    ))
                    .color(theme::accent_clair()),
                );
                ui.label(theme::discret(tf!(
                    "· Image : {}",
                    "· Frame: {}",
                    temps(self.position)
                )));
            });
            if let Some(e) = &self.erreur {
                ui.label(RichText::new(e).color(Color32::from_rgb(235, 90, 80)));
            }
        });

        if coupe_demandee {
            self.lancer_coupe(&ctx);
        }
        if self.coupe.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        action
    }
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
