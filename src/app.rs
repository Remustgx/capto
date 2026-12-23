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
use crate::lecteur;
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
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod enregistrements;
mod historique;
mod ui_accueil;
mod ui_maj;
mod ui_panneau;
mod ui_reglages;
use ui_maj::EtatMaj;

pub const NOM: &str = "Capto";
/// Titre (unique) de la fenêtre du widget : sert à la retrouver pour la
/// garder au premier plan.
pub const TITRE_WIDGET: &str = "Capto widget";

type ResultatCapture = Result<Vec<(Option<capture::Ecran>, RgbaImage)>, String>;

/// Languette repliée, collée en haut de l'écran.
pub const WIDGET_REPLIE: [f32; 2] = [150.0, 14.0];
/// Barre dépliée au survol (largeur de départ : elle prend ensuite celle de son contenu).
const WIDGET_DEPLIE: [f32; 2] = [415.0, 52.0];
/// Linux : sans mouvement de souris depuis ce temps, elle est jugée partie.
const SOURIS_IMMOBILE: Duration = Duration::from_millis(1500);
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
    /// Retouches gardées en mémoire mais pas encore écrites sur le disque.
    modifiee: bool,
}

/// Carte de la liste glissée hors de Capto.
enum Glisse {
    Image(usize),
    Video(usize),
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
            OngletReglages::Video => t!("Vidéo", "Video"),
            OngletReglages::Effets => t!("Effets", "Effects"),
            OngletReglages::Apparence => t!("Apparence", "Appearance"),
            OngletReglages::Systeme => t!("Système", "System"),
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
    /// Un sélecteur par écran capturé (Windows : tous les écrans).
    /// Fenêtres « différées » : seule celle qui reçoit la souris se redessine
    /// (en « immédiat », chaque mouvement redessinait tous les écrans).
    Selection {
        selecteurs: Vec<(Option<capture::Ecran>, Arc<Mutex<Selection>>)>,
        /// Le premier écran qui conclut (validé ou annulé), et son issue.
        issue: Arc<Mutex<Option<(usize, selection::Issue)>>>,
        pour_video: bool,
    },
    /// Windows : le sélecteur en fenêtres natives (`selecteur`).
    #[cfg(windows)]
    SelectionNative { pour_video: bool },
}

pub struct App {
    historique: Vec<Capture>,
    courante: Option<usize>,
    /// `courante` au tour précédent, pour libérer la mémoire quand elle change.
    courante_vue: Option<usize>,
    /// Mise à jour : vérification au démarrage, proposition, installation.
    maj: EtatMaj,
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
    langue: crate::langue::Langue,
    demarrage: bool,
    /// Widget affiché (réglage « Afficher le widget »).
    widget_visible: bool,
    /// Icône dans la barre du système (None : pas de zone d'icônes).
    barre: Option<crate::barre::Barre>,
    /// Panneau ouvert depuis l'icône de la barre.
    panneau: Option<ui_panneau::Panneau>,
    /// Diagnostic : redessins comptés pendant la seconde en cours, et la
    /// valeur de la seconde précédente.
    compteur_images: (Instant, u32, u32),
    /// Début de l'image précédente (plafond d'images/s sans vsync, Windows).
    derniere_image: Instant,
    message_systeme: Option<String>,
    webcam: reglages::Webcam,
    /// Bulle webcam affichée (pendant un enregistrement, ou en aperçu).
    bulle: Option<webcam::Bulle>,
    apercu_webcam: bool,
    /// Test du son ou du micro en cours (résultat attendu).
    test_son: Option<Receiver<Result<String, String>>>,
    message_son: Option<String>,
    raccourcis: reglages::Raccourcis,
    accueil_vu: bool,
    /// Dernière recherche de mise à jour (une au lancement, puis régulièrement).
    derniere_verif_maj: Instant,
    /// Rapport du dernier plantage, proposé à l'envoi (None : rien à signaler).
    plantage: Option<String>,
    envoi_plantages: bool,
    /// Page de l'accueil affichée (None : fermé).
    accueil: Option<usize>,
    /// Derniers réglages écrits sur le disque (pour n'écrire qu'aux changements).
    reglages_enregistres: Reglages,

