//! Bulle webcam : une petite fenêtre ronde, toujours au premier plan, qui
//! montre la caméra. Elle est à l'écran, donc elle apparaît naturellement
//! dans l'enregistrement (et suit les pauses). On peut la déplacer.
//!
//! Les images viennent de ffmpeg (v4l2 sous Linux, DirectShow sous Windows
//! → RGBA brut), lues dans un fil à part.

use eframe::egui;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

pub const ID: &str = "capto-webcam";

/// Les caméras présentes (/dev/video*), triées.
#[cfg(not(windows))]
pub fn appareils() -> Vec<String> {
    let mut liste: Vec<String> = std::fs::read_dir("/dev")
        .map(|l| {
            l.flatten()
                .map(|e| e.path().display().to_string())
                .filter(|p| p.starts_with("/dev/video"))
                .collect()
        })
        .unwrap_or_default();
    liste.sort();
    liste
}

/// Les caméras vues par DirectShow. La première fois, la liste se lit en
/// arrière-plan (ffmpeg met ~1 s) : vide en attendant.
#[cfg(windows)]
pub fn appareils() -> Vec<String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static LANCEE: AtomicBool = AtomicBool::new(false);
    if let Some(l) = crate::sortie::dshow_pret() {
        return l.0.clone();
    }
    if !LANCEE.swap(true, Ordering::Relaxed) {
        std::thread::spawn(|| {
            crate::sortie::dshow();
        });
    }
    Vec::new()
}

pub struct Bulle {
    ffmpeg: Child,
    /// Dernière image reçue (RGBA, `taille` × `taille`), prise par l'interface.
    image: Arc<Mutex<Option<Vec<u8>>>>,
    /// Message d'erreur si la caméra ne donne rien.
    erreur: Arc<Mutex<Option<String>>>,
    #[cfg_attr(windows, allow(dead_code))] // Linux (fenêtre egui)
    texture: Option<egui::TextureHandle>,
    taille: u32,
    #[cfg_attr(windows, allow(dead_code))]
    place: bool,
    /// Windows : la fenêtre native de la bulle (voir `afficher`), et où la
    /// poser à la prochaine image (pixels réels).
    #[cfg(windows)]
    fenetre: Option<crate::calque::Calque>,
    #[cfg(windows)]
    a_placer: Option<[i32; 2]>,
    /// Position voulue (en points), appliquée à la première image.
    position: Option<[f32; 2]>,
    /// Windows : pixels par point de l'écran de la bulle, pour qu'elle fasse
    /// `taille` pixels partout (elle grossissait de 25 % sur un écran à 125 %).
    /// Ailleurs : 1 (taille en points, comme avant).
    #[cfg_attr(windows, allow(dead_code))]
    ppp: f32,
}

impl Bulle {
    pub fn ouvrir(
        appareil: &str,
        taille: u32,
        miroir: bool,
        ctx: &egui::Context,
    ) -> Result<Self, String> {
        // Seulement une vraie caméra : le réglage vient d'un fichier, on ne
        // passe rien d'autre à ffmpeg.
        #[cfg(not(windows))]
        let entree = {
            let valide = appareil
                .strip_prefix("/dev/video")
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            if !valide {
                return Err(tf!("caméra « {appareil} » non valide", "invalid camera “{appareil}”"));
            }
            ["-f".to_string(), "v4l2".to_string(), "-i".to_string(), appareil.to_string()]
        };
        #[cfg(windows)]
        let entree = {
            // Celle choisie si elle existe, sinon la première.
            let liste = &crate::sortie::dshow().0;
            let nom = liste
                .iter()
                .find(|a| *a == appareil)
                .or(liste.first())
                .ok_or_else(|| t!("Aucune caméra trouvée", "No camera found").to_string())?;
            ["-f".to_string(), "dshow".to_string(), "-i".to_string(), format!("video={nom}")]
        };
        let taille = taille.clamp(120, 480) / 2 * 2;
        let mut filtre = format!("crop='min(iw,ih)':'min(iw,ih)',scale={taille}:{taille},fps=30");
        if miroir {
            filtre.push_str(",hflip");
        }
        let mut ffmpeg = crate::sortie::commande("ffmpeg")
            .args(["-loglevel", "error"])
            .args(&entree)
            .args(["-vf", &filtre])
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| tf!("ffmpeg introuvable ({e})", "ffmpeg not found ({e})"))?;

