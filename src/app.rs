//! Capto : widget flottant, fenêtre principale, enchaînement des captures.
//!
//! Déroulement d'une capture :
//!   Repos → Capture (thread, avec retardateur) → [Sélection de zone]
//!         → Repos + historique + éditeur
//! Pendant tout ce temps, nos fenêtres deviennent « fantômes » (transparentes et
//! traversables) pour ne pas apparaître sur l'image.

use crate::bibliotheque;
use crate::capture::{self, ModeCapture};
use crate::editeur::{self, Editeur};
use crate::effets;
use crate::icones::{self, Icone};
use crate::montage::{self, Montage, OptionsExport, Qualite};
use crate::polices::Polices;
use crate::projet::{self, Calques};
use crate::reglages::{self, Filigrane, Reglages};
use crate::rendu;
use crate::selection::{self, Selection};
use crate::son;
use crate::theme::{self, Genre};
use crate::video;
use crate::webcam;
use crate::{bureau, ipc, raccourci, sortie};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub const NOM: &str = "Capto";
/// Titre (unique) de la fenêtre du widget : sert à la retrouver pour la
/// garder au premier plan.
pub const TITRE_WIDGET: &str = "Capto widget";

type ResultatCapture = Result<RgbaImage, String>;

/// Languette repliée, collée en haut de l'écran.
pub const WIDGET_REPLIE: [f32; 2] = [150.0, 14.0];
/// Barre dépliée au survol.
const WIDGET_DEPLIE: [f32; 2] = [415.0, 52.0];
const TAILLE_FENETRE: [f32; 2] = [1150.0, 760.0];
/// Choix du retardateur, en secondes.
const DELAIS: [u32; 4] = [0, 3, 5, 10];

struct Capture {
    nom: String,
    chemin: Option<PathBuf>,
    taille: Option<[u32; 2]>,
    /// Image complète, chargée à la demande.
    image: Option<RgbaImage>,
    apercu: Option<egui::TextureHandle>,
    vignette: Option<egui::TextureHandle>,
    /// Image sans annotations + annotations (pour les garder modifiables).
    projet: Option<(RgbaImage, Calques)>,
    /// Lecture impossible (fichier abîmé, effacé…) : on n'insiste plus.
    illisible: bool,
}

struct Video {
    chemin: PathBuf,
    nom: String,
    vignette: Option<egui::TextureHandle>,
}

/// Onglets de la fenêtre Réglages.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OngletReglages {
    Capture,
    Video,
    Effets,
    Apparence,
    Systeme,
}

impl OngletReglages {
    const TOUS: [OngletReglages; 5] = [
        OngletReglages::Capture,
        OngletReglages::Video,
        OngletReglages::Effets,
        OngletReglages::Apparence,
        OngletReglages::Systeme,
    ];

    fn nom(self) -> &'static str {
        match self {
            OngletReglages::Capture => "Capture",
            OngletReglages::Video => "Vidéo",
            OngletReglages::Effets => "Effets",
            OngletReglages::Apparence => "Apparence",
            OngletReglages::Systeme => "Système",
        }
    }
}

/// Durée du flash blanc après une capture.
const DUREE_FLASH: Duration = Duration::from_millis(320);
/// Compte à rebours avant de filmer : 3 chiffres d'une seconde, puis une
/// petite marge pour que le dernier chiffre ne soit pas dans la vidéo.
const DUREE_COMPTE: Duration = Duration::from_millis(3300);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Onglet {
    Images,
    Videos,
}

enum Etape {
    Repos,
    Capture {
        rx: Receiver<ResultatCapture>,
        mode: ModeCapture,
        /// Au-delà, on abandonne (portail GNOME bloqué) : le widget revient.
        limite: Instant,
    },
    Selection(Selection),
}

pub struct App {
    historique: Vec<Capture>,
    courante: Option<usize>,
    etape: Etape,
    statut: String,
    // Gardé vivant : sous Linux, le contenu du presse-papier disparaît
    // quand l'objet Clipboard est détruit.
    presse_papier: Option<arboard::Clipboard>,
    copie_auto: bool,
    sauvegarde_auto: bool,
    editeur_auto: bool,
    delai: u32,
    reglages_ouverts: bool,
    onglet_reglages: OngletReglages,
    format_image: sortie::FormatImage,
    son: bool,
    flash: bool,
    flash_debut: Option<Instant>,
    /// Effets (ombre, coins…) posés d'office sur chaque capture.
    effets_auto: rendu::Effets,
    filigrane: Filigrane,
    accent: theme::Accent,
    demarrage: bool,
    /// Widget affiché (réglage « Afficher le widget »).
    widget_visible: bool,
    /// Diagnostic : redessins comptés pendant la seconde en cours, et la
    /// valeur de la seconde précédente.
    compteur_images: (Instant, u32, u32),
    message_systeme: Option<String>,
    webcam: reglages::Webcam,
    /// Bulle webcam affichée (pendant un enregistrement, ou en aperçu).
    bulle: Option<webcam::Bulle>,
    apercu_webcam: bool,
    /// Test du son ou du micro en cours (résultat attendu).
    test_son: Option<Receiver<Result<String, String>>>,
    message_son: Option<String>,
    raccourcis: reglages::Raccourcis,
    /// Derniers réglages écrits sur le disque (pour n'écrire qu'aux changements).
    reglages_enregistres: Reglages,

    /// La grande fenêtre (historique, réglages) est-elle ouverte ?
    fenetre_ouverte: bool,
    fantome_applique: bool,
    widget_deplie: bool,
    widget_place: bool,
    widget_glisse: bool,
    widget_centre_x: f32,
    widget_haut: f32,
    widget_quitte: Option<Instant>,
    succes: Option<Instant>,
    dernier_rappel_devant: Instant,

    enregistrement: Option<video::Enregistrement>,
    micro: bool,
    qualite_enregistrement: Qualite,
    ips_enregistrement: u32,
    /// Derniers réglages d'export (retenus d'une vidéo à l'autre).
    options_export: OptionsExport,
    /// Effets à l'écran pendant l'enregistrement (clics, halo, touches, roulette).
    options_effets: effets::OptionsEffets,
    session_effets: Option<effets::Session>,
    /// Compte à rebours demandé pour l'enregistrement qui se prépare.
    compte_prevu: bool,
    /// Début du compte à rebours affiché (l'enregistrement est en pause).
    compte_debut: Option<Instant>,
    etat_effets: Option<effets::Etat>,
    message_effets: Option<String>,
    /// Essai des effets sans enregistrer (quelques secondes).
    test_effets: Option<(effets::Session, Instant)>,
    videos: Vec<Video>,
    video_courante: Option<usize>,
    onglet: Onglet,
    vignettes_videos: Option<Receiver<(PathBuf, RgbaImage)>>,
    /// Export GIF en cours : (vidéo, résultat attendu).
    export_gif: Option<(PathBuf, Receiver<Result<PathBuf, String>>)>,
    /// Éditeur vidéo (couper début / fin) ouvert sur une vidéo.
    montage: Option<Montage>,