    /// La grande fenêtre (historique, réglages) est-elle ouverte ?
    fenetre_ouverte: bool,
    fantome_applique: bool,
    widget_deplie: bool,
    widget_place: bool,
    widget_glisse: bool,
    /// Largeur du widget déplié, mesurée sur son contenu.
    widget_largeur: f32,
    widget_centre_x: f32,
    widget_haut: f32,
    /// Windows : disposition des écrans au dernier placement du widget.
    #[cfg(windows)]
    ecrans_vus: [i32; 5],
    widget_quitte: Option<Instant>,
    /// Dernier mouvement de la souris sur le widget.
    widget_bouge: Instant,
    /// Dernier repli du widget.
    widget_replie_le: Instant,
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
    /// Lecteur vidéo de l'onglet Vidéos (sur la vidéo choisie).
    lecteur: Option<lecteur::Lecteur>,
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
    /// Vidéos à mettre à la suite de celle choisie, dans l'ordre des clics.
    a_fusionner: Vec<PathBuf>,
    fusion: Option<Receiver<Result<PathBuf, String>>>,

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
        let mut r = Reglages::charger();
        // Une seule fois (nouvelle installation ou mise à jour) : Capto se lance
        // au démarrage ; si l'utilisateur le décoche ensuite, on n'y touche plus.
        if !r.demarrage_impose && bureau::definir_demarrage(true).is_ok() {
            r.demarrage = true;
            r.demarrage_impose = true;
            r.enregistrer();
        }
        // Une seule fois aussi (0.12.4) : le widget est affiché.
        if !r.widget_impose {
            r.widget = true;
            r.widget_impose = true;
            r.enregistrer();
        }
        crate::langue::definir(r.langue);
        theme::definir_accent(r.accent);
        sortie::definir_format(r.format_image);
        theme::appliquer(&cc.egui_ctx);
        let polices = Polices::charger();
        polices.installer(&cc.egui_ctx);
        raccourci::actualiser_en_arriere_plan();
        raccourci::activer_au_demarrage(&r.raccourcis);
        // Windows : la liste des caméras et micros (ffmpeg, ~1 s) se lit en
        // arrière-plan dès maintenant ; sinon la bulle webcam figeait
        // l'interface à sa première ouverture.
        if cfg!(windows) && (r.webcam.actif || r.micro) {
            let _ = webcam::appareils();
        }
        effets::mettre_a_jour_en_arriere_plan();
        crate::securite::resserrer_existants();
        // GNOME 50 ignore le « toujours au premier plan » envoyé à la création
        // de la fenêtre : on le redemande via wmctrl, au démarrage puis
        // toutes les 30 s (sans rien redessiner, donc sans clignotement).
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(1500));
            let mut bureau = xprop("_NET_DESKTOP_GEOMETRY");
            loop {
                demander_premier_plan();
                // Écran branché ou débranché : le widget revient en haut au centre.
                let ici = xprop("_NET_DESKTOP_GEOMETRY");
                if ici.is_some() && ici != bureau {
                    bureau = ici;
                    ipc::envoyer_local("replacer");
                }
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
                modifiee: false,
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
            courante_vue: None,
            maj: EtatMaj::demarrer(&cc.egui_ctx),
            etape: Etape::Repos,
            statut: tf!("{NOM} est prêt.", "{NOM} is ready."),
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
            langue: r.langue,
            // Le fichier d'autostart fait foi (on a pu l'effacer à la main).
            demarrage: bureau::demarrage_actif(),
            widget_visible: r.widget,
            barre: crate::barre::Barre::demarrer(),
            panneau: None,
            compteur_images: (Instant::now(), 0, 0),
            derniere_image: Instant::now(),
            message_systeme: None,
            webcam: r.webcam.clone(),
            bulle: None,
            apercu_webcam: false,
            test_son: None,
            message_son: None,
            raccourcis: r.raccourcis.clone(),
            accueil_vu: r.accueil_vu,
            derniere_verif_maj: Instant::now(),
            // Envoi automatique : rien à montrer, le rapport part en arrière-plan.
            plantage: crate::plantage::lire().and_then(|p| {
                if r.envoi_plantages {
                    crate::plantage::envoyer_en_arriere_plan(p);
                    None
                } else {
                    Some(p)
                }
            }),
            envoi_plantages: r.envoi_plantages,
            accueil: (!r.accueil_vu).then_some(0),

            fenetre_ouverte,
            fantome_applique: false,
            widget_deplie: false,
            widget_place: false,
            widget_glisse: false,
            widget_largeur: WIDGET_DEPLIE[0],
            widget_centre_x: 0.0,
            widget_haut: 0.0,
            #[cfg(windows)]
            ecrans_vus: capture::disposition_ecrans(),
            widget_quitte: None,
            widget_bouge: Instant::now(),
            widget_replie_le: Instant::now(),
            succes: None,
            dernier_rappel_devant: Instant::now(),

            enregistrement: None,
            micro: r.micro,
            qualite_enregistrement: r.qualite,
            ips_enregistrement: r.ips,
            options_export: r.export,
            options_effets: r.effets_video,
            session_effets: None,
            lecteur: None,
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
            a_fusionner: Vec::new(),
            fusion: None,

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
            #[cfg(windows)]
            crate::calque::fermer("flash");
            return;
        };
        let t = debut.elapsed().as_secs_f32() / DUREE_FLASH.as_secs_f32();
        if t >= 1.0 {
            self.flash_debut = None;
            ctx.request_repaint(); // une image de plus pour retirer la fenêtre
            return;
        }
        // Monte vite, redescend en douceur.
        let opacite = if t < 0.15 {
            t / 0.15
        } else {
            1.0 - (t - 0.15) / 0.85
        };
        let alpha = (opacite.clamp(0.0, 1.0) * 200.0) as u8;
        // Windows : voir afficher_compte.
        #[cfg(windows)]
        {
            let (x, y, w, h, _) = crate::calque::zone(ctx.pixels_per_point());
            crate::calque::dessiner("flash", (x, y, w, h), |p| {
                p.rectangle((0.0, 0.0, w as f32, h as f32), 0.0, Color32::from_white_alpha(alpha).to_array());
            });
            ctx.request_repaint_after(Duration::from_millis(16));
            return;
        }
        #[allow(unreachable_code)]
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
        // ~60 images/s : sans vsync (Windows), un simple request_repaint tournerait à vide.
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    /// Gros chiffres 3, 2, 1 au centre de l'écran (traversable par la souris).
    fn afficher_compte(&mut self, ctx: &egui::Context) {
        let t = self.compte_debut.map(|d| d.elapsed().as_secs_f32());
        let Some(t) = t.filter(|t| *t < 3.0) else {
            #[cfg(windows)]
            crate::calque::fermer("départ");
            if t.is_some() {
                ctx.request_repaint();
            }
            return;
        };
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
        // Windows : une fenêtre egui traversée par la souris s'affiche en
        // blanc opaque, d'où une fenêtre Win32 à part (voir calque.rs).
        #[cfg(windows)]
        {
            let (x, y, w, h, f) = crate::calque::zone(ctx.pixels_per_point());
            crate::calque::dessiner("départ", (x, y, w, h), |p| {
                let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
                let rayon = 110.0 * echelle * f;
                let a = |c: Color32, k: f32| c.gamma_multiply(opacite * k).to_array();
                p.disque(cx, cy, rayon, a(Color32::from_rgb(22, 24, 29), 0.82));
                p.anneau(cx, cy, rayon, 6.0 * f, a(accent, 1.0));
                let texte = chiffre.to_string();
                let taille = 130.0 * echelle * f;
                let (tw, th) = crate::calque::Toile::mesurer(&texte, taille);
                p.texte(cx - tw / 2.0, cy - th / 2.0, &texte, taille, a(Color32::WHITE, 1.0));
            });
            ctx.request_repaint_after(Duration::from_millis(16));
            return;
        }
        #[allow(unreachable_code)]
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("capto-compte"),
            egui::ViewportBuilder::default()
                .with_title(tf!("{NOM} – départ", "{NOM} – countdown"))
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
        ctx.request_repaint_after(Duration::from_millis(16));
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
            langue: self.langue,
            demarrage: self.demarrage,
            widget: self.widget_visible,
            webcam: self.webcam.clone(),
            raccourcis: self.raccourcis.clone(),
            accueil_vu: self.accueil_vu,
            demarrage_impose: true,
            widget_impose: true,
            envoi_plantages: self.envoi_plantages,
        }
    }

    /// Applique et mémorise les réglages qui ont changé depuis la dernière fois.
    fn memoriser_reglages(&mut self) {
        let r = self.instantane();
        if r == self.reglages_enregistres {
            return;
        }
        crate::langue::definir(r.langue);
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
            if matches!(mode, ModeCapture::Video) {
                e.arreter();
            }
            return;
        }
        if matches!(mode, ModeCapture::Video) {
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
            tf!("Capture dans {delai} s…", "Capturing in {delai} s…")
        } else {
            t!("Capture en cours…", "Capturing…").to_string()
        };
        ctx.request_repaint_of(egui::ViewportId::ROOT);

        // Le temps que nos fenêtres s'effacent : Windows anime la fermeture
        // des grandes fenêtres, mais le widget seul devient transparent en une image.
        let grandes = self.fenetre_ouverte || self.editeur.is_some() || self.panneau.is_some();
        let effacement = if cfg!(windows) && !grandes { 120 } else { 350 };

        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // L'effacement de nos fenêtres, plus le retardateur.
            std::thread::sleep(Duration::from_millis(effacement) + Duration::from_secs(delai as u64));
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
                Err(t!(
                    "La capture ne répond pas : réessaie.",
                    "Capture not responding: try again."
                )
                .to_string())
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(500));
                return;
            }
            Err(TryRecvError::Disconnected) => Err(t!("La capture a planté", "Capture crashed").to_string()),
        };

        match resultat {
            Err(e) => {
                self.etape = Etape::Repos;
                self.statut = e;
            }
            // (Windows : « Fenêtre » = capture de l'écran puis tracé de la zone.)
            Ok(images)
                if matches!(mode, ModeCapture::Zone | ModeCapture::Video)
                    || (cfg!(windows) && mode == ModeCapture::Fenetre) =>
            {
                let pour_video = mode == ModeCapture::Video;
                // Windows : le sélecteur natif (fenêtres prêtes en quelques ms).
                #[cfg(windows)]
                if images.iter().all(|(e, _)| e.is_some()) {
                    let images = images.into_iter().filter_map(|(e, i)| Some((e?, i))).collect();
                    crate::selecteur::ouvrir(ctx, images, pour_video);
                    self.etape = Etape::SelectionNative { pour_video };
                    return;
                }
                self.etape = Etape::Selection {
                    selecteurs: images
                        .into_iter()
                        .map(|(e, image)| (e, Arc::new(Mutex::new(Selection::new(ctx, image, pour_video)))))
                        .collect(),
                    issue: Arc::default(),
                    pour_video,
                };
            }
            Ok(mut images) => {
                self.etape = Etape::Repos;
                if let Some((_, image)) = images.pop() {
                    self.terminer(ctx, image);
                }
            }
        }
    }

    /// La fenêtre de sélection de l'écran `i` : son identifiant, son titre et
    /// sa description.
    fn fenetre_selection(
        ctx: &egui::Context,
        ecran: &Option<capture::Ecran>,
        i: usize,
    ) -> (egui::ViewportId, String, egui::ViewportBuilder) {
        // Windows : un titre par écran, pour retrouver chaque fenêtre et la
        // caler au pixel près (capture::caler_fenetre), sans « plein écran »
        // (winit la laissait décalée sur un écran à 125 %). Repérée par la
        // place de l'écran, pas par son rang : l'écran de la souris passe en
        // dernier : par son rang, la fenêtre changerait d'écran d'une fois à l'autre.
        let (id, titre) = match ecran {
            Some(e) if cfg!(windows) => (
                egui::ViewportId::from_hash_of(("selection-zone", e.x, e.y)),
                tf!("{NOM} – sélection {},{}", "{NOM} – selection {},{}", e.x, e.y),
            ),
            _ => (
                egui::ViewportId::from_hash_of(("selection-zone", i)),
                tf!("{NOM} – sélection", "{NOM} – selection"),
            ),
        };
        let mut fenetre = egui::ViewportBuilder::default()
            .with_title(titre.clone())
            .with_decorations(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop);
        match ecran {
            // S'ouvrir d'emblée à peu près sur son écran (puis calée exactement).
            // Cachée à sa création : Windows l'affichait d'abord vide (blanche)
            // à une taille par défaut, en haut à gauche, avant de la placer.
            // Elle n'apparaît qu'une fois calée et dessinée.
            // (`active` doit suivre `visible` : egui 0.29 compare les deux.)
            Some(e) if cfg!(windows) => {
                let (position, taille) = capture::fenetre_sur(e, ctx.zoom_factor());
                fenetre = fenetre
                    .with_position(position)
                    .with_inner_size(taille)
                    .with_visible(false)
                    .with_active(false)
                    .with_taskbar(false);
            }
            _ => fenetre = fenetre.with_fullscreen(true),
        }
        (id, titre, fenetre)
    }

    /// Le sélecteur de zone plein écran (fenêtre séparée).
    fn afficher_selection(&mut self, ctx: &egui::Context) {
        let Etape::Selection { selecteurs, issue, pour_video } = &self.etape else {
            return;
        };
        let pour_video = *pour_video;
        for (i, (ecran, selecteur)) in selecteurs.iter().enumerate() {
            let (id, titre, fenetre) = Self::fenetre_selection(ctx, ecran, i);
            let ecran = *ecran;
            let (selecteur, issue) = (selecteur.clone(), issue.clone());
            ctx.show_viewport_deferred(
                id,
                fenetre,
                move |ctx, _classe| {
                    let mut selecteur = selecteur.lock().unwrap_or_else(|e| e.into_inner());
                    // Deux images de suite en place (la 2e a la bonne taille), puis
                    // on la montre. (Le compteur vit dans le sélecteur : cette
                    // fonction est recréée à chaque image de la fenêtre principale.)
                    #[cfg(windows)]
                    if let Some(e) = &ecran {
                        let n = selecteur.en_place;
                        if n != 255 {
                            selecteur.en_place = if !capture::caler_fenetre(&titre, e) {
                                0
                            } else if n >= 1 {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                                if capture::souris_sur(e) {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                                }
                                255
                            } else {
                                n + 1
                            };
                            ctx.request_repaint();
                        }
                    }
                    #[cfg(not(windows))]
                    let _ = (&ecran, &titre);
                    let ici = selecteur.ui(ctx);
                    drop(selecteur);
                    if !matches!(ici, selection::Issue::EnCours) {
                        let mut issue = issue.lock().unwrap_or_else(|e| e.into_inner());
                        if issue.is_none() {
                            *issue = Some((i, ici));
                        }
                        // C'est la fenêtre principale qui conclut.
                        ctx.request_repaint_of(egui::ViewportId::ROOT);
                    }
                },
            );
        }
        let conclusion = issue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .map(|(i, issue)| (selecteurs[i].0, issue));
        let Some((ecran, issue)) = conclusion else {
            return;
        };
        self.conclure_selection(ctx, ecran, issue, pour_video);
    }

    /// Windows : le sélecteur natif a-t-il conclu ?
    #[cfg(windows)]
    fn verifier_selection_native(&mut self, ctx: &egui::Context) {
        let Etape::SelectionNative { pour_video } = self.etape else {
            return;
        };
        if let Some((ecran, issue)) = crate::selecteur::prendre() {
            self.conclure_selection(ctx, ecran, issue, pour_video);
        }
    }

    fn conclure_selection(
        &mut self,
        ctx: &egui::Context,
        ecran: Option<capture::Ecran>,
        issue: selection::Issue,
        pour_video: bool,
    ) {
        // L'écran choisi : la vidéo et la bulle webcam s'y placent.
        if ecran.is_some() {
            *capture::ECRAN.lock().unwrap_or_else(|e| e.into_inner()) = ecran;
        }
        match issue {
            selection::Issue::EnCours => {}
            selection::Issue::Annulee => {
                self.etape = Etape::Repos;
                self.statut = t!("Capture annulée", "Capture cancelled").to_string();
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
            messages.push(tf!("Importée : {o}", "Imported: {o}"));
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
                        messages.push(t!("Enregistrée", "Saved").to_string());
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
                Ok(()) => messages.push(t!("copiée dans le presse-papier", "copied to clipboard").to_string()),
                Err(e) => messages.push(tf!("Presse-papier : {e}", "Clipboard: {e}")),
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
            modifiee: false,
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
        let titre = tf!("{NOM} – éditeur ({})", "{NOM} – editor ({})", self.historique[index].nom);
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
                .with_inner_size([1200.0, 800.0])
                .with_min_inner_size([900.0, 500.0]),
            |ctx, _classe| editeur.ui(ctx),
        );
        match action {
            editeur::Action::Rien => {}
            editeur::Action::Copier(image) => {
                self.statut = match self.copier(&image) {
                    Ok(()) => t!("Copiée dans le presse-papier", "Copied to clipboard").to_string(),
                    Err(e) => tf!("Presse-papier : {e}", "Clipboard: {e}"),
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
            } else if commande == "pause" {
                if let Some(e) = self.enregistrement.as_mut() {
                    let oui = !e.en_pause();
                    e.mettre_en_pause(oui);
                }
            } else if commande == "replacer" {
                // (monitor_size reste à l'ancien écran : winit ne le relit pas.)
                if let Some((x, y)) = xprop("_GTK_WORKAREAS_D0").and_then(|t| place_principale(&t)) {
                    let ppp = ctx.pixels_per_point();
                    (self.widget_centre_x, self.widget_haut) = (x / ppp, y / ppp);
                    self.placer_widget(ctx);
                }
            } else if commande == "panneau" {
                self.basculer_panneau(ctx);
            } else if commande == "quitter" {
                ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
            }
        }
        if let Some(b) = self.barre.as_mut() {
            let e = self.enregistrement.as_ref();
            b.suivre(e.is_some(), e.is_some_and(|e| e.en_pause()));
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
        // Sans icône de barre, le widget reste le seul accès : toujours affiché.
        let widget = self.widget_visible || self.barre.is_none();
        let cache = !widget && (self.enregistrement.is_none() || self.barre.is_none());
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
            self.taire_videos();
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
                    self.taire_videos();
                    return;
                }
                self.importer_deposes(ctx);
                self.dessiner_fenetre(ctx);
            },
        );
    }

    /// Fenêtre fermée ou cachée : plus de son qui continue sans image.
    fn taire_videos(&mut self) {
        if let Some(l) = self.lecteur.as_mut().filter(|l| l.en_lecture()) {
            l.pause();
        }
        if let Some(m) = self.montage.as_mut() {
            m.pause();
        }
    }

    fn placer_widget(&self, ctx: &egui::Context) {
        let taille = if self.widget_deplie {
            [self.widget_largeur, WIDGET_DEPLIE[1]]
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
        // Écran branché ou débranché : le widget retourne en haut au centre,
        // sinon il reste à l'endroit d'un écran qui n'existe plus.
        #[cfg(windows)]
        {
            let ecrans = capture::disposition_ecrans();
            if ecrans != self.ecrans_vus {
                self.ecrans_vus = ecrans;
                self.widget_place = false;
            }
            ctx.request_repaint_after(Duration::from_secs(2));
        }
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
        let (present, bouge) = ctx.input(|i| {
            let bouge = i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                )
            });
            (i.pointer.hover_pos().is_some(), bouge)
        });
        // (Le repli change la fenêtre sous la souris : X envoie alors un faux
        // mouvement, qui la redéplierait aussitôt.)
        if bouge && self.widget_replie_le.elapsed() > Duration::from_millis(300) {
            self.widget_bouge = Instant::now();
        }
        // L'utilisateur le déplace : on retient le nouvel endroit.
        if self.widget_deplie && self.widget_glisse {
            if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                let ici = (r.center().x, r.top());
                if (r.width() - self.widget_largeur).abs() < 2.0
                    && ici != (self.widget_centre_x, self.widget_haut)
                {
                    (self.widget_centre_x, self.widget_haut) = ici;
                    self.widget_bouge = Instant::now();
                    self.widget_quitte = None;
                }
            }
        }
        let survol = souris_sur_widget(present, self.widget_bouge.elapsed());
        if survol {
            self.widget_quitte = None;
            if !self.widget_deplie {
                self.widget_deplie = true;
                self.placer_widget(ctx);
            }
            if cfg!(target_os = "linux") {
                ctx.request_repaint_after(SOURIS_IMMOBILE.saturating_sub(self.widget_bouge.elapsed()));
            }
        } else if self.widget_deplie {
            let depuis = *self.widget_quitte.get_or_insert_with(Instant::now);
            if depuis.elapsed() > Duration::from_millis(700) {
                self.widget_deplie = false;
                self.widget_glisse = false;
                self.widget_quitte = None;
                self.widget_replie_le = Instant::now();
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
        let mut fin = 0.0_f32;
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
                    .on_hover_text(t!("Glisser pour déplacer", "Drag to move"));

                if theme::bouton(ui, Icone::Zone, Some(t!("Image", "Image")), Genre::Principal)
                    .on_hover_text(t!("Capturer une zone ou tout l'écran (Impr. écran)", "Capture an area or the full screen (Print Screen)"))
                    .clicked()
                {
                    mode = Some(ModeCapture::Zone);
                }
                if cfg!(target_os = "linux")
                    && theme::bouton(ui, Icone::Fenetre, None, Genre::Normal)
                        .on_hover_text(t!("Fenêtre", "Window"))
                        .clicked()
                {
                    mode = Some(ModeCapture::Fenetre);
                }
                if theme::bouton(ui, Icone::Video, Some(t!("Vidéo", "Video")), Genre::Normal)
                    .on_hover_text(t!("Filmer une zone ou tout l'écran", "Record an area or the full screen"))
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
                    .on_hover_text(t!("Retardateur (clic pour changer)", "Timer (click to change)"))
                    .clicked()
                {
                    changer_delai = true;
                }
                theme::separateur(ui);
                if recent {
                    ui.label(RichText::new("✔").color(theme::VERT).size(16.0));
                }
                if theme::bouton(ui, Icone::Galerie, None, Genre::Normal)
                    .on_hover_text(t!("Ouvrir Capto (historique, réglages)", "Open Capto (history, settings)"))
                    .clicked()
                {
                    ouvrir = true;
                }
                fin = ui.min_rect().right();
            });
        });
        // Le widget prend la largeur de son contenu (marge 8 + bordure 1).
        let largeur = (fin - ctx.screen_rect().left() + 9.0).ceil();
        if fin > 0.0 && (largeur - self.widget_largeur).abs() > 1.0 {
            self.widget_largeur = largeur;
            self.placer_widget(ctx);
        }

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
                    t!("Finalisation de la vidéo…", "Finishing video…").to_string()
                } else if preparation && cfg!(windows) {
                    // (Windows : ffmpeg ouvre l'écran et le micro, ~2 s.)
                    t!("Préparation…", "Preparing…").to_string()
                } else if preparation {
                    t!(
                        "Préparation (choisis l'écran à partager)…",
                        "Preparing (choose the screen to share)…"
                    )
                    .to_string()
                } else if let Some(n) = compte {
                    tf!("Départ dans {n}…", "Starting in {n}…")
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
                        if theme::bouton(ui, Icone::Stop, Some(t!("Arrêter", "Stop")), Genre::Principal)
                            .clicked()
                        {
                            arreter = true;
                        }
                        if !preparation && compte.is_none() {
                            let (icone, texte) = if en_pause {
                                (Icone::Lire, t!("Reprendre", "Resume"))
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

        // Lecteur vidéo : seulement sur la vidéo choisie, dans l'onglet Vidéos.
        let video = self.video_courante.and_then(|i| self.videos.get(i)).map(|v| v.chemin.clone());
        if self.onglet != Onglet::Videos || self.lecteur.as_ref().is_some_and(|l| Some(&l.chemin) != video.as_ref()) {
            self.lecteur = None;
        }
        if let Some(m) = self.montage.as_mut() {
            if self.onglet != Onglet::Videos || Some(&m.chemin) != video.as_ref() {
                m.pause();
            }
        }
        // Vidéo illisible par ffmpeg : le lecteur du système, comme avant.
        if let Some(l) = self.lecteur.take_if(|l| l.illisible()) {
            sortie::lire_video(&l.chemin);
        }
        // Plein écran : la fenêtre suit le lecteur (et en sort s'il se ferme).
        let plein = self.lecteur.as_ref().is_some_and(|l| l.plein_ecran);
        if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) != plein {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(plein));
        }
        if let Some(l) = self.lecteur.as_mut().filter(|l| l.plein_ecran) {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(Color32::BLACK).inner_margin(egui::Margin::same(12.0)))
                .show(ctx, |ui| {
                    let zone = ui.available_rect_before_wrap();
                    l.ui(ui, zone);
                });
            return;
        }

        // Les boutons notent l'action ; on l'exécute après avoir dessiné.
        let mut mode: Option<ModeCapture> = None;
        let mut copier = false;
        let mut enregistrer = false;
        let mut editer = false;
        let mut supprimer = false;
        let mut changer_delai = false;
        let delai = self.delai;

        self.dessiner_maj(ctx);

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
                    if theme::bouton(ui, Icone::Zone, Some(t!("Image", "Image")), Genre::Principal)
                        .on_hover_text(t!("Capturer une zone ou tout l'écran · Impr. écran", "Capture an area or the full screen · Print Screen"))
                        .clicked()
                    {
                        mode = Some(ModeCapture::Zone);
                    }
                    if cfg!(target_os = "linux")
                        && theme::bouton(ui, Icone::Fenetre, Some(t!("Fenêtre", "Window")), Genre::Normal)
                            .clicked()
                    {
                        mode = Some(ModeCapture::Fenetre);
                    }
                    if theme::bouton(ui, Icone::Video, Some(t!("Vidéo", "Video")), Genre::Normal)
                        .on_hover_text(t!("Filmer une zone ou l'écran entier (MP4)", "Record an area or the full screen (MP4)"))
                        .clicked()
                    {
                        mode = Some(ModeCapture::Video);
                    }
                    let (texte, genre) = if delai > 0 {
                        (tf!("Délai {delai} s", "Delay {delai} s"), Genre::Actif)
                    } else {
                        (t!("Sans délai", "No delay").to_string(), Genre::Normal)
                    };
                    if theme::bouton(ui, Icone::Minuteur, Some(&texte), genre)
                        .on_hover_text(t!("Retardateur : pratique pour capturer un menu", "Timer: handy for capturing a menu"))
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
                            .on_hover_text(t!("Réglages", "Settings"))
                            .clicked()
                        {
                            self.reglages_ouverts = !self.reglages_ouverts;
                            if self.reglages_ouverts {
                                self.etat_effets = Some(effets::etat());
                            }
                        }
                        if theme::bouton(ui, Icone::Bulle, Some(t!("Signaler un bug", "Report a bug")), Genre::Normal)
                            .on_hover_text(t!(
                                "Ouvre le formulaire de bug sur GitHub (version déjà remplie)",
                                "Opens the bug form on GitHub (version already filled in)"
                            ))
                            .clicked()
                        {
                            sortie::ouvrir_lien(&crate::maj::page_bug());
                        }
                        ui.label(theme::discret(format!("v{}", crate::maj::VERSION)));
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
                        ui.label(theme::discret(t!("Glisse une image ici pour l'annoter", "Drop an image here to annotate it")));
                    });
                });
            });

        // ── Historique (galerie) : onglets Images / Vidéos ──
        let mut nouvelle = None;
        let mut double_clic = false;
        let mut nouvelle_video = None;
        let mut a_glisser = None;
        let mut lire_video = false;
        let mut gif = false;
        let mut ouvrir_gif = false;
        let mut supprimer_video = false;
        let mut couper_video = false;
        let mut fusionner = false;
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
                        (Onglet::Videos, t!("Vidéos", "Videos"), self.videos.len()),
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
                                if rep.drag_started() {
                                    a_glisser = Some(Glisse::Image(i));
                                }
                                if rep.clicked() {
                                    nouvelle = Some(i);
                                }
                                if rep.double_clicked() {
                                    nouvelle = Some(i);
                                    double_clic = true;
                                }
                            }
                            if self.historique.is_empty() {
                                ui.label(theme::discret(t!("Rien pour l'instant.", "Nothing yet.")));
                            }
                        }
                        Onglet::Videos => {
                            for i in (0..self.videos.len()).rev() {
                                let rep = carte_video(
                                    ui,
                                    &self.videos[i],
                                    self.video_courante == Some(i),
                                );
                                if rep.drag_started() {
                                    a_glisser = Some(Glisse::Video(i));
                                }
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
                                    t!(
                                        "Aucune vidéo. Clique sur « Vidéo » pour filmer.",
                                        "No videos. Click “Video” to record."
                                    ),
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
        if let Some(g) = a_glisser {
            self.glisser(g);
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
                        if theme::bouton(ui, Icone::Lire, Some(t!("Lire", "Play")), Genre::Principal).clicked() {
                            lire_video = true;
                        }
                        if theme::bouton(ui, Icone::Ciseaux, Some(t!("Modifier", "Edit")), Genre::Normal)
                            .on_hover_text(
                                t!(
                                    "Couper, recadrer, changer la vitesse, le format, la taille…",
                                    "Trim, crop, change the speed, format, size…"
                                ),
                            )
                            .clicked()
                        {
                            couper_video = true;
                        }
                        if self.fusion.is_some() {
                            ui.spinner();
                            ui.label(theme::discret(t!("Fusion en cours…", "Merging…")));
                        } else if self.videos.len() > 1 {
                            fusionner = menu_fusion(ui, &self.videos, i, &mut self.a_fusionner);
                        }
                        let texte_gif = if export_en_cours {
                            t!("Export…", "Exporting…")
                        } else if gif_existe {
                            t!("Refaire le GIF", "Redo GIF")
                        } else {
                            t!("GIF rapide", "Quick GIF")
                        };
                        if theme::bouton(ui, Icone::Gif, Some(texte_gif), Genre::Normal)
                            .on_hover_text(t!("12 images/s, 960 px de large au plus", "12 fps, 960 px wide at most"))
                            .clicked()
                            && !export_en_cours
                        {
                            gif = true;
                        }
                        if gif_existe
                            && theme::bouton(ui, Icone::Gif, Some(t!("Voir le GIF", "View GIF")), Genre::Normal)
                                .clicked()
                        {
                            ouvrir_gif = true;
                        }
                        theme::separateur(ui);
                        if theme::bouton(ui, Icone::Dossier, None, Genre::Normal)
                            .on_hover_text(t!("Ouvrir le dossier des vidéos", "Open videos folder"))
                            .clicked()
                        {
                            sortie::ouvrir_dossier(&video::dossier_videos());
                        }
                        if theme::bouton(ui, Icone::Corbeille, None, Genre::Normal)
                            .on_hover_text(t!("Mettre à la corbeille", "Move to trash"))
                            .clicked()
                        {
                            supprimer_video = true;
                        }
                    });
                    ui.add_space(10.0);
                    let zone = ui.available_rect_before_wrap();
                    // (Le lecteur n'existe que pour la vidéo choisie, voir plus haut.)
                    if let Some(l) = self.lecteur.as_mut() {
                        l.ui(ui, zone);
                        return;
                    }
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
                                ui.label(theme::discret(t!("Aperçu indisponible", "Preview unavailable")))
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
                            RichText::new(t!("Aucune vidéo pour l'instant", "No videos yet"))
                                .size(20.0)
                                .color(theme::TEXTE),
                        );
                        ui.label(theme::discret(
                            t!(
                                "Choisis une zone (ou Entrée pour tout l'écran), puis Arrêter dans le widget.",
                                "Choose an area (or Enter for full screen), then Stop in the widget."
                            ),
                        ));
                        ui.add_space(14.0);
                        if theme::bouton(ui, Icone::Video, Some(t!("Filmer l'écran", "Record screen")), Genre::Principal)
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
                                .on_hover_text(t!("Mettre à la corbeille", "Move to trash"))
                                .clicked()
                            {
                                supprimer = true;
                            }
                            if theme::bouton(ui, Icone::Dossier, None, Genre::Normal)
                                .on_hover_text(t!("Ouvrir le dossier", "Open folder"))
                                .clicked()
                            {
                                sortie::ouvrir_dossier(&sortie::dossier_captures());
                            }
                            if theme::bouton(ui, Icone::Enregistrer, None, Genre::Normal)
                                .on_hover_text(t!("Enregistrer", "Save"))
                                .clicked()
                            {
                                enregistrer = true;
                            }
                            if theme::bouton(ui, Icone::Copier, Some(t!("Copier", "Copy")), Genre::Normal)
                                .clicked()
                            {
                                copier = true;
                            }
                            if theme::bouton(ui, Icone::Editer, Some(t!("Éditer", "Edit")), Genre::Principal)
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
                            t!("Image illisible (fichier abîmé ou déplacé)", "Unreadable image (file damaged or moved)")
                        } else {
                            t!("Chargement de l'aperçu…", "Loading preview…")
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
                            RichText::new(t!("Aucune capture pour l'instant", "No screenshots yet"))
                                .size(20.0)
                                .color(theme::TEXTE),
                        );
                        ui.label(theme::discret(
                            t!(
                                "Appuie sur Impr. écran, clique sur Zone, ou glisse une image ici.",
                                "Press Print Screen, click Area, or drop an image here."
                            ),
                        ));
                        ui.add_space(14.0);
                        if theme::bouton(
                            ui,
                            Icone::Zone,
                            Some(t!("Nouvelle capture", "New screenshot")),
                            Genre::Principal,
                        )
                        .clicked()
                        {
                            mode = Some(ModeCapture::Zone);
                        }
                    });
                }
            });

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
                    self.lecteur = Some(lecteur::Lecteur::ouvrir(&v.chemin));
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
                    self.lecteur = None;
                    self.montage = Some(Montage::ouvrir(&v.chemin, self.options_export));
                }
            }
            if fusionner {
                self.lancer_fusion(ctx, i);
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
            montage::Action::Image(image) => {
                let nom = self.montage.as_ref().and_then(|m| m.chemin.file_name());
                let nom = nom.unwrap_or_default().to_string_lossy().into_owned();
                self.ajouter(ctx, image, Some(&nom));
                self.statut = t!("Image extraite : elle est dans l'onglet Images", "Frame extracted: it's in the Images tab").to_string();
            }
            montage::Action::Fini(chemin) => {
                if let Some(m) = self.montage.take() {
                    self.options_export = m.options;
                }
                self.statut = tf!(
                    "Exportée : {}",
                    "Exported: {}",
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
        // Réglages en dernier : leurs actions passaient déjà après les autres.
        self.dessiner_reglages(ctx);
        self.dessiner_accueil(ctx);
    }
}

impl eframe::App for App {
    /// Fond transparent : coins arrondis du widget et effacement pendant la
    /// capture. En mode fenêtre, les panneaux couvrent tout.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Sans vsync (Windows, voir main.rs) : au plus ~120 images/s. Sinon une
        // animation d'egui (sablier, fondu) redessinerait en boucle à pleine vitesse.
        if cfg!(windows) {
            const MIN: Duration = Duration::from_millis(8);
            let ecoule = self.derniere_image.elapsed();
            if ecoule < MIN {
                std::thread::sleep(MIN - ecoule);
            }
            self.derniere_image = Instant::now();
        }
        // Diagnostic (Réglages → Système) : combien de redessins par seconde.
        let (debut, n, _) = &mut self.compteur_images;
        *n += 1;
        if debut.elapsed() >= Duration::from_secs(1) {
            self.compteur_images = (Instant::now(), 0, *n);
        }
        theme::appliquer(ctx);
        if self.courante != self.courante_vue {
            self.courante_vue = self.courante;
            self.liberer_images();
        }
        self.lire_commandes(ctx);
        self.suivre_maj(ctx);
        self.recevoir_vignettes(ctx);
        self.recevoir_vignettes_videos(ctx);
        self.suivre_enregistrement(ctx);
        self.suivre_export_gif();
        self.suivre_fusion(ctx);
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
        #[cfg(windows)]
        self.verifier_selection_native(ctx);
        self.afficher_editeur(ctx);
        self.afficher_fenetre(ctx);
        self.afficher_flash(ctx);
        effets::superposition(ctx);
        self.afficher_panneau(ctx);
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

    /// Quitter avec l'éditeur ouvert : comme si on l'avait fermé, les
    /// retouches sont gardées (si l'enregistrement automatique est coché).
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let Some(ed) = self.editeur.take().filter(|_| self.sauvegarde_auto) else {
            return;
        };
        let (Some(image), Some(c)) = (ed.image_si_modifiee(), self.historique.get_mut(ed.index)) else {
            return;
        };
        c.projet = Some(ed.etat());
        c.image = Some(image);
        self.enregistrer(ed.index);
    }
}