        let image = Arc::new(Mutex::new(None));
        let erreur = Arc::new(Mutex::new(None));
        if let Some(mut sortie) = ffmpeg.stdout.take() {
            let (image, ctx) = (image.clone(), ctx.clone());
            std::thread::spawn(move || {
                use std::io::Read;
                let mut tampon = vec![0u8; (taille * taille * 4) as usize];
                while sortie.read_exact(&mut tampon).is_ok() {
                    if let Ok(mut i) = image.lock() {
                        *i = Some(tampon.clone());
                    }
                    // Windows : la bulle se dessine depuis la fenêtre principale.
                    if cfg!(windows) {
                        ctx.request_repaint();
                    } else {
                        // Windows : la bulle se dessine depuis la fenêtre principale.
                    if cfg!(windows) {
                        ctx.request_repaint();
                    } else {
                        ctx.request_repaint_of(egui::ViewportId::from_hash_of(ID));
                    }
                    }
                }
            });
        }
        if let Some(mut erreurs) = ffmpeg.stderr.take() {
            let erreur = erreur.clone();
            std::thread::spawn(move || {
                use std::io::Read;
                let mut texte = String::new();
                let _ = erreurs.read_to_string(&mut texte);
                if let Some(ligne) = texte.lines().find(|l| !l.trim().is_empty()) {
                    if let Ok(mut e) = erreur.lock() {
                        *e = Some(ligne.trim().to_string());
                    }
                }
            });
        }
        Ok(Self {
            ffmpeg,
            image,
            erreur,
            texture: None,
            taille,
            place: false,
            #[cfg(windows)]
            fenetre: None,
            #[cfg(windows)]
            a_placer: None,
            position: None,
            // Une nouvelle fenêtre est d'abord à l'échelle de l'écran principal.
            ppp: if cfg!(windows) {
                crate::capture::echelle_principale() * ctx.zoom_factor()
            } else {
                1.0
            },
        })
    }

    /// Diamètre en pixels.
    pub fn taille(&self) -> u32 {
        self.taille
    }

    /// Où poser la bulle à son apparition (en points).
    pub fn placer(&mut self, x: f32, y: f32) {
        // Pas de plancher à 0 : sous Windows, un écran à gauche du
        // principal a des coordonnées négatives.
        self.position = Some([x, y]);
    }

    pub fn erreur(&self) -> Option<String> {
        self.erreur.lock().ok().and_then(|e| e.clone())
    }

    /// Windows : où poser la bulle (coin haut gauche, pixels réels).
    #[cfg(windows)]
    pub fn placer_px(&mut self, x: i32, y: i32) {
        self.a_placer = Some([x, y]);
    }

    /// Windows : la bulle est une fenêtre native layered, dessinée sur le
    /// CPU (comme les effets, `crate::calque`) : en fenêtre egui (OpenGL),
    /// la transparence ne marchait pas, un carré noir l'entourait. On la
    /// déplace en la glissant (toute la bulle sert de barre de titre).
    #[cfg(windows)]
    pub fn afficher(&mut self, _ctx: &egui::Context, accent: egui::Color32) {
        let pixels = self.image.lock().ok().and_then(|mut i| i.take());
        if self.fenetre.is_some() && pixels.is_none() && self.a_placer.is_none() {
            return; // rien de neuf
        }
        let t = self.taille as i32;
        if self.fenetre.is_none() {
            // layered, toujours devant, pas dans la barre des tâches, ne prend pas le clavier.
            const EX: u32 = 0x0008_0000 | 0x0000_0008 | 0x0000_0080 | 0x0800_0000;
            let [x, y] = self.a_placer.unwrap_or_else(|| {
                // Première fois : en bas à gauche de l'écran principal.
                #[link(name = "user32")]
                extern "system" {
                    fn GetSystemMetrics(indice: i32) -> i32;
                }
                [40, unsafe { GetSystemMetrics(1) } - t - 90]
            });
            self.a_placer = Some([x, y]);
            let titre = "Capto – webcam";
            self.fenetre =
                crate::calque::Calque::creer_avec("CaptoWebcam", procedure_bulle, EX, titre, x, y, t, t);
        }
        let Some(f) = self.fenetre.as_mut() else { return };
        let toile = &mut f.toile;
        toile.effacer();
        let (c, rayon) = (t as f32 / 2.0, t as f32 / 2.0 - 1.0);
        match &pixels {
            // L'image, découpée en rond (bord adouci).
            Some(p) if p.len() == (t * t * 4) as usize => {
                for y in 0..t {
                    for x in 0..t {
                        let d = (x as f32 + 0.5 - c).hypot(y as f32 + 0.5 - c);
                        let cov = (rayon - d + 0.5).clamp(0.0, 1.0);
                        if cov > 0.0 {
                            let i = ((y * t + x) * 4) as usize;
                            let k = |v: u8| (v as f32 * cov).round() as u32;
                            toile.px[(y * t + x) as usize] =
                                k(255) << 24 | k(p[i]) << 16 | k(p[i + 1]) << 8 | k(p[i + 2]);
                        }
                    }
                }
            }
            _ => toile.disque(c, c, rayon, [22, 24, 29, 255]), // la caméra démarre
        }
        toile.anneau(c, c, rayon - 1.5, 3.0, accent.to_array());
        match self.a_placer.take() {
            Some([x, y]) => {
                f.placer(x, y);
                unsafe { crate::calque::ShowWindow(f.hwnd, 4) }; // SW_SHOWNOACTIVATE
            }
            None => f.afficher_sur_place(),
        }
    }

    /// Dessine la bulle (fenêtre à part). À appeler à chaque image.
    #[cfg(not(windows))]
    pub fn afficher(&mut self, ctx: &egui::Context, accent: egui::Color32) {
        if let Some(pixels) = self.image.lock().ok().and_then(|mut i| i.take()) {
            let t = self.taille as usize;
            let img = egui::ColorImage::from_rgba_unmultiplied([t, t], &pixels);
            match &mut self.texture {
                Some(tex) => tex.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.texture =
                        Some(ctx.load_texture("webcam", img, egui::TextureOptions::LINEAR))
                }
            }
        }

        let cote = self.taille as f32 / self.ppp;
        let mut constructeur = egui::ViewportBuilder::default()
            .with_title("Capto – webcam")
            .with_app_id("capto")
            .with_inner_size([cote, cote])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_taskbar(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop);
        // Première fois : en bas à gauche de l'écran, là où elle gêne le moins.
        if !self.place {
            if let Some(p) = self.position {
                constructeur = constructeur.with_position(p);
            } else if let Some(ecran) = ctx.input(|i| i.viewport().monitor_size) {
                constructeur = constructeur.with_position([40.0, ecran.y - cote - 90.0]);
            }
            self.place = true;
        }

        let texture = self.texture.clone();
        let mut ppp_vu = None;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(ID),
            constructeur,
            |ctx, _| {
                ppp_vu = Some(ctx.pixels_per_point());
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        let zone = ctx.screen_rect().shrink(3.0);
                        let rep = ui.interact(zone, ui.id().with("glisser"), egui::Sense::drag());
                        if rep.drag_started() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        let p = ui.painter();
                        let rayon = zone.width() / 2.0;
                        match &texture {
                            Some(t) => {
                                egui::Image::new(egui::load::SizedTexture::from_handle(t))
                                    .rounding(rayon)
                                    .paint_at(ui, zone);
                            }
                            None => {
                                p.circle_filled(
                                    zone.center(),
                                    rayon,
                                    egui::Color32::from_rgb(22, 24, 29),
                                );
                                ui.put(
                                    egui::Rect::from_center_size(
                                        zone.center(),
                                        egui::vec2(40.0, 40.0),
                                    ),
                                    egui::Spinner::new(),
                                );
                            }
                        }
                        ui.painter().circle_stroke(
                            zone.center(),
                            rayon,
                            egui::Stroke::new(3.0_f32, accent),
                        );
                        rep.on_hover_cursor(egui::CursorIcon::Grab);
                    });
            },
        );
        // L'écran où elle est vraiment (déplacée d'un écran à l'autre, aussi).
        if cfg!(windows) {
            if let Some(p) = ppp_vu.filter(|p| *p > 0.0) {
                self.ppp = p;
            }
        }
    }
}

/// Windows : toute la bulle se comporte comme une barre de titre (on la glisse).
#[cfg(windows)]
unsafe extern "system" fn procedure_bulle(h: isize, m: u32, w: usize, l: isize) -> isize {
    const WM_NCHITTEST: u32 = 0x0084;
    const HTCAPTION: isize = 2;
    if m == WM_NCHITTEST {
        return HTCAPTION;
    }
    crate::calque::DefWindowProcW(h, m, w, l)
}

impl Drop for Bulle {
    fn drop(&mut self) {
        let _ = self.ffmpeg.kill();
        let _ = self.ffmpeg.wait();
    }
}