    editeur: Option<Editeur>,
    commandes: Option<Receiver<String>>,
    commande_initiale: Option<ModeCapture>,
    vignettes: Option<Receiver<bibliotheque::Vignette>>,
    polices: Polices,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        fenetre_ouverte: bool,
        commande_initiale: Option<ModeCapture>,
        ecouteur: Option<ipc::Ecouteur>,
    ) -> Self {
        let r = Reglages::charger();
        theme::definir_accent(r.accent);
        sortie::definir_format(r.format_image);
        theme::appliquer(&cc.egui_ctx);
        let polices = Polices::charger();
        polices.installer(&cc.egui_ctx);
        raccourci::actualiser_en_arriere_plan();
        raccourci::activer_au_demarrage(&r.raccourcis);
        effets::mettre_a_jour_en_arriere_plan();
        crate::securite::resserrer_existants();
        // GNOME 50 ignore le « toujours au premier plan » envoyé à la création
        // de la fenêtre : on le redemande via wmctrl, au démarrage puis
        // toutes les 30 s (sans rien redessiner, donc sans clignotement).
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(1500));
            loop {
                demander_premier_plan();
                std::thread::sleep(Duration::from_secs(30));
            }
        });

        // Les captures déjà sur le disque.
        let fichiers = bibliotheque::lister();
        let chemins: Vec<PathBuf> = fichiers.iter().map(|f| f.chemin.clone()).collect();
        let historique: Vec<Capture> = fichiers
            .into_iter()
            .map(|f| Capture {
                nom: bibliotheque::nom(f.date),
                chemin: Some(f.chemin),
                taille: None,
                image: None,
                apercu: None,
                vignette: None,
                projet: None,
                illisible: false,
            })
            .collect();
        let courante = historique.len().checked_sub(1);

        // Les vidéos déjà enregistrées.
        let chemins_videos = video::lister();
        let videos: Vec<Video> = chemins_videos
            .iter()
            .map(|c| Video {
                chemin: c.clone(),
                nom: video::nom(c),
                vignette: None,
            })
            .collect();

        Self {
            historique,
            courante,
            etape: Etape::Repos,
            statut: format!("{NOM} est prêt."),
            presse_papier: None,
            copie_auto: r.copie_auto,
            sauvegarde_auto: r.sauvegarde_auto,
            editeur_auto: r.editeur_auto,
            delai: if DELAIS.contains(&r.delai) {
                r.delai
            } else {
                0
            },
            reglages_ouverts: false,
            onglet_reglages: OngletReglages::Capture,
            format_image: r.format_image,
            son: r.son,
            flash: r.flash,
            flash_debut: None,
            effets_auto: r.effets_auto,
            filigrane: r.filigrane.clone(),
            accent: r.accent,
            // Le fichier d'autostart fait foi (on a pu l'effacer à la main).
            demarrage: bureau::demarrage_actif(),
            widget_visible: r.widget,
            compteur_images: (Instant::now(), 0, 0),
            message_systeme: None,
            webcam: r.webcam.clone(),
            bulle: None,
            apercu_webcam: false,
            test_son: None,
            message_son: None,
            raccourcis: r.raccourcis.clone(),

            fenetre_ouverte,
            fantome_applique: false,
            widget_deplie: false,
            widget_place: false,
            widget_glisse: false,
            widget_centre_x: 0.0,
            widget_haut: 0.0,
            widget_quitte: None,
            succes: None,
            dernier_rappel_devant: Instant::now(),

            enregistrement: None,
            micro: r.micro,
            qualite_enregistrement: r.qualite,
            ips_enregistrement: r.ips,
            options_export: r.export,
            options_effets: r.effets_video,
            session_effets: None,
            compte_prevu: false,
            compte_debut: None,
            etat_effets: None,
            message_effets: None,
            test_effets: None,
            video_courante: videos.len().checked_sub(1),
            videos,
            onglet: Onglet::Images,
            vignettes_videos: Some(video::generer_vignettes(
                chemins_videos,
                cc.egui_ctx.clone(),
            )),
            export_gif: None,
            montage: None,

            editeur: None,
            commandes: ecouteur.map(|e| ipc::ecouter(e, cc.egui_ctx.clone())),
            commande_initiale,
            vignettes: Some(bibliotheque::generer(chemins, cc.egui_ctx.clone())),
            polices,
            reglages_enregistres: r,
        }
    }

    // ───────────────────────── Flash ─────────────────────────

    /// Éclair blanc plein écran qui s'efface (traversable par la souris).
    fn afficher_flash(&mut self, ctx: &egui::Context) {
        let Some(debut) = self.flash_debut else {
            return;
        };
        let t = debut.elapsed().as_secs_f32() / DUREE_FLASH.as_secs_f32();
        if t >= 1.0 {
            self.flash_debut = None;
            return;
        }
        // Monte vite, redescend en douceur.
        let opacite = if t < 0.15 {
            t / 0.15
        } else {
            1.0 - (t - 0.15) / 0.85
        };
        let alpha = (opacite.clamp(0.0, 1.0) * 200.0) as u8;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("capto-flash"),
            egui::ViewportBuilder::default()
                .with_title(format!("{NOM} – flash"))
                .with_fullscreen(true)
                .with_decorations(false)
                .with_transparent(true)
                .with_mouse_passthrough(true)
                .with_taskbar(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop),
            |ctx, _classe| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        ui.painter().rect_filled(
                            ctx.screen_rect(),
                            0.0,
                            Color32::from_white_alpha(alpha),
                        );
                    });
            },
        );
        ctx.request_repaint();
    }

    /// Gros chiffres 3, 2, 1 au centre de l'écran (traversable par la souris).
    fn afficher_compte(&mut self, ctx: &egui::Context) {
        let Some(debut) = self.compte_debut else {
            return;
        };
        let t = debut.elapsed().as_secs_f32();
        if t >= 3.0 {
            ctx.request_repaint();
            return;
        }
        let chiffre = 3 - t as u32;
        let dans_la_seconde = t.fract();
        // Chaque chiffre arrive un peu grand, se pose, puis s'efface.
        let echelle = 1.0 + 0.35 * (1.0 - (dans_la_seconde / 0.25).min(1.0));
        let opacite = if dans_la_seconde > 0.75 {
            1.0 - (dans_la_seconde - 0.75) / 0.25
        } else {
            1.0
        };
        let accent = theme::accent();
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("capto-compte"),
            egui::ViewportBuilder::default()
                .with_title(format!("{NOM} – départ"))
                .with_fullscreen(true)
                .with_decorations(false)
                .with_transparent(true)
                .with_mouse_passthrough(true)
                .with_taskbar(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop),
            |ctx, _classe| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        let p = ui.painter();
                        let centre = ctx.screen_rect().center();
                        let rayon = 110.0 * echelle;
                        let a = |c: Color32, f: f32| c.gamma_multiply(opacite * f);
                        p.circle_filled(centre, rayon, a(Color32::from_rgb(22, 24, 29), 0.82));
                        p.circle_stroke(centre, rayon, Stroke::new(6.0_f32, a(accent, 1.0)));
                        p.text(
                            centre,
                            Align2::CENTER_CENTER,
                            chiffre.to_string(),
                            FontId::proportional(130.0 * echelle),
                            a(Color32::WHITE, 1.0),
                        );
                    });
            },
        );
        ctx.request_repaint();
    }

    // ───────────────────────── Réglages ─────────────────────────

    fn instantane(&self) -> Reglages {
        Reglages {
            copie_auto: self.copie_auto,
            sauvegarde_auto: self.sauvegarde_auto,
            editeur_auto: self.editeur_auto,
            delai: self.delai,
            format_image: self.format_image,
            son: self.son,
            flash: self.flash,
            effets_auto: self.effets_auto,
            filigrane: self.filigrane.clone(),
            micro: self.micro,
            qualite: self.qualite_enregistrement,
            ips: self.ips_enregistrement,
            export: self.options_export,
            effets_video: self.options_effets,
            accent: self.accent,
            demarrage: self.demarrage,
            widget: self.widget_visible,
            webcam: self.webcam.clone(),
            raccourcis: self.raccourcis.clone(),
        }
    }

    /// Applique et mémorise les réglages qui ont changé depuis la dernière fois.
    fn memoriser_reglages(&mut self) {
        let r = self.instantane();
        if r == self.reglages_enregistres {
            return;
        }
        theme::definir_accent(r.accent);
        sortie::definir_format(r.format_image);
        r.enregistrer();
        self.reglages_enregistres = r;
    }

    // ───────────────────────── Capture ─────────────────────────

    fn lancer_capture(&mut self, ctx: &egui::Context, mode: ModeCapture) {
        if !matches!(self.etape, Etape::Repos) {
            return;
        }
        // Pendant un enregistrement : « Vidéo » l'arrête, le reste attend.
        if let Some(e) = self.enregistrement.as_mut() {
            if mode == ModeCapture::Video {
                e.arreter();
            }
            return;
        }
        if mode == ModeCapture::Video {
            if let Err(e) = video::verifier_outils() {
                self.statut = e;
                self.onglet = Onglet::Videos;
                self.ouvrir_fenetre(ctx);
                return;
            }
        }
        let (tx, rx) = mpsc::channel();
        // Le choix d'une fenêtre attend l'utilisateur : on lui laisse plus de temps.
        let attente = if mode == ModeCapture::Fenetre { 90 } else { 25 };
        let limite = Instant::now() + Duration::from_secs(self.delai as u64 + attente);
        self.etape = Etape::Capture { rx, mode, limite };
        let delai = self.delai;
        self.statut = if delai > 0 {
            format!("Capture dans {delai} s…")
        } else {
            "Capture en cours…".to_string()
        };
        ctx.request_repaint_of(egui::ViewportId::ROOT);

        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Le temps que nos fenêtres s'effacent, plus le retardateur.
            std::thread::sleep(Duration::from_millis(350) + Duration::from_secs(delai as u64));
            let resultat = capture::capturer(mode);
            let _ = tx.send(resultat);
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    fn verifier_capture(&mut self, ctx: &egui::Context) {
        let Etape::Capture { rx, mode, limite } = &self.etape else {
            return;
        };
        let mode = *mode;
        let resultat = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) if Instant::now() > *limite => {
                Err("La capture ne répond pas (GNOME occupé ?) : réessaie.".to_string())
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(500));
                return;
            }
            Err(TryRecvError::Disconnected) => Err("La capture a planté".to_string()),
        };

        match resultat {
            Err(e) => {
                self.etape = Etape::Repos;
                self.statut = e;
            }
            // (Windows : « Fenêtre » = capture de l'écran puis tracé de la zone.)
            Ok(image)
                if matches!(mode, ModeCapture::Zone | ModeCapture::Video)
                    || (cfg!(windows) && mode == ModeCapture::Fenetre) =>
            {
                let pour_video = mode == ModeCapture::Video;
                self.etape = Etape::Selection(Selection::new(ctx, image, pour_video));
            }
            Ok(image) => {
                self.etape = Etape::Repos;
                self.terminer(ctx, image);
            }
        }
    }

    /// Le sélecteur de zone plein écran (fenêtre séparée).
    fn afficher_selection(&mut self, ctx: &egui::Context) {
        let Etape::Selection(selecteur) = &mut self.etape else {
            return;
        };
        let pour_video = selecteur.pour_video();
        let issue = ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("selection-zone"),
            egui::ViewportBuilder::default()
                .with_title(format!("{NOM} – sélection"))
                .with_fullscreen(true)
                .with_decorations(false)
                .with_window_level(egui::WindowLevel::AlwaysOnTop),
            |ctx, _classe| selecteur.ui(ctx),
        );
        match issue {
            selection::Issue::EnCours => {}
            selection::Issue::Annulee => {
                self.etape = Etape::Repos;
                self.statut = "Capture annulée".to_string();
            }
            selection::Issue::Validee(image, zone) if pour_video => {
                self.etape = Etape::Repos;
                let _ = image;
                self.demarrer_video(ctx, zone);
            }
            selection::Issue::Validee(image, _) => {
                self.etape = Etape::Repos;
                self.terminer(ctx, image);
            }
        }
    }

    // ───────────────────────── Vidéo ─────────────────────────

    fn demarrer_video(&mut self, ctx: &egui::Context, zone: video::Zone) {
        // Taille de la vidéo (en pixels) : la zone, sinon l'écran.
        let ppp = ctx.pixels_per_point();
        let (largeur, hauteur) = match zone {
            Some([_, _, w, h]) => (w, h),
            None => ctx
                .input(|i| i.viewport().monitor_size)
                .map_or((1920, 1080), |m| ((m.x * ppp) as u32, (m.y * ppp) as u32)),
        };
        let filigrane = self
            .filigrane
            .pour_video(largeur, hauteur, &self.polices)
            .and_then(|(image, position)| {
                let dossier = crate::securite::dossier_cache()?;
                let png = dossier.join("filigrane.png");
                image.save(&png).ok()?;
                Some((png, position))
            });
        let reglages = video::Reglages {
            micro: self.micro,
            crf: self.qualite_enregistrement.crf_h264(),
            ips: self.ips_enregistrement,
            filigrane,
        };

        // Bulle webcam : posée en bas à gauche de la zone filmée.
        if self.webcam.actif && cfg!(target_os = "linux") {
            if self.bulle.is_none() {
                self.ouvrir_bulle(ctx);
            }
            if let (Some(b), Some([x, y, _, h])) = (self.bulle.as_mut(), zone) {
                let cote = b.taille() as f32;
                b.placer(
                    x as f32 / ppp + 24.0,
                    (y + h) as f32 / ppp - cote / ppp - 24.0,
                );
            }
        }
        let compte = self.options_effets.compte_a_rebours;
        self.compte_prevu = compte;
        self.compte_debut = None;
        self.enregistrement = Some(video::Enregistrement::demarrer(
            zone,
            reglages,
            compte,
            ctx.clone(),
        ));
        self.statut = "Enregistrement vidéo…".to_string();
    }

    fn ouvrir_bulle(&mut self, ctx: &egui::Context) {
        match webcam::Bulle::ouvrir(
            &self.webcam.appareil,
            self.webcam.taille,
            self.webcam.miroir,
            ctx,
        ) {
            Ok(b) => self.bulle = Some(b),
            Err(e) => self.statut = format!("Webcam : {e}"),
        }
    }

    /// Affiche la bulle webcam, et la ferme si la caméra ne répond pas.
    fn afficher_bulle(&mut self, ctx: &egui::Context) {
        let Some(b) = self.bulle.as_mut() else { return };
        if let Some(e) = b.erreur() {
            self.statut = format!("Webcam : {e}");
            self.message_systeme = Some(format!("Webcam : {e}"));
            self.bulle = None;
            self.apercu_webcam = false;
            return;
        }
        b.afficher(ctx, theme::accent());
    }

    fn suivre_enregistrement(&mut self, ctx: &egui::Context) {
        let resultat = match self.enregistrement.as_mut() {
            Some(e) => e.suivre(),
            None => return,
        };
        // Compte à rebours : il démarre quand le partage d'écran est prêt
        // (l'enregistrement attend en pause), puis on lance pour de vrai.
        if let Some(e) = self.enregistrement.as_mut() {
            let pret = matches!(e.etat(), video::Etat::Enregistre);
            if pret && self.compte_prevu {
                self.compte_prevu = false;
                self.compte_debut = Some(Instant::now());
            }
            if e.arret_demande() {
                self.compte_debut = None;
            } else if let Some(d) = self.compte_debut {
                if d.elapsed() >= DUREE_COMPTE {
                    self.compte_debut = None;
                    e.mettre_en_pause(false);
                }
            }
        }
        // Effets à l'écran : dès que l'enregistrement tourne, jusqu'à « Arrêter ».
        if let Some(e) = &self.enregistrement {
            let filme = matches!(e.etat(), video::Etat::Enregistre) && !e.arret_demande();
            if filme && self.session_effets.is_none() && !self.options_effets.aucun() {
                self.session_effets = Some(effets::Session::demarrer(self.options_effets));
            } else if !filme && e.arret_demande() {
                self.session_effets = None;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        let Some(resultat) = resultat else { return };
        self.enregistrement = None;
        self.session_effets = None;
        if !self.apercu_webcam {
            self.bulle = None;
        }
        self.compte_prevu = false;
        self.compte_debut = None;
        match resultat {
            Ok(chemin) => {
                self.statut = format!(
                    "Vidéo enregistrée : {}",
                    chemin.file_name().unwrap_or_default().to_string_lossy()
                );
                self.ajouter_video(ctx, chemin);
                self.succes = Some(Instant::now());
            }
            Err(e) => self.statut = e,
        }
        self.onglet = Onglet::Videos;
        self.ouvrir_fenetre(ctx);
    }

    fn ajouter_video(&mut self, ctx: &egui::Context, chemin: PathBuf) {
        let vignette = video::vignette(&chemin).map(|img| texture_de(ctx, &img, "vignette-video"));
        self.videos.push(Video {
            nom: video::nom(&chemin),
            chemin,
            vignette,
        });
        self.video_courante = Some(self.videos.len() - 1);
    }

    fn recevoir_vignettes_videos(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.vignettes_videos else {
            return;
        };
        let recues: Vec<(PathBuf, RgbaImage)> = rx.try_iter().collect();
        for (chemin, image) in recues {
            if let Some(v) = self.videos.iter_mut().find(|v| v.chemin == chemin) {
                v.vignette = Some(texture_de(ctx, &image, "vignette-video"));
            }
        }
    }

    fn lancer_export_gif(&mut self, ctx: &egui::Context, index: usize) {
        if self.export_gif.is_some() {
            return;
        }
        let Some(v) = self.videos.get(index) else {
            return;
        };
        let chemin = v.chemin.clone();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let source = chemin.clone();
        std::thread::spawn(move || {
            let _ = tx.send(video::exporter_gif(&source));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        self.export_gif = Some((chemin, rx));
        self.statut = "Export GIF en cours…".to_string();
    }

    fn suivre_export_gif(&mut self) {
        let Some((_, rx)) = &self.export_gif else {
            return;
        };
        let Ok(resultat) = rx.try_recv() else { return };
        self.export_gif = None;
        self.statut = match resultat {
            Ok(gif) => format!(
                "GIF prêt : {}",
                gif.file_name().unwrap_or_default().to_string_lossy()
            ),
            Err(e) => e,
        };
    }

    fn supprimer_video(&mut self, index: usize) {
        let Some(v) = self.videos.get(index) else {
            return;
        };
        if let Err(e) = trash::delete(&v.chemin) {
            self.statut = format!("Impossible de mettre à la corbeille : {e}");
            return;
        }
        let gif = video::chemin_gif(&v.chemin);
        if gif.exists() {
            let _ = trash::delete(&gif);
        }
        self.videos.remove(index);
        self.video_courante = if self.videos.is_empty() {
            None
        } else {
            Some(index.min(self.videos.len() - 1))
        };
        self.statut = "Vidéo mise à la corbeille".to_string();
    }

    fn terminer(&mut self, ctx: &egui::Context, image: RgbaImage) {
        if self.son {
            son::jouer_declencheur();
        }
        if self.flash {
            self.flash_debut = Some(Instant::now());
            ctx.request_repaint();
        }
        self.ajouter(ctx, image, None);
        if self.editeur_auto {
            self.ouvrir_editeur(ctx, self.historique.len() - 1);
        }
    }

    /// Ajoute une image à l'historique (capture ou fichier déposé).
    fn ajouter(&mut self, ctx: &egui::Context, image: RgbaImage, origine: Option<&str>) {
        let mut messages = Vec::new();
        if let Some(o) = origine {
            messages.push(format!("Importée : {o}"));
        }

        // Nouvelle capture : effet automatique et filigrane, posés comme des
        // annotations ordinaires (donc modifiables ou retirables dans l'éditeur).
        let mut projet_auto = None;
        let image = if origine.is_none() {
            let mut calques = Calques {
                formes: Vec::new(),
                effets: self.effets_auto,
            };
            if let Some(f) = self
                .filigrane
                .forme(image.width(), image.height(), &self.polices)
            {
                calques.formes.push(f);
            }
            if calques.est_vide() {
                image
            } else {
                let finale = rendu::appliquer_effets(
                    rendu::composer(&image, &calques.formes, &self.polices),
                    &calques.effets,
                );
                projet_auto = Some((image, calques));
                finale
            }
        } else {
            image
        };

        // Un fichier déposé est toujours copié dans le dossier (l'original
        // n'est jamais modifié).
        let chemin = if self.sauvegarde_auto || origine.is_some() {
            match sortie::sauvegarder(&image) {
                Ok(p) => {
                    if origine.is_none() {
                        messages.push("Enregistrée".to_string());
                    }
                    Some(p)
                }
                Err(e) => {
                    messages.push(e);
                    None
                }
            }
        } else {
            None
        };

        if self.copie_auto && origine.is_none() {
            match self.copier(&image) {
                Ok(()) => messages.push("copiée dans le presse-papier".to_string()),
                Err(e) => messages.push(format!("Presse-papier : {e}")),
            }
        }

        let vignette = texture_de(ctx, &bibliotheque::reduire(&image), "vignette");
        self.historique.push(Capture {
            nom: chrono::Local::now().format("%d/%m · %H:%M").to_string(),
            chemin,
            taille: Some([image.width(), image.height()]),
            image: Some(image),
            apercu: None,
            vignette: Some(vignette),
            projet: None,
            illisible: false,
        });
        if let Some((base, calques)) = projet_auto {
            if let Some(c) = self.historique.last_mut() {
                if let Some(p) = &c.chemin {
                    let _ = projet::enregistrer(p, &base, &calques);
                }
                c.projet = Some((base, calques));
            }
        }
        self.courante = Some(self.historique.len() - 1);
        self.statut = messages.join(" · ");
        self.succes = Some(Instant::now());
    }

    // ───────────────────────── Historique ─────────────────────────

    /// L'image complète d'une entrée (lue sur le disque si besoin).
    fn image(&mut self, index: usize) -> Option<&RgbaImage> {
        let c = self.historique.get_mut(index)?;
        if c.illisible {
            return None;
        }
        if c.image.is_none() {
            let Some(chemin) = &c.chemin else {
                c.illisible = true;
                return None;
            };
            {
                match image::open(chemin) {
                    Ok(img) => {
                        let img = img.to_rgba8();
                        c.taille = Some([img.width(), img.height()]);
                        c.image = Some(img);
                    }
                    Err(e) => {
                        // Une seule tentative : sinon on relirait le fichier
                        // à chaque image affichée (Capto tournait en boucle).
                        c.illisible = true;
                        self.statut = format!("Impossible de lire l'image : {e}");
                        return None;
                    }
                }
            }
        }
        self.historique[index].image.as_ref()
    }

    fn preparer_apercu(&mut self, ctx: &egui::Context, index: usize) {
        if self
            .historique
            .get(index)
            .map_or(true, |c| c.apercu.is_some())
        {
            return;
        }
        let texture = self.image(index).map(|img| texture_de(ctx, img, "apercu"));
        if let Some(t) = texture {
            self.historique[index].apercu = Some(t);
        }
    }

    fn recevoir_vignettes(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.vignettes else { return };
        let recues: Vec<bibliotheque::Vignette> = rx.try_iter().collect();
        for v in recues {
            let texture = texture_de(ctx, &v.image, "vignette");
            if let Some(c) = self
                .historique
                .iter_mut()
                .find(|c| c.chemin.as_ref() == Some(&v.chemin))
            {
                c.vignette = Some(texture);
                let _ = c.taille.get_or_insert(v.taille);
            }
        }
    }

    /// Images glissées depuis le gestionnaire de fichiers.
    fn importer_deposes(&mut self, ctx: &egui::Context) {
        let deposes: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for chemin in deposes {
            match image::open(&chemin) {
                Ok(img) => {
                    let nom = chemin
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.ajouter(ctx, img.to_rgba8(), Some(&nom));
                    self.ouvrir_editeur(ctx, self.historique.len() - 1);
                }
                Err(e) => self.statut = format!("Image illisible : {e}"),
            }
        }
    }

    fn supprimer(&mut self, index: usize) {
        if index >= self.historique.len() {
            return;
        }
        if let Some(chemin) = &self.historique[index].chemin {
            if let Err(e) = trash::delete(chemin) {
                self.statut = format!("Impossible de mettre à la corbeille : {e}");
                return;
            }
            projet::supprimer(chemin);
        }
        self.historique.remove(index);

        // Les indices après celui-ci reculent d'un cran.
        let index_editeur = self.editeur.as_ref().map(|ed| ed.index);
        match index_editeur {
            Some(e) if e == index => self.editeur = None,
            Some(e) if e > index => {
                if let Some(ed) = self.editeur.as_mut() {
                    ed.index -= 1;
                }
            }
            _ => {}
        }
        self.courante = if self.historique.is_empty() {
            None
        } else {
            Some(index.min(self.historique.len() - 1))
        };
        self.statut = "Capture mise à la corbeille".to_string();
    }

    // ───────────────────────── Sorties ─────────────────────────

    fn copier(&mut self, image: &RgbaImage) -> Result<(), String> {
        if self.presse_papier.is_none() {
            self.presse_papier = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        let presse_papier = self.presse_papier.as_mut().expect("initialisé juste avant");
        presse_papier
            .set_image(arboard::ImageData {
                width: image.width() as usize,
                height: image.height() as usize,
                bytes: std::borrow::Cow::Borrowed(image.as_raw()),
            })
            .map_err(|e| e.to_string())
    }

    fn copier_entree(&mut self, index: usize) {
        let Some(image) = self.image(index).cloned() else {
            return;
        };
        self.statut = match self.copier(&image) {
            Ok(()) => "Copiée dans le presse-papier".to_string(),
            Err(e) => format!("Presse-papier : {e}"),
        };
    }

    /// Enregistre l'entrée `index` : par-dessus son fichier, ou dans un nouveau.
    fn enregistrer(&mut self, index: usize) {
        let Some(image) = self.image(index).cloned() else {
            return;
        };
        let resultat = match self.historique[index].chemin.clone() {
            Some(p) => sortie::sauvegarder_sur(&image, &p).map(|_| p),
            None => sortie::sauvegarder(&image),
        };
        match resultat {
            Ok(p) => {
                // Les annotations restent modifiables : on garde le projet à côté.
                let nom = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.statut = format!("Enregistrée : {nom}");
                if let Some((base, calques)) = &self.historique[index].projet {
                    if let Err(e) = projet::enregistrer(&p, base, calques) {
                        self.statut = format!("Image enregistrée, annotations non gardées : {e}");
                    }
                }
                self.historique[index].chemin = Some(p);
            }
            Err(e) => self.statut = e,
        }
        self.notifier_editeur();
    }

    /// Montre le dernier message dans l'éditeur ouvert.
    fn notifier_editeur(&mut self) {
        let message = self.statut.clone();
        if let Some(ed) = self.editeur.as_mut() {
            ed.notifier(message);
        }
    }

    fn enregistrer_sous(&mut self, image: &RgbaImage) {
        let nom = format!(
            "capture_{}.png",
            chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
        );
        let choix = rfd::FileDialog::new()
            .set_title("Enregistrer sous")
            .set_directory(sortie::dossier_captures())
            .set_file_name(nom)
            .add_filter("Image PNG", &["png"])
            .save_file();
        let Some(mut chemin) = choix else {
            return;
        };
        let est_png = chemin
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if !est_png {
            chemin.set_extension("png");
        }
        self.statut = match sortie::sauvegarder_sur(image, &chemin) {
            Ok(()) => format!("Enregistrée sous {}", chemin.display()),
            Err(e) => e,
        };
        self.notifier_editeur();
    }

    /// Remplace l'image d'une entrée (retour de l'éditeur).
    fn remplacer_image(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        image: RgbaImage,
        projet: Option<(RgbaImage, Calques)>,
        sauver: bool,
    ) {
        let Some(c) = self.historique.get_mut(index) else {
            return;
        };
        if projet.is_some() {
            c.projet = projet;
        }
        c.vignette = Some(texture_de(ctx, &bibliotheque::reduire(&image), "vignette"));
        c.apercu = Some(texture_de(ctx, &image, "apercu"));
        c.taille = Some([image.width(), image.height()]);
        c.image = Some(image);
        if sauver {
            self.enregistrer(index);
        }
    }

    // ───────────────────────── Éditeur ─────────────────────────

    fn ouvrir_editeur(&mut self, ctx: &egui::Context, index: usize) {
        // Un seul éditeur à la fois : on garde les retouches du précédent.
        if let Some(ancien) = self.editeur.take() {
            if let Some(image) = ancien.image_si_modifiee() {
                let etat = ancien.etat();
                self.remplacer_image(ctx, ancien.index, image, Some(etat), self.sauvegarde_auto);
            }
        }
        if index >= self.historique.len() {
            return;
        }

        // Annotations encore modifiables ? (en mémoire, sinon sur le disque)
        let en_memoire = self.historique[index].projet.clone();
        let sur_disque = || {
            self.historique[index]
                .chemin
                .as_deref()
                .and_then(projet::charger)
        };
        let (base, calques) = match en_memoire.or_else(sur_disque) {
            Some(p) => p,
            None => {
                let Some(image) = self.image(index).cloned() else {
                    return;
                };
                (image, Calques::default())
            }
        };
        let titre = format!("{NOM} – éditeur ({})", self.historique[index].nom);
        self.editeur = Some(Editeur::new(
            index,
            titre,
            base,
            calques,
            self.polices.clone(),
        ));
    }

    fn afficher_editeur(&mut self, ctx: &egui::Context) {
        // Pendant une capture, l'éditeur s'efface (il revient ensuite, intact).
        if !matches!(self.etape, Etape::Repos) || self.enregistrement.is_some() {
            return;
        }
        let Some(editeur) = self.editeur.as_mut() else {
            return;
        };
        let index = editeur.index;
        let titre = editeur.titre.clone();
        let action = ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("editeur"),
            egui::ViewportBuilder::default()
                .with_title(titre)
                .with_app_id("capto")
                .with_icon(icone_app())
                .with_inner_size([1200.0, 800.0]),
            |ctx, _classe| editeur.ui(ctx),
        );
        match action {
            editeur::Action::Rien => {}
            editeur::Action::Copier(image) => {
                self.statut = match self.copier(&image) {
                    Ok(()) => "Copiée dans le presse-papier".to_string(),
                    Err(e) => format!("Presse-papier : {e}"),
                };
                self.notifier_editeur();
            }
            editeur::Action::Enregistrer(image) => {
                let etat = self.editeur.as_ref().map(|e| e.etat());
                self.remplacer_image(ctx, index, image, etat, true);
            }
            editeur::Action::EnregistrerSous(image) => {
                self.enregistrer_sous(&image);
            }
            editeur::Action::Fermer(image) => {
                if let Some(image) = image {
                    let etat = self.editeur.as_ref().map(|e| e.etat());
                    self.remplacer_image(ctx, index, image, etat, self.sauvegarde_auto);
                }
                self.editeur = None;
            }
        }
    }

    // ───────────────────── Commandes externes ─────────────────────

    fn lire_commandes(&mut self, ctx: &egui::Context) {
        if let Some(mode) = self.commande_initiale.take() {
            self.lancer_capture(ctx, mode);
        }
        let Some(rx) = &self.commandes else { return };
        let recues: Vec<String> = rx.try_iter().collect();
        for commande in recues {
            if let Some(mode) = ModeCapture::depuis_texte(&commande) {
                self.lancer_capture(ctx, mode);
            } else if commande == "afficher" {
                self.ouvrir_fenetre(ctx);
            } else if commande == "stop" {
                if let Some(e) = self.enregistrement.as_mut() {
                    e.arreter();
                }
            }
        }
    }

    fn delai_suivant(&mut self) {
        let i = DELAIS.iter().position(|d| *d == self.delai).unwrap_or(0);
        self.delai = DELAIS[(i + 1) % DELAIS.len()];
    }

    // ───────────────────────── Fenêtres ─────────────────────────

    /// Transparent + traversable pendant la capture.
    fn appliquer_fantome(&mut self, ctx: &egui::Context) {
        // Invisible et traversable : pendant une capture, ou si l'utilisateur a
        // caché le widget (sauf pendant un enregistrement : il faut le bouton Arrêter).
        let cache = !self.widget_visible && self.enregistrement.is_none();
        let fantome = !matches!(self.etape, Etape::Repos) || cache;
        if fantome == self.fantome_applique {
            return;
        }
        self.fantome_applique = fantome;
        ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(fantome));
        if !fantome {
            self.garder_devant(ctx);
        }
    }

    /// Redemande « toujours au premier plan » pour le widget : après une
    /// capture, une fenêtre plein écran ou un changement de bureau, GNOME
    /// l'oublie parfois.
    fn garder_devant(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd_to(
            egui::ViewportId::ROOT,
            egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop),
        );
        demander_premier_plan();
        self.dernier_rappel_devant = Instant::now();
    }

    /// Ouvre la grande fenêtre (ou la ramène devant si elle l'est déjà).
    fn ouvrir_fenetre(&mut self, ctx: &egui::Context) {
        if self.fenetre_ouverte {
            ctx.send_viewport_cmd_to(id_fenetre(), egui::ViewportCommand::Focus);
        }
        self.fenetre_ouverte = true;
        ctx.request_repaint();
    }

    /// La grande fenêtre : une fenêtre à part, le widget reste toujours là.
    /// Elle s'efface pendant une capture et revient ensuite.
    fn afficher_fenetre(&mut self, ctx: &egui::Context) {
        if !self.fenetre_ouverte
            || !matches!(self.etape, Etape::Repos)
            || self.enregistrement.is_some()
        {
            return;
        }
        ctx.show_viewport_immediate(
            id_fenetre(),
            egui::ViewportBuilder::default()
                .with_title(NOM)
                .with_app_id("capto")
                .with_icon(icone_app())
                .with_inner_size(TAILLE_FENETRE)
                .with_min_inner_size([720.0, 480.0]),
            |ctx, _classe| {
                theme::appliquer(ctx);
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.fenetre_ouverte = false;
                    return;
                }
                self.importer_deposes(ctx);
                self.dessiner_fenetre(ctx);
            },
        );
    }

    fn placer_widget(&self, ctx: &egui::Context) {
        let taille = if self.widget_deplie {
            WIDGET_DEPLIE
        } else {
            WIDGET_REPLIE
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(taille.into()));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos2(
            self.widget_centre_x - taille[0] / 2.0,
            self.widget_haut,
        )));
    }

    fn dessiner_widget(&mut self, ctx: &egui::Context) {
        // Position de départ : en haut, au centre de l'écran.
        if !self.widget_place {
            if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
                self.widget_centre_x = m.x / 2.0;
                // Juste sous la barre du haut de GNOME : depuis GNOME 50,
                // elle passe par-dessus le widget s'il est collé en haut.
                self.widget_haut = haut_barre_gnome(ctx.pixels_per_point());
                self.widget_place = true;
                self.placer_widget(ctx);
            }
        }

        // Pendant un enregistrement vidéo : barre rouge avec le bouton Arrêter.
        if self.enregistrement.is_some() {
            self.dessiner_widget_enregistrement(ctx);
            return;
        }

        // Se déplie au survol, se replie peu après le départ de la souris.
        let survol = ctx.input(|i| i.pointer.hover_pos().is_some());
        if survol {
            self.widget_quitte = None;
            if !self.widget_deplie {
                self.widget_deplie = true;
                self.placer_widget(ctx);
            } else if self.widget_glisse {
                // L'utilisateur l'a déplacé : on retient le nouvel endroit.
                if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                    if (r.width() - WIDGET_DEPLIE[0]).abs() < 2.0 {
                        self.widget_centre_x = r.center().x;
                        self.widget_haut = r.top();
                    }
                }
            }
        } else if self.widget_deplie {
            let depuis = *self.widget_quitte.get_or_insert_with(Instant::now);
            if depuis.elapsed() > Duration::from_millis(700) {
                self.widget_deplie = false;
                self.widget_glisse = false;
                self.widget_quitte = None;
                self.placer_widget(ctx);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let recent = self
            .succes
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if recent {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        let arrondi_bas = |r: f32| egui::Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: r,
            se: r,
        };

        if !self.widget_deplie {
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    let r = ui.max_rect();
                    let fond = if recent { theme::VERT } else { theme::accent() };
                    ui.painter().rect_filled(r, arrondi_bas(7.0), fond);
                    let icone = Rect::from_center_size(r.center(), vec2(10.0, 10.0));
                    icones::dessiner(ui.painter(), icone, Icone::Zone, Color32::WHITE);
                });
            return;
        }

        let mut mode: Option<ModeCapture> = None;
        let mut ouvrir = false;
        let mut glisse = false;
        let mut changer_delai = false;
        let delai = self.delai;

        let cadre = egui::Frame::none()
            .fill(theme::PANNEAU)
            .stroke(Stroke::new(1.0_f32, theme::BORDURE))
            .rounding(arrondi_bas(14.0))
            .inner_margin(egui::Margin::symmetric(8.0, 8.0));

        egui::CentralPanel::default().frame(cadre).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // Poignée : six points, on l'attrape pour déplacer le widget.
                let (zone, poignee) = ui.allocate_exact_size(vec2(14.0, 30.0), Sense::drag());
                for ligne in 0..3 {
                    for colonne in 0..2 {
                        let centre = zone.left_top()
                            + vec2(4.0 + 6.0 * colonne as f32, 8.0 + 7.0 * ligne as f32);
                        ui.painter().circle_filled(centre, 1.6, theme::TEXTE_DOUX);
                    }
                }
                if poignee.drag_started() {
                    glisse = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                poignee
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text("Glisser pour déplacer");

                if theme::bouton(ui, Icone::Zone, Some("Zone"), Genre::Principal)
                    .on_hover_text("Tracer un rectangle (Impr. écran)")
                    .clicked()
                {
                    mode = Some(ModeCapture::Zone);
                }
                if cfg!(target_os = "linux")
                    && theme::bouton(ui, Icone::Fenetre, None, Genre::Normal)
                        .on_hover_text("Fenêtre")
                        .clicked()
                {
                    mode = Some(ModeCapture::Fenetre);
                }
                if theme::bouton(ui, Icone::Ecran, None, Genre::Normal)
                    .on_hover_text("Tout l'écran")
                    .clicked()
                {
                    mode = Some(ModeCapture::Ecran);
                }
                if theme::bouton(ui, Icone::Video, None, Genre::Normal)
                    .on_hover_text("Vidéo (zone ou écran entier)")
                    .clicked()
                {
                    mode = Some(ModeCapture::Video);
                }
                let (texte, genre) = if delai > 0 {
                    (Some(format!("{delai} s")), Genre::Actif)
                } else {
                    (None, Genre::Normal)
                };
                if theme::bouton(ui, Icone::Minuteur, texte.as_deref(), genre)
                    .on_hover_text("Retardateur (clic pour changer)")
                    .clicked()
                {
                    changer_delai = true;
                }
                theme::separateur(ui);
                if recent {
                    ui.label(RichText::new("✔").color(theme::VERT).size(16.0));
                }
                if theme::bouton(ui, Icone::Agrandir, None, Genre::Normal)
                    .on_hover_text("Ouvrir Capto (historique, réglages)")
                    .clicked()
                {
                    ouvrir = true;
                }
            });
        });

        if glisse {
            self.widget_glisse = true;
        }
        if changer_delai {
            self.delai_suivant();
        }
        if let Some(m) = mode {
            self.lancer_capture(ctx, m);
        }
        if ouvrir {
            self.ouvrir_fenetre(ctx);
        }
    }

    /// Le widget pendant un enregistrement : point rouge, chrono, Arrêter.
    fn dessiner_widget_enregistrement(&mut self, ctx: &egui::Context) {
        if !self.widget_deplie {
            self.widget_deplie = true;
            self.placer_widget(ctx);
        }
        let Some(e) = self.enregistrement.as_ref() else {
            return;
        };
        let duree = e.duree().as_secs();
        let preparation = matches!(e.etat(), video::Etat::Preparation);
        let finalisation = e.arret_demande();
        let en_pause = e.en_pause();
        let compte = self
            .compte_debut
            .map(|d| 3u64.saturating_sub(d.elapsed().as_secs()).max(1));
        let mut arreter = false;
        let mut basculer_pause = false;

        let cadre = egui::Frame::none()
            .fill(theme::PANNEAU)
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(200, 50, 50)))
            .rounding(egui::Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: 14.0,
                se: 14.0,
            })
            .inner_margin(egui::Margin::symmetric(12.0, 8.0));
        egui::CentralPanel::default().frame(cadre).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                // Point rouge qui clignote.
                let allume = (ui.input(|i| i.time) * 1.5) as i64 % 2 == 0;
                let rouge = if en_pause && compte.is_none() {
                    Color32::from_rgb(230, 160, 40)
                } else if allume || preparation {
                    Color32::from_rgb(235, 60, 60)
                } else {
                    Color32::from_rgb(120, 40, 40)
                };
                ui.painter().circle_filled(r.center(), 6.0, rouge);

                let texte = if finalisation {
                    "Finalisation de la vidéo…".to_string()
                } else if preparation {
                    "Préparation (choisis l'écran à partager)…".to_string()
                } else if let Some(n) = compte {
                    format!("Départ dans {n}…")
                } else if en_pause {
                    format!("PAUSE  {:02}:{:02}", duree / 60, duree % 60)
                } else {
                    format!("REC  {:02}:{:02}", duree / 60, duree % 60)
                };
                ui.label(RichText::new(texte).size(15.0).strong().color(theme::TEXTE));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if finalisation {
                        ui.spinner();
                    } else {
                        if theme::bouton(ui, Icone::Stop, Some("Arrêter"), Genre::Principal)
                            .clicked()
                        {
                            arreter = true;
                        }
                        if video::PAUSE_POSSIBLE && !preparation && compte.is_none() {
                            let (icone, texte) = if en_pause {
                                (Icone::Lire, "Reprendre")
                            } else {
                                (Icone::Pause, "Pause")
                            };
                            if theme::bouton(ui, icone, Some(texte), Genre::Normal).clicked() {
                                basculer_pause = true;
                            }
                        }
                    }
                });
            });
        });
        if arreter {
            if let Some(e) = self.enregistrement.as_mut() {
                e.arreter();
            }
        }
        if basculer_pause {
            if let Some(e) = self.enregistrement.as_mut() {
                let oui = !e.en_pause();
                e.mettre_en_pause(oui);
            }
        }
    }

    fn dessiner_fenetre(&mut self, ctx: &egui::Context) {
        if let Some(i) = self.courante {
            self.preparer_apercu(ctx, i);
        }

        // Les boutons notent l'action ; on l'exécute après avoir dessiné.
        let mut mode: Option<ModeCapture> = None;
        let mut copier = false;
        let mut enregistrer = false;
        let mut editer = false;
        let mut supprimer = false;
        let mut quitter = false;
        let mut installer_effets = false;
        let mut autoriser_effets = false;
        let mut verifier_effets = false;
        let mut tester_effets = false;
        let mut changer_delai = false;
        let mut installer_raccourci = false;
        let mut basculer_apercu_webcam = false;
        let mut retirer_autorisation = false;
        // Some(true) = tester le micro, Some(false) = tester le clic-clac.
        let mut lancer_test_son: Option<bool> = None;
        let mut essayer_declencheur = false;
        let mut changer_demarrage: Option<bool> = None;
        let delai = self.delai;

        // ── En-tête ──
        egui::TopBottomPanel::top("entete")
            .exact_height(62.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::FOND)
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    theme::entete_logo(ui);
                    ui.add_space(20.0);
                    if theme::bouton(ui, Icone::Zone, Some("Zone"), Genre::Principal)
                        .on_hover_text("Tracer un rectangle · Impr. écran")
                        .clicked()
                    {
                        mode = Some(ModeCapture::Zone);
                    }
                    if cfg!(target_os = "linux")
                        && theme::bouton(ui, Icone::Fenetre, Some("Fenêtre"), Genre::Normal)
                            .clicked()
                    {
                        mode = Some(ModeCapture::Fenetre);
                    }
                    if theme::bouton(ui, Icone::Ecran, Some("Écran"), Genre::Normal).clicked() {
                        mode = Some(ModeCapture::Ecran);
                    }
                    if theme::bouton(ui, Icone::Video, Some("Vidéo"), Genre::Normal)
                        .on_hover_text("Filmer une zone ou l'écran entier (MP4)")
                        .clicked()
                    {
                        mode = Some(ModeCapture::Video);
                    }
                    let (texte, genre) = if delai > 0 {
                        (format!("Délai {delai} s"), Genre::Actif)
                    } else {
                        ("Sans délai".to_string(), Genre::Normal)
                    };
                    if theme::bouton(ui, Icone::Minuteur, Some(&texte), genre)
                        .on_hover_text("Retardateur : pratique pour capturer un menu")
                        .clicked()
                    {
                        changer_delai = true;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let genre = if self.reglages_ouverts {
                            Genre::Actif
                        } else {
                            Genre::Normal
                        };
                        if theme::bouton(ui, Icone::Reglages, None, genre)
                            .on_hover_text("Réglages")
                            .clicked()
                        {
                            self.reglages_ouverts = !self.reglages_ouverts;
                            if self.reglages_ouverts {
                                self.etat_effets = Some(effets::etat());
                            }
                        }
                    });
                });
            });

        // ── Barre d'état ──
        egui::TopBottomPanel::bottom("statut")
            .frame(
                egui::Frame::none()
                    .fill(theme::FOND)
                    .inner_margin(egui::Margin::symmetric(16.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::discret(&self.statut));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::discret("Glisse une image ici pour l'annoter"));
                    });
                });
            });

        // ── Historique (galerie) : onglets Images / Vidéos ──
        let mut nouvelle = None;
        let mut double_clic = false;
        let mut nouvelle_video = None;
        let mut lire_video = false;
        let mut gif = false;
        let mut ouvrir_gif = false;
        let mut supprimer_video = false;
        let mut couper_video = false;
        let mut action_montage = montage::Action::Rien;
        let export_en_cours = self.export_gif.is_some();
        egui::SidePanel::left("historique")
            .resizable(true)
            .default_width(260.0)
            .width_range(190.0..=420.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::PANNEAU)
                    .inner_margin(egui::Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (onglet, nom, n) in [
                        (Onglet::Images, "Images", self.historique.len()),
                        (Onglet::Videos, "Vidéos", self.videos.len()),
                    ] {
                        let texte = RichText::new(format!("{nom}  {n}")).size(15.0);
                        if ui.selectable_label(self.onglet == onglet, texte).clicked() {
                            self.onglet = onglet;
                        }
                    }
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.onglet {
                        Onglet::Images => {
                            for i in (0..self.historique.len()).rev() {
                                let rep = carte(ui, &self.historique[i], self.courante == Some(i));
                                if rep.clicked() {
                                    nouvelle = Some(i);
                                }
                                if rep.double_clicked() {
                                    nouvelle = Some(i);
                                    double_clic = true;
                                }
                            }
                            if self.historique.is_empty() {
                                ui.label(theme::discret("Rien pour l'instant."));
                            }
                        }
                        Onglet::Videos => {
                            for i in (0..self.videos.len()).rev() {
                                let rep = carte_video(
                                    ui,
                                    &self.videos[i],
                                    self.video_courante == Some(i),
                                );
                                if rep.clicked() {
                                    nouvelle_video = Some(i);
                                }
                                if rep.double_clicked() {
                                    nouvelle_video = Some(i);
                                    lire_video = true;
                                }
                            }
                            if self.videos.is_empty() {
                                ui.label(theme::discret(
                                    "Aucune vidéo. Clique sur « Vidéo » pour filmer.",
                                ));
                            }
                        }
                    });
            });
        if nouvelle.is_some() {
            self.courante = nouvelle;
        }
        if nouvelle_video.is_some() {
            self.video_courante = nouvelle_video;
        }

        // ── Aperçu ──
        let onglet = self.onglet;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::FOND)
                    .inner_margin(egui::Margin::same(18.0)),
            )
            .show(ctx, |ui| match (onglet, self.courante, self.video_courante) {
                (Onglet::Videos, _, Some(i)) => {
                    // Éditeur vidéo ouvert sur cette vidéo : il prend toute la place.
                    if let Some(m) = self.montage.as_mut() {
                        if m.chemin == self.videos[i].chemin {
                            action_montage = m.ui(ui);
                            return;
                        }
                    }
                    let v = &self.videos[i];
                    let gif_existe = video::chemin_gif(&v.chemin).exists();
                    // Ligne 1 : titre. Ligne 2 : actions, de gauche à droite
                    // (toujours visibles, même dans une fenêtre étroite).
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&v.nom).size(18.0).strong().color(theme::TEXTE));
                        ui.label(theme::discret(
                            v.chemin
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string(),
                        ));
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::bouton(ui, Icone::Lire, Some("Lire"), Genre::Principal).clicked() {
                            lire_video = true;
                        }
                        if theme::bouton(ui, Icone::Ciseaux, Some("Couper / Exporter"), Genre::Normal)
                            .on_hover_text(
                                "Couper le début et la fin, choisir le format, la qualité, la taille…",
                            )
                            .clicked()
                        {
                            couper_video = true;
                        }
                        let texte_gif = if export_en_cours {
                            "Export…"
                        } else if gif_existe {
                            "Refaire le GIF"
                        } else {
                            "GIF rapide"
                        };
                        if theme::bouton(ui, Icone::Gif, Some(texte_gif), Genre::Normal)
                            .on_hover_text("12 images/s, 960 px de large au plus")
                            .clicked()
                            && !export_en_cours
                        {
                            gif = true;
                        }
                        if gif_existe
                            && theme::bouton(ui, Icone::Gif, Some("Voir le GIF"), Genre::Normal)
                                .clicked()
                        {
                            ouvrir_gif = true;
                        }
                        theme::separateur(ui);
                        if theme::bouton(ui, Icone::Dossier, None, Genre::Normal)
                            .on_hover_text("Ouvrir le dossier des vidéos")
                            .clicked()
                        {
                            sortie::ouvrir_dossier(&video::dossier_videos());
                        }
                        if theme::bouton(ui, Icone::Corbeille, None, Genre::Normal)
                            .on_hover_text("Mettre à la corbeille")
                            .clicked()
                        {
                            supprimer_video = true;
                        }
                    });
                    ui.add_space(10.0);
                    let zone = ui.available_rect_before_wrap();
                    match &v.vignette {
                        Some(t) => {
                            let taille = t.size_vec2();
                            let s = (zone.width() / taille.x).min(zone.height() / taille.y);
                            let r = Rect::from_center_size(zone.center(), taille * s);
                            egui::Image::new(egui::load::SizedTexture::from_handle(t))
                                .rounding(8.0)
                                .paint_at(ui, r);
                            // Gros bouton « lecture » par-dessus.
                            let centre = r.center();
                            ui.painter()
                                .circle_filled(centre, 34.0, Color32::from_black_alpha(150));
                            icones::dessiner(
                                ui.painter(),
                                Rect::from_center_size(centre + vec2(3.0, 0.0), vec2(34.0, 34.0)),
                                Icone::Lire,
                                Color32::WHITE,
                            );
                            if ui.interact(r, ui.id().with("lire"), Sense::click()).clicked() {
                                lire_video = true;
                            }
                        }
                        None => {
                            // (Pas de roue qui tourne : elle redessinait sans fin
                            // quand une vidéo n'a pas d'aperçu.)
                            ui.centered_and_justified(|ui| {
                                ui.label(theme::discret("Aperçu indisponible"))
                            });
                        }
                    }
                }
                (Onglet::Videos, _, None) => {
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() / 2.0 - 110.0).max(0.0));
                        let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                        ui.painter().rect_filled(r, 18.0, theme::CARTE);
                        icones::dessiner(ui.painter(), r.shrink(18.0), Icone::Video, theme::accent());
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Aucune vidéo pour l'instant")
                                .size(20.0)
                                .color(theme::TEXTE),
                        );
                        ui.label(theme::discret(
                            "Choisis une zone (ou Entrée pour tout l'écran), puis Arrêter dans le widget.",
                        ));
                        ui.add_space(14.0);
                        if theme::bouton(ui, Icone::Video, Some("Filmer l'écran"), Genre::Principal)
                            .clicked()
                        {
                            mode = Some(ModeCapture::Video);
                        }
                    });
                }
                (Onglet::Images, Some(i), _) => {
                    let c = &self.historique[i];
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&c.nom)
                                .size(18.0)
                                .strong()
                                .color(theme::TEXTE),
                        );
                        if let Some([w, h]) = c.taille {
                            ui.label(theme::discret(format!("{w} × {h} px")));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::bouton(ui, Icone::Corbeille, None, Genre::Normal)
                                .on_hover_text("Mettre à la corbeille")
                                .clicked()
                            {
                                supprimer = true;
                            }
                            if theme::bouton(ui, Icone::Dossier, None, Genre::Normal)
                                .on_hover_text("Ouvrir le dossier")
                                .clicked()
                            {
                                sortie::ouvrir_dossier(&sortie::dossier_captures());
                            }
                            if theme::bouton(ui, Icone::Enregistrer, None, Genre::Normal)
                                .on_hover_text("Enregistrer")
                                .clicked()
                            {
                                enregistrer = true;
                            }
                            if theme::bouton(ui, Icone::Copier, Some("Copier"), Genre::Normal)
                                .clicked()
                            {
                                copier = true;
                            }
                            if theme::bouton(ui, Icone::Editer, Some("Éditer"), Genre::Principal)
                                .clicked()
                            {
                                editer = true;
                            }
                        });
                    });
                    ui.add_space(10.0);

                    let zone = ui.available_rect_before_wrap();
                    if let Some(t) = &c.apercu {
                        let taille = t.size_vec2();
                        let s = (zone.width() / taille.x)
                            .min(zone.height() / taille.y)
                            .min(1.0);
                        let r = Rect::from_center_size(zone.center(), taille * s);
                        ui.painter().rect_filled(r.expand(1.0), 9.0, theme::BORDURE);
                        egui::Image::new(egui::load::SizedTexture::from_handle(t))
                            .rounding(8.0)
                            .paint_at(ui, r);
                    } else {
                        // Pas de roue qui tourne : elle redessine la fenêtre
                        // sans arrêt. L'aperçu s'affichera dès qu'il est prêt.
                        let texte = if c.illisible {
                            "Image illisible (fichier abîmé ou déplacé)"
                        } else {
                            "Chargement de l'aperçu…"
                        };
                        ui.centered_and_justified(|ui| ui.label(theme::discret(texte)));
                    }
                }
                (Onglet::Images, None, _) => {
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() / 2.0 - 110.0).max(0.0));
                        let (r, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
                        icones::logo(ui.painter(), r, theme::accent());
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new("Aucune capture pour l'instant")
                                .size(20.0)
                                .color(theme::TEXTE),
                        );
                        ui.label(theme::discret(
                            "Appuie sur Impr. écran, clique sur Zone, ou glisse une image ici.",
                        ));
                        ui.add_space(14.0);
                        if theme::bouton(
                            ui,
                            Icone::Zone,
                            Some("Nouvelle capture"),
                            Genre::Principal,
                        )
                        .clicked()
                        {
                            mode = Some(ModeCapture::Zone);
                        }
                    });
                }
            });

        // ── Réglages ──
        if self.reglages_ouverts {
            let mut ouvert = true;
            egui::Window::new("Réglages")
                .open(&mut ouvert)
                .default_width(380.0)
                .collapsible(false)
                .resizable(false)
                .vscroll(true)
                .max_height(560.0)
                .anchor(Align2::RIGHT_TOP, vec2(-16.0, 70.0))
                .show(ctx, |ui| {
                    // Onglets
                    ui.horizontal_wrapped(|ui| {
                        for o in OngletReglages::TOUS {
                            ui.selectable_value(&mut self.onglet_reglages, o, o.nom());
                        }
                    });
                    ui.separator();
                    ui.add_space(4.0);
                    match self.onglet_reglages {
                        OngletReglages::Capture => {
                            ui.label(RichText::new("Après une capture").strong());
                            ui.checkbox(&mut self.copie_auto, "Copier dans le presse-papier");
                            ui.checkbox(&mut self.sauvegarde_auto, "Enregistrer automatiquement");
                            ui.checkbox(&mut self.editeur_auto, "Ouvrir l'éditeur");
                            ui.add_space(6.0);
                            ui.label(RichText::new("Format des images").strong());
                            for f in sortie::FormatImage::TOUS {
                                ui.radio_value(&mut self.format_image, f, f.nom());
                            }
                            ui.add_space(6.0);
                            ui.label(RichText::new("Déclencheur").strong());
                            ui.checkbox(&mut self.son, "Son « clic-clac » d'appareil photo");
                            ui.checkbox(&mut self.flash, "Flash blanc à l'écran");
                            ui.horizontal(|ui| {
                                if ui.small_button("Essayer").clicked() {
                                    essayer_declencheur = true;
                                }
                                if ui
                                    .add_enabled(
                                        self.test_son.is_none(),
                                        egui::Button::new("Tester le son").small(),
                                    )
                                    .on_hover_text("Joue le clic-clac et dit quel lecteur a servi")
                                    .clicked()
                                {
                                    lancer_test_son = Some(false);
                                }
                            });
                            if let Some(m) = &self.message_son {
                                ui.label(theme::discret(m.as_str()));
                            }
                        }
                        OngletReglages::Effets => {
                            ui.label(RichText::new("Sur chaque nouvelle capture").strong());
                            ui.label(theme::discret(
                                "Posés comme des retouches : on peut les enlever dans l'éditeur.",
                            ));
                            let e = &mut self.effets_auto;
                            ui.checkbox(&mut e.ombre, "Ombre portée");
                            ui.checkbox(&mut e.coins, "Coins arrondis");
                            ui.checkbox(&mut e.bordure, "Bordure");
                            ui.checkbox(&mut e.dechire, "Papier déchiré");
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Filigrane").strong());
                            let f = &mut self.filigrane;
                            ui.checkbox(&mut f.actif, "Signer chaque capture");
                            ui.checkbox(&mut f.videos, "Signer aussi les vidéos");
                            ui.add_enabled_ui(f.actif || f.videos, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Texte");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut f.texte)
                                            .desired_width(200.0)
                                            .hint_text("© Mon nom"),
                                    );
                                });
                                egui::Grid::new("filigrane").num_columns(2).show(ui, |ui| {
                                    ui.label("Coin");
                                    egui::ComboBox::from_id_salt("filigrane-coin")
                                        .width(150.0)
                                        .selected_text(f.coin.nom())
                                        .show_ui(ui, |ui| {
                                            for c in reglages::Coin::TOUS {
                                                ui.selectable_value(&mut f.coin, c, c.nom());
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("Taille");
                                    egui::ComboBox::from_id_salt("filigrane-taille")
                                        .width(150.0)
                                        .selected_text(f.taille.nom())
                                        .show_ui(ui, |ui| {
                                            for t in reglages::TailleFiligrane::TOUTES {
                                                ui.selectable_value(&mut f.taille, t, t.nom());
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("Couleur");
                                    egui::ComboBox::from_id_salt("filigrane-couleur")
                                        .width(150.0)
                                        .selected_text(f.couleur.nom())
                                        .show_ui(ui, |ui| {
                                            for c in reglages::CouleurFiligrane::TOUTES {
                                                ui.selectable_value(&mut f.couleur, c, c.nom());
                                            }
                                        });
                                    ui.end_row();
                                });
                            });
                        }
                        OngletReglages::Video => {
                        ui.label(RichText::new("Vidéo").strong());
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.micro, "Enregistrer le son du micro");
                            let texte = if self.test_son.is_some() {
                                "Test en cours…"
                            } else {
                                "Tester le micro (3 s)"
                            };
                            if ui
                                .add_enabled(self.test_son.is_none(), egui::Button::new(texte).small())
                                .on_hover_text("Parle 3 secondes : Capto mesure le niveau puis te fait réécouter")
                                .clicked()
                            {
                                lancer_test_son = Some(true);
                            }
                        });
                        if let Some(m) = &self.message_son {
                            ui.label(theme::discret(m.as_str()));
                        }
                        if cfg!(target_os = "linux") {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Webcam").strong());
                            let w = &mut self.webcam;
                            ui.checkbox(&mut w.actif, "Bulle webcam pendant l'enregistrement");
                            ui.add_enabled_ui(w.actif || self.apercu_webcam, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Caméra");
                                    let appareils = webcam::appareils();
                                    egui::ComboBox::from_id_salt("webcam-appareil")
                                        .width(130.0)
                                        .selected_text(w.appareil.as_str())
                                        .show_ui(ui, |ui| {
                                            if appareils.is_empty() {
                                                ui.label("Aucune caméra trouvée");
                                            }
                                            for a in appareils {
                                                let nom = a.clone();
                                                ui.selectable_value(&mut w.appareil, a, nom);
                                            }
                                        });
                                    ui.checkbox(&mut w.miroir, "Miroir");
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Taille");
                                    ui.add(egui::Slider::new(&mut w.taille, 140..=400).suffix(" px"));
                                });
                            });
                            let libelle = if self.apercu_webcam {
                                "Fermer l'aperçu"
                            } else {
                                "Aperçu de la webcam"
                            };
                            if ui.small_button(libelle).clicked() {
                                basculer_apercu_webcam = true;
                            }
                            ui.label(theme::discret(
                                "La bulle se déplace à la souris ; elle apparaît dans la vidéo.",
                            ));
                        }
                        ui.horizontal(|ui| {
                            ui.label("Qualité");
                            egui::ComboBox::from_id_salt("qualite-enregistrement")
                                .width(90.0)
                                .selected_text(self.qualite_enregistrement.nom())
                                .show_ui(ui, |ui| {
                                    for q in Qualite::TOUTES {
                                        ui.selectable_value(
                                            &mut self.qualite_enregistrement,
                                            q,
                                            q.nom(),
                                        );
                                    }
                                });
                            ui.label("Images/s");
                            egui::ComboBox::from_id_salt("ips-enregistrement")
                                .width(60.0)
                                .selected_text(self.ips_enregistrement.to_string())
                                .show_ui(ui, |ui| {
                                    for n in [60, 30, 24, 15] {
                                        ui.selectable_value(
                                            &mut self.ips_enregistrement,
                                            n,
                                            n.to_string(),
                                        );
                                    }
                                });
                        });
                        ui.label(theme::discret(format!(
                            "Vidéos dans {}",
                            video::dossier_videos().display()
                        )));
                        if cfg!(target_os = "linux")
                            && ui
                                .small_button("Oublier l'écran mémorisé")
                                .on_hover_text(
                                    "GNOME redemandera quel écran partager au prochain enregistrement",
                                )
                                .clicked()
                        {
                            self.statut = if video::oublier_ecran() {
                                "Écran oublié : GNOME redemandera au prochain enregistrement.".to_string()
                            } else {
                                "Aucun écran mémorisé.".to_string()
                            };
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("Effets pendant l'enregistrement").strong());
                        let o = &mut self.options_effets;
                        ui.checkbox(&mut o.clics, "Animer les clics (gauche, droit, milieu)");
                        ui.checkbox(&mut o.halo, "Halo autour du curseur");
                        ui.checkbox(&mut o.touches, "Touches du clavier (en bas au centre)");
                        if o.touches {
                            ui.indent("texte-tape", |ui| {
                                ui.checkbox(&mut o.texte_tape, "Montrer aussi le texte tapé")
                                    .on_hover_text(
                                        "Désactivé : seuls les raccourcis (Ctrl+C…) et les touches \
                                         spéciales s'affichent, jamais un mot de passe.",
                                    );
                                if o.texte_tape {
                                    ui.label(
                                        RichText::new("⚠ Un mot de passe tapé serait visible dans la vidéo.")
                                            .color(theme::accent_clair()),
                                    );
                                }
                            });
                        }
                        ui.checkbox(&mut o.roulette, "Roulette de la souris");
                        ui.checkbox(&mut o.comete, "Traînée de comète derrière le curseur");
                        ui.checkbox(&mut o.projecteur, "Projecteur (assombrit tout sauf le curseur)");
                        ui.checkbox(&mut o.compte_a_rebours, "Compte à rebours 3-2-1 avant de filmer");
                        ui.horizontal(|ui| {
                            ui.label("Couleur");
                            for a in theme::Accent::TOUS {
                                let (rect, rep) =
                                    ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                let p = ui.painter();
                                if o.couleur == a {
                                    p.circle_stroke(rect.center(), 10.0, Stroke::new(1.5_f32, theme::TEXTE));
                                }
                                p.circle_filled(rect.center(), 7.0, a.couleur());
                                if rep.on_hover_text(a.nom()).clicked() {
                                    o.couleur = a;
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Taille");
                            for t in effets::TailleEffets::TOUTES {
                                ui.selectable_value(&mut o.taille, t, t.nom());
                            }
                        });
                        let besoin_peripheriques = o.touches || o.roulette;
                        if let Some(etat) = self.etat_effets {
                            let vert = theme::VERT;
                            let orange = theme::accent_clair();
                            match etat.extension {
                                effets::EtatExtension::Prete => {
                                    ui.label(RichText::new("✔ Extension GNOME active").color(vert));
                                }
                                effets::EtatExtension::AReconnecter => {
                                    ui.label(
                                        RichText::new(
                                            "Extension installée : déconnecte-toi puis reconnecte-toi une fois.",
                                        )
                                        .color(orange),
                                    );
                                }
                                effets::EtatExtension::AMettreAJour => {
                                    ui.label(
                                        RichText::new(
                                            "Nouveaux effets (comète, projecteur, couleur, taille) : \
                                             déconnecte-toi puis reconnecte-toi une fois pour les charger.",
                                        )
                                        .color(orange),
                                    );
                                }
                                effets::EtatExtension::Absente => {
                                    ui.label(theme::discret(
                                        "Les animations passent par une petite extension GNOME.",
                                    ));
                                    if ui.button("Installer les effets").clicked() {
                                        installer_effets = true;
                                    }
                                }
                                effets::EtatExtension::Indisponible => {
                                    ui.label(theme::discret("Effets disponibles seulement sous GNOME."));
                                }
                            }
                            if besoin_peripheriques && !etat.peripheriques {
                                ui.label(
                                    RichText::new("Clavier et roulette : autorisation nécessaire.")
                                        .color(orange),
                                );
                                ui.label(theme::discret(
                                    "Capto doit pouvoir lire clavier et souris. Attention : \
                                     les mots de passe tapés pendant un enregistrement \
                                     apparaîtraient dans la vidéo.",
                                ));
                                if ui
                                    .button("Autoriser (mot de passe, sans déconnexion)")
                                    .clicked()
                                {
                                    autoriser_effets = true;
                                }
                            }
                        }
                        if let Some(etat) = self.etat_effets {
                            if etat.peripheriques {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("✔ Clavier et roulette accessibles")
                                            .color(theme::VERT),
                                    );
                                    if ui
                                        .small_button("Retirer l'autorisation")
                                        .on_hover_text("Capto ne pourra plus lire le clavier ni la souris")
                                        .clicked()
                                    {
                                        retirer_autorisation = true;
                                    }
                                });
                            }
                        }
                        ui.horizontal(|ui| {
                            let en_test = self.test_effets.is_some();
                            if ui
                                .add_enabled(!en_test, egui::Button::new("Tester les effets (8 s)"))
                                .on_hover_text("Clique, tape, fais défiler : les effets s'affichent sans enregistrer")
                                .clicked()
                            {
                                tester_effets = true;
                            }
                            if ui.small_button("Vérifier l'état").clicked() {
                                verifier_effets = true;
                            }
                        });
                        if let Some(m) = &self.message_effets {
                            ui.label(theme::discret(m.as_str()));
                        }
                        }
                        OngletReglages::Apparence => {
                            ui.label(RichText::new("Widget").strong());
                            ui.checkbox(
                                &mut self.widget_visible,
                                "Afficher le widget en haut de l'écran",
                            );
                            if !self.widget_visible {
                                ui.label(theme::discret(
                                    "Caché : Capto reste actif. Utilise Impr. écran, tes \
                                     raccourcis ou le menu des applications pour l'ouvrir. \
                                     Pendant une vidéo, la barre Arrêter s'affiche quand même.",
                                ));
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Couleur d'accent").strong());
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for a in theme::Accent::TOUS {
                                    let (rect, rep) =
                                        ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                                    let p = ui.painter();
                                    if self.accent == a {
                                        p.circle_stroke(
                                            rect.center(),
                                            15.5,
                                            Stroke::new(2.0_f32, theme::TEXTE),
                                        );
                                    }
                                    let rayon = if rep.hovered() { 12.5 } else { 11.5 };
                                    p.circle_filled(rect.center(), rayon, a.couleur());
                                    if rep.on_hover_text(a.nom()).clicked() {
                                        self.accent = a;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(theme::discret(format!(
                                "Choisie : {}. Le widget, les boutons et les sélections suivent.",
                                self.accent.nom()
                            )));
                        }
                        OngletReglages::Systeme => {
                            ui.label(RichText::new("Widget").strong());
                            ui.checkbox(
                                &mut self.widget_visible,
                                "Afficher le widget en haut de l'écran",
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new("Diagnostic").strong());
                            let ips = self.compteur_images.2;
                            let (texte, couleur) = if ips > 20 {
                                (
                                    format!("Redessins : {ips} par seconde — Capto tourne en boucle"),
                                    Color32::from_rgb(230, 80, 70),
                                )
                            } else {
                                (
                                    format!("Redessins : {ips} par seconde — normal"),
                                    theme::VERT,
                                )
                            };
                            ui.label(RichText::new(texte).color(couleur));
                            ui.label(theme::discret(
                                "Au repos (souris immobile), ce nombre doit rester bas. \
                                 Il ne se met à jour que si Capto se redessine.",
                            ));
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Démarrage").strong());
                            let mut demarrage = self.demarrage;
                            if ui
                                .checkbox(&mut demarrage, format!("Lancer {NOM} avec Ubuntu (en widget)"))
                                .changed()
                            {
                                changer_demarrage = Some(demarrage);
                            }
                            if let Some(m) = &self.message_systeme {
                                ui.label(theme::discret(m.as_str()));
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Raccourcis clavier").strong());
                            let rc = &mut self.raccourcis;
                            egui::Grid::new("raccourcis").num_columns(2).show(ui, |ui| {
                                for (nom, valeur) in [
                                    ("Zone", &mut rc.zone),
                                    ("Écran entier", &mut rc.ecran),
                                    ("Fenêtre", &mut rc.fenetre),
                                    ("Vidéo (démarrer / arrêter)", &mut rc.video),
                                ] {
                                    ui.label(nom);
                                    ui.horizontal(|ui| {
                                        egui::ComboBox::from_id_salt(("raccourci", nom))
                                            .width(130.0)
                                            .selected_text(reglages::nom_raccourci(valeur))
                                            .show_ui(ui, |ui| {
                                                for p in reglages::RACCOURCIS_PROPOSES {
                                                    ui.selectable_value(
                                                        valeur,
                                                        p.to_string(),
                                                        reglages::nom_raccourci(p),
                                                    );
                                                }
                                            });
                                        ui.add(
                                            egui::TextEdit::singleline(valeur)
                                                .desired_width(110.0)
                                                .hint_text("<Ctrl><Alt>k"),
                                        )
                                        .on_hover_text(
                                            "Autre touche, au format GNOME : <Ctrl>, <Shift>, <Alt>, <Super> puis la touche",
                                        );
                                    });
                                    ui.end_row();
                                }
                            });
                            if ui.button("Appliquer les raccourcis").clicked() {
                                installer_raccourci = true;
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(RichText::new("Dossier").strong());
                            ui.label(theme::discret(
                                sortie::dossier_captures().display().to_string(),
                            ));
                            if ui.button("Ouvrir le dossier des captures").clicked() {
                                sortie::ouvrir_dossier(&sortie::dossier_captures());
                            }
                            ui.add_space(6.0);
                            ui.separator();
                            ui.label(theme::discret(
                                "Fermer cette fenêtre garde le widget en haut de l'écran.",
                            ));
                            if ui.button(format!("Quitter {NOM}")).clicked() {
                                quitter = true;
                            }
                            ui.add_space(6.0);
                            ui.label(theme::discret(format!(
                                "{NOM} {} · réglages gardés automatiquement",
                                env!("CARGO_PKG_VERSION")
                            )));
                        }
                    }
                });
            if !ouvert {
                self.reglages_ouverts = false;
            }
        }

        // ── Actions ──
        if changer_delai {
            self.delai_suivant();
        }
        if let Some(m) = mode {
            self.lancer_capture(ctx, m);
        }
        if let Some(i) = self.courante {
            if editer || double_clic {
                self.ouvrir_editeur(ctx, i);
            }
            if copier {
                self.copier_entree(i);
            }
            if enregistrer {
                self.enregistrer(i);
            }
            if supprimer {
                self.supprimer(i);
            }
        }
        if let Some(i) = self.video_courante {
            if let Some(v) = self.videos.get(i) {
                if lire_video {
                    sortie::lire_video(&v.chemin);
                }
                if ouvrir_gif {
                    sortie::ouvrir(&video::chemin_gif(&v.chemin));
                }
            }
            if gif {
                self.lancer_export_gif(ctx, i);
            }
            if couper_video {
                if let Some(v) = self.videos.get(i) {
                    match Montage::ouvrir(&v.chemin, ctx, self.options_export) {
                        Ok(m) => self.montage = Some(m),
                        Err(e) => self.statut = e,
                    }
                }
            }
            if supprimer_video {
                self.supprimer_video(i);
            }
        }
        match action_montage {
            montage::Action::Rien => {}
            montage::Action::Fermer => {
                if let Some(m) = self.montage.take() {
                    self.options_export = m.options;
                }
            }
            montage::Action::Fini(chemin) => {
                if let Some(m) = self.montage.take() {
                    self.options_export = m.options;
                }
                self.statut = format!(
                    "Exportée : {}",
                    chemin.file_name().unwrap_or_default().to_string_lossy()
                );
                // Les MP4 rejoignent la liste ; les WebM et GIF restent dans le dossier.
                let est_mp4 = chemin
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("mp4"));
                if est_mp4 {
                    self.ajouter_video(ctx, chemin);
                } else {
                    sortie::ouvrir_dossier(&video::dossier_videos());
                }
            }
        }
        if installer_effets {
            self.message_effets = Some(match effets::installer_extension() {
                Ok(m) | Err(m) => m,
            });
            verifier_effets = true;
        }
        if retirer_autorisation {
            self.message_effets = Some(match effets::retirer_autorisation() {
                Ok(m) | Err(m) => m,
            });
            verifier_effets = true;
        }
        if autoriser_effets {
            self.message_effets = Some(match effets::autoriser_peripheriques() {
                Ok(m) | Err(m) => m,
            });
            verifier_effets = true;
        }
        if verifier_effets {
            self.etat_effets = Some(effets::etat());
        }
        if tester_effets && self.test_effets.is_none() {
            self.test_effets = Some((
                effets::Session::demarrer(self.options_effets),
                Instant::now(),
            ));
            self.message_effets =
                Some("Essai en cours : clique, tape quelques lettres, fais défiler…".to_string());
        }
        if quitter {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }
        if essayer_declencheur {
            if self.son {
                son::jouer_declencheur();
            }
            if self.flash {
                self.flash_debut = Some(Instant::now());
            }
            if !self.son && !self.flash {
                self.statut = "Son et flash sont tous les deux coupés.".to_string();
            }
        }
        if let Some(actif) = changer_demarrage {
            match bureau::definir_demarrage(actif) {
                Ok(()) => {
                    self.demarrage = actif;
                    self.message_systeme = Some(if actif {
                        format!("{NOM} se lancera à la prochaine ouverture de session.")
                    } else {
                        format!("{NOM} ne se lancera plus tout seul.")
                    });
                }
                Err(e) => self.message_systeme = Some(e),
            }
        }
        if installer_raccourci {
            let m = match raccourci::installer(&self.raccourcis) {
                Ok(m) | Err(m) => m,
            };
            self.statut = m.clone();
            self.message_systeme = Some(m);
        }
        if let Some(micro) = lancer_test_son {
            let (tx, rx) = mpsc::channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let r = if micro {
                    son::tester_micro()
                } else {
                    son::tester_declencheur()
                };
                let _ = tx.send(r);
                ctx2.request_repaint_of(egui::ViewportId::ROOT);
            });
            self.test_son = Some(rx);
            self.message_son = Some(if micro {
                "Parle maintenant (3 secondes)…".to_string()
            } else {
                "Lecture du clic-clac…".to_string()
            });
        }
        if basculer_apercu_webcam {
            if self.apercu_webcam {
                self.apercu_webcam = false;
                if self.enregistrement.is_none() {
                    self.bulle = None;
                }
            } else {
                self.apercu_webcam = true;
                self.bulle = None;
                self.ouvrir_bulle(ctx);
            }
        }
    }
}