/// Une carte de la galerie : vignette, date, dimensions.
fn carte(ui: &mut egui::Ui, c: &Capture, choisie: bool) -> egui::Response {
    let largeur = ui.available_width();
    let ratio = c.taille.map_or(0.5625, |[w, h]| h as f32 / w.max(1) as f32);
    let hauteur_image = ((largeur - 12.0) * ratio).clamp(50.0, 160.0);
    let (rect, rep) = ui.allocate_exact_size(vec2(largeur, hauteur_image + 36.0), Sense::click_and_drag());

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

/// Bouton « Fusionner » et son menu : les autres vidéos, à cocher dans l'ordre.
fn menu_fusion(ui: &mut egui::Ui, videos: &[Video], courante: usize, choisies: &mut Vec<PathBuf>) -> bool {
    let rep = theme::bouton(ui, Icone::Fusion, Some(t!("Fusionner", "Merge")), Genre::Normal)
        .on_hover_text(t!("Mettre d'autres vidéos à la suite de celle-ci", "Add other videos after this one"));
    let id = ui.make_persistent_id("menu-fusion");
    if rep.clicked() {
        choisies.clear();
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let ferme = egui::popup::PopupCloseBehavior::CloseOnClickOutside;
    egui::popup::popup_below_widget(ui, id, &rep, ferme, |ui| {
        ui.set_min_width(260.0);
        ui.label(theme::discret(t!("À la suite de cette vidéo, dans l'ordre :", "After this video, in order:")));
        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
            for (_, v) in videos.iter().enumerate().rev().filter(|(k, _)| *k != courante) {
                let place = choisies.iter().position(|c| *c == v.chemin);
                let fichier = v.chemin.file_name().unwrap_or_default().to_string_lossy();
                let texte = match place {
                    Some(n) => format!("{}.  {}   {fichier}", n + 2, v.nom),
                    None => format!("{}   {fichier}", v.nom),
                };
                let encre = if place.is_some() { theme::accent_clair() } else { theme::encre_nue(false) };
                let ligne = ui.add(egui::Label::new(RichText::new(texte).color(encre)).sense(Sense::click()).selectable(false).extend());
                if ligne.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    match place {
                        Some(n) => drop(choisies.remove(n)),
                        None => choisies.push(v.chemin.clone()),
                    }
                }
            }
        });
        let pret = !choisies.is_empty();
        let clic = pret && theme::bouton(ui, Icone::Fusion, Some(t!("Fusionner", "Merge")), Genre::Pilule).clicked();
        if clic {
            ui.memory_mut(|m| m.close_popup());
        }
        clic
    })
    .unwrap_or(false)
}

