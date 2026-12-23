//! Lecteur vidéo intégré à l'onglet Vidéos : lecture / pause, barre de
//! progression, son, plein écran.
//!
//! Sans bibliothèque en plus : `ffmpeg` décode les images (RGBA brutes,
//! 30 images/s) dans un fil, et `ffplay -nodisp` joue le son. Pause et
//! déplacement arrêtent les deux, puis les relancent à la nouvelle position
//! (shortcut : image et son partent ensemble mais ne se resynchronisent pas ;
//! un décalage peut apparaître sur une très longue vidéo).

use crate::icones::Icone;
use crate::theme;
use eframe::egui::{self, vec2, Color32, Rect, Sense};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

const IPS: f64 = 30.0;
/// Largeur décodée au plus (l'aperçu n'a pas besoin de plus).
const LARGEUR_MAX: u32 = 1280;

/// Taille décodée : au plus LARGEUR_MAX de large, dimensions paires (ffmpeg).
fn taille_decodee((w, h): (u32, u32)) -> (u32, u32) {
    let l = w.min(LARGEUR_MAX).max(2) & !1;
    let h = ((h as f64 * l as f64 / w.max(1) as f64).round() as u32).max(2) & !1;
    (l, h)
}

/// Un ffmpeg qui décode à partir de `depart` ; ses images arrivent par `rx`.
struct Flux {
    enfant: Child,
    rx: Receiver<(f64, egui::ColorImage)>,
}