impl eframe::App for App {
    /// Fond transparent : coins arrondis du widget et effacement pendant la
    /// capture. En mode fenêtre, les panneaux couvrent tout.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Diagnostic (Réglages → Système) : combien de redessins par seconde.
        let (debut, n, _) = &mut self.compteur_images;
        *n += 1;
        if debut.elapsed() >= Duration::from_secs(1) {
            self.compteur_images = (Instant::now(), 0, *n);
        }
        theme::appliquer(ctx);
        self.lire_commandes(ctx);
        self.recevoir_vignettes(ctx);
        self.recevoir_vignettes_videos(ctx);
        self.suivre_enregistrement(ctx);
        self.suivre_export_gif();
        if let Some((_, debut)) = &self.test_effets {
            if debut.elapsed() > Duration::from_secs(8) {
                self.test_effets = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
        }
        self.importer_deposes(ctx);
        self.verifier_capture(ctx);
        self.afficher_selection(ctx);
        self.afficher_editeur(ctx);
        self.afficher_fenetre(ctx);
        self.afficher_flash(ctx);
        self.afficher_compte(ctx);
        // (Pas de rappel régulier du premier plan : GNOME redessine la
        // fenêtre à chaque fois et le widget clignotait. On le redemande
        // seulement après une capture, voir appliquer_fantome.)
        self.afficher_bulle(ctx);
        if let Some(rx) = &self.test_son {
            match rx.try_recv() {
                Ok(r) => {
                    self.message_son = Some(match r {
                        Ok(m) | Err(m) => m,
                    });
                    self.test_son = None;
                }
                Err(TryRecvError::Disconnected) => self.test_son = None,
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(200)),
            }
        }
        self.appliquer_fantome(ctx);
        let accent_avant = self.reglages_enregistres.accent;
        self.memoriser_reglages();
        if self.reglages_enregistres.accent != accent_avant {
            ctx.request_repaint();
        }