/// Une carte de l'onglet Vidéos : image du début, badge lecture, date.
fn carte_video(ui: &mut egui::Ui, v: &Video, choisie: bool) -> egui::Response {
    let largeur = ui.available_width();
    let hauteur_image = ((largeur - 12.0) * 0.5625).clamp(50.0, 160.0);
    let (rect, rep) = ui.allocate_exact_size(vec2(largeur, hauteur_image + 36.0), Sense::click_and_drag());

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

/// La souris est-elle vraiment sur le widget ? Quand elle passe du widget à la
/// barre de GNOME, au bureau ou à une appli Wayland, XWayland n'annonce pas
/// toujours son départ (et la croit encore là si on le lui demande) : le widget
/// restait déplié. Sous Linux, on exige donc un mouvement récent.
fn souris_sur_widget(present: bool, immobile: Duration) -> bool {
    present && (!cfg!(target_os = "linux") || immobile < SOURIS_IMMOBILE)
}

/// Hauteur de la barre du haut de GNOME, en points : lue dans la « zone de
/// travail » que GNOME publie (_NET_WORKAREA), sinon 32 (sa hauteur habituelle).
fn haut_barre_gnome(pixels_par_point: f32) -> f32 {
    #[cfg(target_os = "linux")]
    {
        if let Some(texte) = xprop("_NET_WORKAREA") {
            // « _NET_WORKAREA = 0, 32, 1920, 1048, … » : le 2e nombre.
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

/// Une propriété que GNOME publie sur le bureau (« NOM = 0, 32, … »). None ailleurs.
fn xprop(nom: &str) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let s = std::process::Command::new("xprop")
        .args(["-root", "-notype", nom])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    s.status.success().then(|| String::from_utf8_lossy(&s.stdout).into_owned())
}

/// Haut et centre de l'écran principal (celui de la barre de GNOME), d'après
/// les zones de travail « x, y, l, h » de chaque écran.
fn place_principale(texte: &str) -> Option<(f32, f32)> {
    let n: Vec<f32> = texte.split_once('=')?.1.split(',').filter_map(|v| v.trim().parse().ok()).collect();
    let zones = || n.chunks_exact(4);
    let z = zones().find(|z| z[1] > 0.0).or_else(|| zones().next())?;
    Some((z[0] + z[2] / 2.0, z[1]))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_sur_l_ecran_principal() {
        let p = |t: &str| place_principale(&format!("_GTK_WORKAREAS_D0 = {t}\n"));
        assert_eq!(p("0, 32, 1920, 1048"), Some((960.0, 32.0)));
        // Principal (avec la barre) à droite d'un autre écran.
        assert_eq!(p("0, 0, 2560, 1440, 2560, 32, 1920, 1048"), Some((3520.0, 32.0)));
        assert_eq!(p("0, 0, 1920, 1080"), Some((960.0, 0.0)));
        assert_eq!(place_principale("_GTK_WORKAREAS_D0:  not found."), None);
    }

    #[test]
    fn souris_partie_sans_prevenir() {
        assert!(souris_sur_widget(true, Duration::ZERO));
        assert!(!souris_sur_widget(false, Duration::ZERO));
        // Linux : XWayland la croit encore là, mais elle ne bouge plus. Windows : annonce fiable.
        assert_eq!(souris_sur_widget(true, SOURIS_IMMOBILE), !cfg!(target_os = "linux"));
    }
}