impl Flux {
    fn lancer(mp4: &Path, depart: f64, (l, h): (u32, u32), vitesse: f64) -> Option<Self> {
        // En accéléré : moins d'images décodées, l'affichage reste à 30 par seconde.
        let pas = vitesse.max(1.0) / IPS;
        let mut enfant = crate::sortie::commande("ffmpeg")
            .args(["-v", "error", "-ss", &format!("{depart:.3}"), "-i"])
            .arg(mp4)
            .args(["-an", "-vf", &format!("fps={},scale={l}:{h}", 1.0 / pas), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut sortie = enfant.stdout.take()?;
        // Quelques images d'avance au plus : ffmpeg attend qu'on les affiche.
        let (tx, rx) = mpsc::sync_channel(4);
        std::thread::spawn(move || {
            let mut octets = vec![0u8; (l * h * 4) as usize];
            for n in 0.. {
                if sortie.read_exact(&mut octets).is_err() {
                    break;
                }
                let image = egui::ColorImage::from_rgba_unmultiplied([l as usize, h as usize], &octets);
                if tx.send((depart + n as f64 * pas, image)).is_err() {
                    break;
                }
            }
        });
        Some(Self { enfant, rx })
    }
}

impl Drop for Flux {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

struct Son(Child);

impl Son {
    fn lancer(mp4: &Path, depart: f64, vitesse: f64) -> Option<Self> {
        crate::sortie::commande("ffplay")
            .args(["-nodisp", "-vn", "-autoexit", "-loglevel", "quiet", "-ss", &format!("{depart:.3}")])
            .args(["-af", &format!("atempo={vitesse}")])
            .arg(mp4)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .map(Son)
    }
}

impl Drop for Son {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Windows réveille les programmes par pas de ~15,6 ms : trop grossier pour
/// 30 images/s (à-coups). Le temps que le lecteur existe, pas de 1 ms
/// (ce que font les lecteurs vidéo ; rendu à la fermeture).
fn minuterie_precise(oui: bool) {
    #[cfg(windows)]
    {
        #[link(name = "winmm")]
        extern "system" {
            fn timeBeginPeriod(ms: u32) -> u32;
            fn timeEndPeriod(ms: u32) -> u32;
        }
        unsafe {
            if oui {
                timeBeginPeriod(1);
            } else {
                timeEndPeriod(1);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = oui;
}

impl Drop for Lecteur {
    fn drop(&mut self) {
        minuterie_precise(false);
    }
}

pub struct Lecteur {
    pub chemin: PathBuf,
    duree: f64,
    /// Taille décodée ; None tant que `infos` n'a pas répondu (ou vidéo illisible).
    taille: Option<(u32, u32)>,
    /// Taille réelle de la vidéo.
    source: Option<(u32, u32)>,
    vitesse: f64,
    muet: bool,
    /// Durée et taille lues dans un fil (`ffmpeg -i` prend ~0,45 s : l'interface gelait).
    infos: Option<Receiver<(Option<f64>, Option<(u32, u32)>)>>,
    /// Position (s) au dernier départ ou à la pause.
    position: f64,
    /// En lecture (même si la première image n'est pas encore là).
    joue: bool,
    /// Depuis quand l'horloge tourne : dès la première image reçue (ffmpeg met
    /// ~0,4 s à démarrer ; partie au clic, l'horloge sautait des images).
    depart: Option<Instant>,
    flux: Option<Flux>,
    son: Option<Son>,
    /// La prochaine image décodée, pas encore à l'heure.
    suivante: Option<(f64, egui::ColorImage)>,
    image: Option<egui::TextureHandle>,
    /// Position montrée pendant qu'on glisse la tête de lecture.
    glisse: Option<f64>,
    pub plein_ecran: bool,
}

impl Lecteur {
    /// Ouvre `mp4` et le lit depuis le début.
    pub fn ouvrir(mp4: &Path) -> Self {
        let (tx, rx) = mpsc::channel();
        let chemin = mp4.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(crate::montage::infos(&chemin));
        });
        let mut l = Self {
            chemin: mp4.to_path_buf(),
            duree: 0.0,
            taille: None,
            source: None,
            vitesse: 1.0,
            muet: false,
            infos: Some(rx),
            position: 0.0,
            joue: false,
            depart: None,
            flux: None,
            son: None,
            suivante: None,
            image: None,
            glisse: None,
            plein_ecran: false,
        };
        minuterie_precise(true);
        l.lire();
        l
    }

    /// Durée et taille réelle, dès qu'elles sont connues.
    pub fn infos(&self) -> Option<(f64, (u32, u32))> {
        Some((self.duree, self.source?)).filter(|(d, _)| *d > 0.0)
    }

    /// `ffmpeg -i` a répondu (même si la vidéo est illisible).
    pub fn infos_lues(&self) -> bool {
        self.infos.is_none()
    }

    pub fn image(&self) -> Option<&egui::TextureHandle> {
        self.image.as_ref()
    }

    /// En pause, l'image demandée par `aller` n'est pas encore là.
    pub fn attend_image(&self) -> bool {
        !self.joue && self.flux.is_some()
    }

    /// Change la vitesse et le son, sans arrêter la lecture.
    pub fn regler(&mut self, vitesse: f64, muet: bool) {
        if (vitesse, muet) == (self.vitesse, self.muet) {
            return;
        }
        let lecture = self.joue;
        if lecture {
            self.pause();
        }
        (self.vitesse, self.muet) = (vitesse, muet);
        if lecture {
            self.lire();
        }
    }

    pub fn maintenant(&self) -> f64 {
        let t = self.position + self.depart.map_or(0.0, |d| d.elapsed().as_secs_f64() * self.vitesse);
        t.min(self.duree.max(0.0))
    }

    pub fn en_lecture(&self) -> bool {
        self.joue
    }

    pub fn lire(&mut self) {
        if self.position >= self.duree - 0.05 {
            self.position = 0.0; // relire depuis le début
        }
        self.suivante = None;
        self.flux = self.decoder();
        if self.taille.is_some() && !self.muet {
            self.son = Son::lancer(&self.chemin, self.position, self.vitesse);
        }
        self.joue = true;
        self.depart = None;
    }

    pub fn pause(&mut self) {
        self.position = self.maintenant();
        self.joue = false;
        self.depart = None;
        self.flux = None;
        self.son = None;
        self.suivante = None;
    }

    fn basculer(&mut self) {
        if self.en_lecture() {
            self.pause();
        } else {
            self.lire();
        }
    }

    /// Va à `t` (s). En pause : décode juste l'image de cet instant.
    pub fn aller(&mut self, t: f64) {
        let lecture = self.en_lecture();
        self.pause();
        self.position = t.clamp(0.0, self.duree.max(0.0));
        if lecture {
            self.lire();
        } else {
            self.flux = self.decoder();
        }
    }

    /// Un décodeur à la position courante (dès que la taille est connue).
    fn decoder(&self) -> Option<Flux> {
        // (Tout à la fin, il n'y a plus d'image à décoder.)
        let depart = self.position.min(self.duree - 0.1).max(0.0);
        Flux::lancer(&self.chemin, depart, self.taille?, self.vitesse)
    }

    /// Vrai si la vidéo n'a pas pu être lue (ni durée ni taille).
    pub fn illisible(&self) -> bool {
        self.infos.is_none() && self.taille.is_none()
    }

    /// Reçoit les images à l'heure, met la texture à jour.
    pub fn avancer(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.infos {
            match rx.try_recv() {
                Ok((duree, taille)) => {
                    self.infos = None;
                    self.duree = duree.unwrap_or(0.0);
                    self.source = taille;
                    self.taille = taille.map(taille_decodee);
                    if self.joue {
                        self.lire(); // image et son partent ensemble
                    } else {
                        self.flux = self.decoder();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(10));
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.infos = None,
            }
        }
        let t = self.maintenant();
        let mut a_montrer = None;
        loop {
            if self.suivante.is_none() {
                match self.flux.as_ref().map(|f| f.rx.try_recv()) {
                    Some(Ok(i)) => self.suivante = Some(i),
                    // ffmpeg n'a rien donné : ne pas l'attendre sans fin.
                    Some(Err(mpsc::TryRecvError::Disconnected)) if self.depart.is_none() => {
                        self.pause();
                        break;
                    }
                    _ => {}
                }
            }
            match self.suivante.take() {
                // En pause, la première image reçue est celle demandée (aller).
                Some((ti, image)) if ti <= t + 0.5 / IPS || !self.en_lecture() => {
                    a_montrer = Some(image);
                    if !self.en_lecture() {
                        self.flux = None; // une seule image suffisait
                        break;
                    }
                }
                autre => {
                    self.suivante = autre;
                    break;
                }
            }
        }
        if let Some(image) = a_montrer {
            if self.joue && self.depart.is_none() {
                self.depart = Some(Instant::now()); // première image : l'horloge part
            }
            match &mut self.image {
                Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
                None => self.image = Some(ctx.load_texture("lecteur", image, egui::TextureOptions::LINEAR)),
            }
        }
        if self.en_lecture() && self.depart.is_some() && t >= self.duree {
            self.pause();
            self.position = self.duree;
        }
        // Se réveiller pile pour l'image suivante (sinon à-coups), ou bientôt
        // si elle n'est pas encore décodée.
        if self.en_lecture() || self.flux.is_some() {
            let attente = match &self.suivante {
                Some((ti, _)) if self.depart.is_some() => ((ti - self.maintenant()) / self.vitesse).clamp(0.001, 0.05),
                _ => 0.004,
            };
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(attente));
        }
    }

    /// Dessine le lecteur dans `zone`.
    pub fn ui(&mut self, ui: &mut egui::Ui, zone: Rect) {
        let ctx = ui.ctx().clone();
        self.avancer(&ctx);
        if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            self.basculer();
        }
        if self.plein_ecran && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.plein_ecran = false;
        }

        // Image, puis la barre de commandes dessous.
        let barre = 40.0;
        let cadre = Rect::from_min_max(zone.min, zone.max - vec2(0.0, barre + 8.0));
        let (w, h) = self.taille.unwrap_or((16, 9)); // en attendant la taille
        let s = (cadre.width() / w as f32).min(cadre.height() / h as f32);
        let r = Rect::from_center_size(cadre.center(), vec2(w as f32, h as f32) * s);
        ui.painter().rect_filled(r, 8.0, Color32::BLACK);
        if let Some(tex) = &self.image {
            egui::Image::new(egui::load::SizedTexture::from_handle(tex)).rounding(8.0).paint_at(ui, r);
        }
        let image = ui.interact(r, ui.id().with("lecteur-image"), Sense::click());
        if image.double_clicked() {
            self.plein_ecran = !self.plein_ecran;
        } else if image.clicked() {
            self.basculer();
        }

        let ligne = Rect::from_min_max(egui::pos2(zone.min.x, zone.max.y - barre), zone.max);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(ligne).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let icone = if self.en_lecture() { Icone::Pause } else { Icone::Lire };
        if theme::bouton(&mut ui, icone, None, theme::Genre::Principal).clicked() {
            self.basculer();
        }
        let t = self.glisse.unwrap_or_else(|| self.maintenant());
        ui.label(theme::discret(format!(
            "{} / {}",
            crate::montage::temps(t),
            crate::montage::temps(self.duree)
        )));
        // Plein écran à droite, la barre de progression prend le reste.
        let place = ui.available_width() - 44.0;
        let (piste, rep) = ui.allocate_exact_size(vec2(place.max(40.0), barre), Sense::click_and_drag());
        let x_vers_t = |x: f32| ((x - piste.left()) / piste.width()).clamp(0.0, 1.0) as f64 * self.duree;
        if let Some(p) = rep.interact_pointer_pos() {
            if rep.dragged() {
                self.glisse = Some(x_vers_t(p.x));
            }
            if rep.clicked() || rep.drag_stopped() {
                self.glisse = None;
                self.aller(x_vers_t(p.x));
            }
        }
        let fraction = if self.duree > 0.0 { (t / self.duree) as f32 } else { 0.0 };
        let fil = Rect::from_center_size(piste.center(), vec2(piste.width(), 6.0));
        let p = ui.painter();
        p.rect_filled(fil, 3.0, theme::BORDURE);
        p.rect_filled(Rect::from_min_max(fil.min, egui::pos2(fil.left() + fil.width() * fraction, fil.bottom())), 3.0, theme::accent());
        p.circle_filled(egui::pos2(fil.left() + fil.width() * fraction, fil.center().y), 7.0, theme::accent());
        if theme::bouton(&mut ui, Icone::Agrandir, None, theme::Genre::Normal)
            .on_hover_text(if self.plein_ecran { t!("Quitter le plein écran (Échap)", "Exit full screen (Esc)") } else { t!("Plein écran", "Full screen") })
            .clicked()
        {
            self.plein_ecran = !self.plein_ecran;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::taille_decodee;

    #[test]
    fn taille_paire_et_limitee() {
        assert_eq!(taille_decodee((1920, 1080)), (1280, 720));
        assert_eq!(taille_decodee((801, 601)), (800, 600));
        assert_eq!(taille_decodee((3840, 1600)), (1280, 532));
    }
}