        // Pendant la capture, le widget ne dessine rien (il devient invisible).
        if self.fantome_applique {
            return;
        }
        self.dessiner_widget(ctx);
    }
}

/// Une carte de la galerie : vignette, date, dimensions.
fn carte(ui: &mut egui::Ui, c: &Capture, choisie: bool) -> egui::Response {
    let largeur = ui.available_width();
    let ratio = c.taille.map_or(0.5625, |[w, h]| h as f32 / w.max(1) as f32);
    let hauteur_image = ((largeur - 12.0) * ratio).clamp(50.0, 160.0);
    let (rect, rep) = ui.allocate_exact_size(vec2(largeur, hauteur_image + 36.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fond = if choisie {
            theme::CARTE
        } else if rep.hovered() {
            theme::SURVOL.gamma_multiply(0.6)
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, 10.0, fond);
        if choisie {
            p.rect_stroke(rect, 10.0, Stroke::new(1.5_f32, theme::accent()));
        }

        let zone = Rect::from_min_size(
            rect.min + vec2(6.0, 6.0),
            vec2(largeur - 12.0, hauteur_image),
        );
        match &c.vignette {
            Some(t) => {
                let taille = t.size_vec2();
                let s = (zone.width() / taille.x).min(zone.height() / taille.y);
                let r = Rect::from_center_size(zone.center(), taille * s);
                egui::Image::new(egui::load::SizedTexture::from_handle(t))
                    .rounding(6.0)
                    .paint_at(ui, r);
            }
            None => {
                p.rect_filled(zone, 6.0, theme::FOND);
            }
        }

        let y = zone.max.y + 9.0;
        p.text(
            pos2(rect.min.x + 10.0, y),
            Align2::LEFT_TOP,
            &c.nom,
            FontId::proportional(13.0),
            theme::TEXTE,
        );
        if let Some([w, h]) = c.taille {
            p.text(
                pos2(rect.max.x - 10.0, y),
                Align2::RIGHT_TOP,
                format!("{w}×{h}"),
                FontId::proportional(12.0),
                theme::TEXTE_DOUX,
            );
        }
    }
    rep.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn texture_de(ctx: &egui::Context, image: &RgbaImage, nom: &str) -> egui::TextureHandle {
    let taille = [image.width() as usize, image.height() as usize];
    ctx.load_texture(
        nom,
        egui::ColorImage::from_rgba_unmultiplied(taille, image.as_raw()),
        egui::TextureOptions::LINEAR,
    )
}

fn id_fenetre() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("fenetre-principale")
}

/// L'icône de l'application (le logo), calculée une seule fois.
pub fn icone_app() -> std::sync::Arc<egui::IconData> {
    static ICONE: std::sync::OnceLock<std::sync::Arc<egui::IconData>> = std::sync::OnceLock::new();
    ICONE
        .get_or_init(|| {
            let image = crate::rendu::logo(256);
            let (width, height) = image.dimensions();
            std::sync::Arc::new(egui::IconData {
                rgba: image.into_raw(),
                width,
                height,
            })
        })
        .clone()
}

/// Une carte de l'onglet Vidéos : image du début, badge lecture, date.
fn carte_video(ui: &mut egui::Ui, v: &Video, choisie: bool) -> egui::Response {
    let largeur = ui.available_width();
    let hauteur_image = ((largeur - 12.0) * 0.5625).clamp(50.0, 160.0);
    let (rect, rep) = ui.allocate_exact_size(vec2(largeur, hauteur_image + 36.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fond = if choisie {
            theme::CARTE
        } else if rep.hovered() {
            theme::SURVOL.gamma_multiply(0.6)
        } else {
            Color32::TRANSPARENT
        };
        p.rect_filled(rect, 10.0, fond);
        if choisie {
            p.rect_stroke(rect, 10.0, Stroke::new(1.5_f32, theme::accent()));
        }
        let zone = Rect::from_min_size(
            rect.min + vec2(6.0, 6.0),
            vec2(largeur - 12.0, hauteur_image),
        );
        match &v.vignette {
            Some(t) => {
                let taille = t.size_vec2();
                let s = (zone.width() / taille.x).min(zone.height() / taille.y);
                let r = Rect::from_center_size(zone.center(), taille * s);
                egui::Image::new(egui::load::SizedTexture::from_handle(t))
                    .rounding(6.0)
                    .paint_at(ui, r);
            }
            None => {
                p.rect_filled(zone, 6.0, theme::FOND);
            }
        }
        p.circle_filled(zone.center(), 16.0, Color32::from_black_alpha(150));
        icones::dessiner(
            p,
            Rect::from_center_size(zone.center() + vec2(1.5, 0.0), vec2(16.0, 16.0)),
            Icone::Lire,
            Color32::WHITE,
        );
        p.text(
            pos2(rect.min.x + 10.0, zone.max.y + 9.0),
            Align2::LEFT_TOP,
            &v.nom,
            FontId::proportional(13.0),
            theme::TEXTE,
        );
        if video::chemin_gif(&v.chemin).exists() {
            p.text(
                pos2(rect.max.x - 10.0, zone.max.y + 9.0),
                Align2::RIGHT_TOP,
                "GIF",
                FontId::proportional(12.0),
                theme::accent(),
            );
        }
    }
    rep.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Hauteur de la barre du haut de GNOME, en points : lue dans la « zone de
/// travail » que GNOME publie (_NET_WORKAREA), sinon 32 (sa hauteur habituelle).
fn haut_barre_gnome(pixels_par_point: f32) -> f32 {
    #[cfg(target_os = "linux")]
    {
        let sortie = std::process::Command::new("xprop")
            .args(["-root", "-notype", "_NET_WORKAREA"])
            .stderr(std::process::Stdio::null())
            .output();
        if let Ok(s) = sortie {
            // « _NET_WORKAREA = 0, 32, 1920, 1048, … » : le 2e nombre.
            let texte = String::from_utf8_lossy(&s.stdout);
            let y = texte
                .split('=')
                .nth(1)
                .and_then(|v| v.split(',').nth(1))
                .and_then(|v| v.trim().parse::<f32>().ok());
            if let Some(y) = y.filter(|y| *y > 0.0) {
                return (y / pixels_par_point.max(0.5)).clamp(0.0, 120.0);
            }
        }
        32.0
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pixels_par_point;
        0.0
    }
}

/// Demande à GNOME de garder le widget devant toutes les fenêtres et sur
/// tous les bureaux, comme le fait `wmctrl` (que GNOME 50 écoute, lui).
fn demander_premier_plan() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        use std::process::{Command, Stdio};
        for proprietes in ["add,above,sticky", "add,skip_taskbar,skip_pager"] {
            let _ = Command::new("wmctrl")
                .args(["-F", "-r", TITRE_WIDGET, "-b", proprietes])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    });
}
