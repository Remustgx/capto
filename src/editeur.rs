//! Éditeur d'annotation vectoriel : chaque forme reste modifiable
//! (sélection, déplacement, poignées, couleur, épaisseur, style, texte).
//!
//! Affichage : la capture (avec les flous) est une texture ; toutes les autres
//! formes sont dessinées en direct par egui, avec la même géométrie que
//! `rendu.rs`, qui produit l'image finale (copier / enregistrer).

use crate::icones::Icone;
use crate::polices::Polices;
use crate::projet::Calques;
use crate::rendu::{
    self, encre_sur, translucide, Effets, Forme, StyleCadre, StyleFleche, ARRONDI, MARGE_BULLE,
};
use crate::theme::{self, Genre};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use image::RgbaImage;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outil {
    Selection,
    Fleche,
    Cadre,
    Bulle,
    Surligneur,
    Crayon,
    Texte,
    Etape,
    Flou,
    Recadrer,
}

/// (outil, icône, nom, touche)
fn outils() -> [(Outil, Icone, &'static str, egui::Key); 10] {
    [
    (Outil::Selection, Icone::Pointeur, t!("Sélection", "Select"), egui::Key::V),
    (Outil::Fleche, Icone::Fleche, t!("Flèche", "Arrow"), egui::Key::A),
    (Outil::Cadre, Icone::Rectangle, t!("Forme", "Shape"), egui::Key::R),
    (Outil::Bulle, Icone::Bulle, t!("Bulle", "Callout"), egui::Key::U),
    (
        Outil::Surligneur,
        Icone::Surligneur,
        t!("Surligneur", "Highlighter"),
        egui::Key::H,
    ),
    (Outil::Crayon, Icone::Editer, t!("Crayon", "Pen"), egui::Key::P),
    (Outil::Texte, Icone::Texte, t!("Texte", "Text"), egui::Key::T),
    (Outil::Etape, Icone::Etape, t!("Numéro d'étape", "Step number"), egui::Key::N),
    (Outil::Flou, Icone::Flou, t!("Flou", "Blur"), egui::Key::B),
    (Outil::Recadrer, Icone::Recadrer, t!("Recadrer", "Crop"), egui::Key::X),
    ]
}

fn styles_fleche() -> [(StyleFleche, Icone, &'static str); 6] {
    [
    (StyleFleche::Pleine, Icone::Fleche, t!("Pleine", "Solid")),
    (StyleFleche::Double, Icone::FlecheDouble, "Double"),
    (StyleFleche::Ouverte, Icone::FlecheOuverte, t!("Pointe ouverte", "Open head")),
    (
        StyleFleche::Pointillee,
        Icone::FlechePointillee,
        t!("Pointillée", "Dashed"),
    ),
    (StyleFleche::Epaisse, Icone::FlecheEpaisse, t!("Épaisse", "Thick")),
    (StyleFleche::Ligne, Icone::Ligne, t!("Trait", "Line")),
    ]
}

fn styles_cadre() -> [(StyleCadre, Icone, &'static str); 3] {
    [
    (StyleCadre::Rectangle, Icone::Rectangle, "Rectangle"),
    (StyleCadre::Arrondi, Icone::Arrondi, t!("Coins arrondis", "Rounded corners")),
    (StyleCadre::Ellipse, Icone::Ellipse, "Ellipse"),
    ]
}

const PALETTE: [Color32; 7] = [
    Color32::from_rgb(235, 64, 52),
    Color32::from_rgb(255, 140, 0),
    Color32::from_rgb(250, 204, 21),
    Color32::from_rgb(34, 197, 94),
    Color32::from_rgb(59, 130, 246),
    Color32::BLACK,
    Color32::WHITE,
];

const EPAISSEURS: [f32; 4] = [2.0, 4.0, 7.0, 12.0];
const TAILLES: [f32; 4] = [16.0, 24.0, 36.0, 56.0];
const EPAISSEURS_SURLIGNEUR: [f32; 4] = [10.0, 18.0, 28.0, 40.0];

/// Espace entre deux boutons, et entre deux groupes de réglages.
const ECART: f32 = 2.0;
const GROUPE: f32 = 16.0;
/// Capsule des réglages : hauteur, et distance au bas de la fenêtre.
const HAUT_CAPSULE: f32 = 44.0;
const BAS_CAPSULE: f32 = 34.0;

/// Ce que la barre de propriétés doit proposer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Contexte {
    Fleche,
    Cadre,
    Texte,
    Surligneur,
    Trait,
    Rien,
}

enum Annulation {
    Calques(Vec<Forme>, Effets),
    /// Recadrage ou redimensionnement.
    Transformation {
        base: RgbaImage,
        formes: Vec<Forme>,
        effets: Effets,
    },
}

/// Ce que la souris est en train de faire.
enum Geste {
    /// Tracé d'une nouvelle forme.
    Trace { a: Pos2, b: Pos2 },
    /// Déplacement d'une forme existante.
    Deplacer {
        index: usize,
        depart: Pos2,
        origine: Forme,
    },
    /// Trait à main levée en cours (crayon ou surligneur).
    Libre(Vec<Pos2>),
    /// Redimensionnement par une poignée.
    Poignee {
        index: usize,
        poignee: usize,
        origine: Forme,
    },
}

struct Saisie {
    pos: Pos2,
    texte: String,
    /// Forme existante en cours de modification (texte ou bulle).
    index: Option<usize>,
    /// Largeur du champ (pixels image), pour les bulles.
    largeur: Option<f32>,
}

pub enum Action {
    Rien,
    Copier(RgbaImage),
    Enregistrer(RgbaImage),
    EnregistrerSous(RgbaImage),
    /// L'image finale si elle a changé.
    Fermer(Option<RgbaImage>),
}

pub struct Editeur {
    pub index: usize,
    pub titre: String,
    base: RgbaImage,
    formes: Vec<Forme>,
    effets: Effets,
    annulations: Vec<Annulation>,

    fond: Option<egui::TextureHandle>,
    /// Ce qui a servi à calculer `fond` (pour savoir quand le refaire).
    signature_fond: Option<(u64, Vec<Forme>)>,
    version_base: u64,

    outil: Outil,
    couleur: Color32,
    epaisseur: f32,
    taille_texte: f32,
    style_fleche: StyleFleche,
    style_cadre: StyleCadre,
    rempli: bool,
    epaisseur_surligneur: f32,
    surligneur_libre: bool,
    echelle: f32,
    selection: Option<usize>,
    /// Numéro choisi pour la prochaine pastille (sinon : le plus grand + 1).
    numero_choisi: Option<u32>,
    geste: Option<Geste>,
    saisie: Option<Saisie>,
    modifie: bool,
    polices: Polices,
    /// Police choisie pour les textes et les bulles ("" = standard).
    police: String,
    message: Option<(String, Instant)>,
}

impl Editeur {
    pub fn new(
        index: usize,
        titre: String,
        base: RgbaImage,
        calques: Calques,
        polices: Polices,
    ) -> Self {
        Self {
            index,
            titre,
            base,
            formes: calques.formes,
            effets: calques.effets,
            annulations: Vec::new(),
            fond: None,
            signature_fond: None,
            version_base: 0,
            outil: Outil::Fleche,
            couleur: PALETTE[0],
            epaisseur: 4.0,
            taille_texte: 24.0,
            style_fleche: StyleFleche::Pleine,
            style_cadre: StyleCadre::Rectangle,
            rempli: false,
            epaisseur_surligneur: 18.0,
            surligneur_libre: true,
            echelle: 100.0,
            selection: None,
            numero_choisi: None,
            geste: None,
            saisie: None,
            modifie: false,
            polices,
            police: String::new(),
            message: None,
        }
    }

    /// L'image finale, seulement s'il y a eu des modifications.
    pub fn image_si_modifiee(&self) -> Option<RgbaImage> {
        self.modifie.then(|| self.composer())
    }

    /// Image sans annotations + annotations, pour garder le tout modifiable.
    pub fn etat(&self) -> (RgbaImage, Calques) {
        (
            self.base.clone(),
            Calques {
                formes: self.formes.clone(),
                effets: self.effets,
            },
        )
    }

    /// Petit message (vert) en bas de l'éditeur.
    pub fn notifier(&mut self, texte: impl Into<String>) {
        self.message = Some((texte.into(), Instant::now()));
    }

    /// Image finale : formes + effets.
    fn composer(&self) -> RgbaImage {
        let image = rendu::composer(&self.base, &self.formes, &self.polices);
        rendu::appliquer_effets(image, &self.effets)
    }

    // ───────────────────────── Modifications ─────────────────────────

    fn memoriser(&mut self) {
        self.annulations
            .push(Annulation::Calques(self.formes.clone(), self.effets));
        self.modifie = true;
    }

    fn annuler(&mut self) {
        match self.annulations.pop() {
            Some(Annulation::Calques(formes, effets)) => {
                self.formes = formes;
                self.effets = effets;
            }
            Some(Annulation::Transformation {
                base,
                formes,
                effets,
            }) => {
                self.base = base;
                self.formes = formes;
                self.effets = effets;
                self.version_base += 1;
            }
            None => return,
        }
        self.selection = None;
        self.geste = None;
        self.saisie = None;
        self.modifie = true;
    }

    fn ajouter(&mut self, forme: Forme) {
        self.memoriser();
        self.formes.push(forme);
        self.selectionner(Some(self.formes.len() - 1));
    }

    fn supprimer_selection(&mut self) {
        if let Some(i) = self.selection.take() {
            if i < self.formes.len() {
                self.memoriser();
                self.formes.remove(i);
            }
        }
    }

    /// Sélectionne une forme et reprend son style dans les barres.
    fn selectionner(&mut self, i: Option<usize>) {
        self.selection = i.filter(|i| *i < self.formes.len());
        let Some(f) = self.selection.map(|i| self.formes[i].clone()) else {
            return;
        };
        if let Some(c) = f.couleur() {
            self.couleur = c;
        }
        match &f {
            Forme::Trait {
                epaisseur,
                surligneur: true,
                ..
            } => self.epaisseur_surligneur = *epaisseur,
            _ => {
                if let Some(e) = f.epaisseur() {
                    self.epaisseur = e;
                }
            }
        }
        if let Some(t) = f.taille() {
            self.taille_texte = t;
        }
        if let Some(p) = f.police() {
            self.police = p.to_string();
        }
        match f {
            Forme::Fleche { style, .. } => self.style_fleche = style,
            Forme::Rectangle { style, rempli, .. } => {
                self.style_cadre = style;
                self.rempli = rempli;
            }
            _ => {}
        }
    }

    fn transformer(&mut self, base: RgbaImage, formes: Vec<Forme>) {
        let ancienne = std::mem::replace(&mut self.base, base);
        let anciennes = std::mem::replace(&mut self.formes, formes);
        self.annulations.push(Annulation::Transformation {
            base: ancienne,
            formes: anciennes,
            effets: self.effets,
        });
        self.version_base += 1;
        self.selection = None;
        self.modifie = true;
    }

    /// Recadre la capture ; les annotations suivent (elles restent modifiables).
    fn recadrer(&mut self, r: Rect) {
        let x = r.min.x.round().max(0.0) as u32;
        let y = r.min.y.round().max(0.0) as u32;
        let w = (r.width().round() as u32).min(self.base.width().saturating_sub(x));
        let h = (r.height().round() as u32).min(self.base.height().saturating_sub(y));
        if w < 2 || h < 2 {
            return;
        }
        let nouvelle = image::imageops::crop_imm(&self.base, x, y, w, h).to_image();
        let decalage = vec2(-(x as f32), -(y as f32));
        let formes = self
            .formes
            .iter()
            .cloned()
            .map(|mut f| {
                f.deplacer(decalage);
                f
            })
            .collect();
        self.transformer(nouvelle, formes);
    }

    fn taille_redimensionnee(&self) -> (u32, u32) {
        let f = self.echelle / 100.0;
        (
            ((self.base.width() as f32 * f).round() as u32).max(1),
            ((self.base.height() as f32 * f).round() as u32).max(1),
        )
    }

    fn redimensionner(&mut self) {
        let (w, h) = self.taille_redimensionnee();
        if (w, h) == self.base.dimensions() {
            return;
        }
        let f = w as f32 / self.base.width() as f32;
        let nouvelle =
            image::imageops::resize(&self.base, w, h, image::imageops::FilterType::Lanczos3);
        let formes = self
            .formes
            .iter()
            .cloned()
            .map(|mut forme| {
                forme.mettre_a_l_echelle(f);
                forme
            })
            .collect();
        self.transformer(nouvelle, formes);
        self.echelle = 100.0;
    }

    /// Numéro de la pastille choisie, ou de la prochaine posée.
    fn choix_numero(&mut self, ui: &mut egui::Ui) {
        let choisie = self.selection.filter(|i| matches!(self.formes.get(*i), Some(Forme::Etape { .. })));
        if choisie.is_none() && self.outil != Outil::Etape {
            return;
        }
        ui.add_space(GROUPE);
        ui.label(theme::discret(t!("N°", "No.")));
        match choisie {
            Some(i) => {
                let Some(Forme::Etape { numero, .. }) = self.formes.get(i) else { return };
                let mut n = *numero;
                let rep = ui.add(egui::DragValue::new(&mut n).range(0..=999));
                // Une seule annulation par glissement (ou par saisie).
                if rep.drag_started() || (rep.changed() && !rep.dragged()) {
                    self.memoriser();
                }
                if rep.changed() {
                    if let Some(Forme::Etape { numero, .. }) = self.formes.get_mut(i) {
                        *numero = n;
                    }
                    self.modifie = true;
                }
                rep.on_hover_text(t!("Numéro de cette pastille", "Number of this marker"));
            }
            None => {
                let mut n = self.prochain_numero();
                if ui
                    .add(egui::DragValue::new(&mut n).range(0..=999))
                    .on_hover_text(t!("Numéro de la prochaine pastille", "Number of the next marker"))
                    .changed()
                {
                    self.numero_choisi = Some(n);
                }
            }
        }
    }

    fn prochain_numero(&self) -> u32 {
        if let Some(n) = self.numero_choisi {
            return n;
        }
        self.formes
            .iter()
            .filter_map(|f| match f {
                Forme::Etape { numero, .. } => Some(*numero),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Nouvelle bulle : cadre + queue, puis saisie du texte.
    fn creer_bulle(&mut self, rect: Rect) {
        let queue = pos2(
            rect.min.x + rect.width() * 0.25,
            rect.max.y + (rect.height() * 0.6).clamp(24.0, 70.0),
        );
        self.ajouter(Forme::Bulle {
            rect,
            queue,
            couleur: self.couleur,
            texte: String::new(),
            taille: self.taille_texte,
            police: self.police.clone(),
        });
        self.modifier_texte(self.formes.len() - 1);
    }

    fn terminer_trace(&mut self, a: Pos2, b: Pos2) {
        let rect = Rect::from_two_pos(a, b);
        let trop_petit = rect.width() < 3.0 || rect.height() < 3.0;
        let couleur = self.couleur;
        let epaisseur = self.epaisseur;
        match self.outil {
            Outil::Fleche if (b - a).length() >= 5.0 => self.ajouter(Forme::Fleche {
                de: a,
                a: b,
                couleur,
                epaisseur,
                style: self.style_fleche,
            }),
            Outil::Cadre if !trop_petit => self.ajouter(Forme::Rectangle {
                rect,
                couleur,
                epaisseur,
                style: self.style_cadre,
                rempli: self.rempli,
            }),
            Outil::Bulle if rect.width() >= 30.0 && rect.height() >= 20.0 => self.creer_bulle(rect),
            Outil::Surligneur if !trop_petit => self.ajouter(Forme::Surligneur {
                rect,
                couleur: translucide(couleur),
            }),
            Outil::Flou if !trop_petit => self.ajouter(Forme::Flou { rect }),
            Outil::Recadrer if !trop_petit => self.recadrer(rect),
            _ => {}
        }
    }

    /// Trait à main levée (crayon ou surligneur) à partir des points tracés.
    fn forme_libre(&self, points: Vec<Pos2>) -> Forme {
        let surligneur = self.outil == Outil::Surligneur;
        Forme::Trait {
            points,
            couleur: if surligneur {
                translucide(self.couleur)
            } else {
                self.couleur
            },
            epaisseur: if surligneur {
                self.epaisseur_surligneur
            } else {
                self.epaisseur
            },
            surligneur,
        }
    }

    fn terminer_libre(&mut self, points: Vec<Pos2>) {
        if points.is_empty() {
            return;
        }
        let forme = self.forme_libre(points);
        self.ajouter(forme);
    }

    /// La forme sous le point `p` (la plus haute d'abord).
    fn forme_sous(
        &self,
        p: Pos2,
        tol: f32,
        mesure: &dyn Fn(&str, f32, &str) -> Vec2,
    ) -> Option<usize> {
        (0..self.formes.len())
            .rev()
            .find(|i| self.formes[*i].touche(p, tol, mesure))
    }

    fn contexte(&self) -> Contexte {
        if let Some(f) = self.selection.and_then(|i| self.formes.get(i)) {
            return match f {
                Forme::Fleche { .. } => Contexte::Fleche,
                Forme::Rectangle { .. } => Contexte::Cadre,
                Forme::Texte { .. } | Forme::Bulle { .. } | Forme::Etape { .. } => Contexte::Texte,
                Forme::Surligneur { .. } => Contexte::Surligneur,
                Forme::Trait { surligneur, .. } => {
                    if *surligneur {
                        Contexte::Surligneur
                    } else {
                        Contexte::Trait
                    }
                }
                Forme::Flou { .. } => Contexte::Rien,
            };
        }
        match self.outil {
            Outil::Fleche => Contexte::Fleche,
            Outil::Cadre => Contexte::Cadre,
            Outil::Texte | Outil::Bulle | Outil::Etape => Contexte::Texte,
            Outil::Surligneur => Contexte::Surligneur,
            Outil::Crayon => Contexte::Trait,
            Outil::Selection | Outil::Flou | Outil::Recadrer => Contexte::Rien,
        }
    }

    fn rafraichir_fond(&mut self, ctx: &egui::Context) {
        let flous: Vec<Forme> = self
            .formes
            .iter()
            .filter(|f| f.est_flou())
            .cloned()
            .collect();
        let signature = (self.version_base, flous);
        if self.fond.is_some() && self.signature_fond.as_ref() == Some(&signature) {
            return;
        }
        let image = rendu::composer_flous(&self.base, &signature.1);
        // Seuls des flous ont changé : on n'envoie que la zone qu'ils touchent.
        let zone = self.signature_fond.as_ref().filter(|a| a.0 == signature.0).map(|a| {
            a.1.iter()
                .chain(&signature.1)
                .filter_map(Forme::rect)
                .fold(Rect::NOTHING, Rect::union)
        });
        let options = egui::TextureOptions::LINEAR;
        match (&mut self.fond, zone) {
            (Some(fond), Some(z)) => {
                let (w, h) = image.dimensions();
                let x = (z.min.x.floor().max(0.0) as u32).min(w);
                let y = (z.min.y.floor().max(0.0) as u32).min(h);
                let l = (z.max.x.ceil().max(0.0) as u32).min(w) - x;
                let t = (z.max.y.ceil().max(0.0) as u32).min(h) - y;
                if l > 0 && t > 0 {
                    let morceau = image::imageops::crop_imm(&*image, x, y, l, t).to_image();
                    fond.set_partial([x as usize, y as usize], en_texture(&morceau), options);
                }
            }
            _ => self.fond = Some(ctx.load_texture("editeur-fond", en_texture(&image), options)),
        }
        self.signature_fond = Some(signature);
    }

    // ───────────────────────── Interface ─────────────────────────

    pub fn ui(&mut self, ctx: &egui::Context) -> Action {
        theme::appliquer(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            return Action::Fermer(self.image_si_modifiee());
        }

        let mut action = Action::Rien;
        self.clavier(ctx, &mut action);

        // Pas de recalcul du fond pendant qu'on déplace un flou.
        if self.geste.is_none() {
            self.rafraichir_fond(ctx);
        }

        self.barre_outils(ctx, &mut action);
        self.barre_etat(ctx);
        self.canevas(ctx);
        self.barre_proprietes(ctx);

        action
    }

    fn clavier(&mut self, ctx: &egui::Context, action: &mut Action) {
        if self.saisie.is_some() {
            return;
        }
        let raccourci = |touche| egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, touche);
        let (annuler, copier, enregistrer) = ctx.input_mut(|i| {
            (
                i.consume_shortcut(&raccourci(egui::Key::Z)),
                i.consume_shortcut(&raccourci(egui::Key::C)),
                i.consume_shortcut(&raccourci(egui::Key::S)),
            )
        });
        if annuler {
            self.annuler();
        }
        if copier {
            *action = Action::Copier(self.composer());
        }
        if enregistrer {
            *action = Action::Enregistrer(self.composer());
            self.modifie = false;
        }

        let (supprimer, echap) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if supprimer {
            self.supprimer_selection();
        }
        if echap {
            self.selection = None;
        }

        // Une lettre seule = choisir un outil.
        for (outil, _, _, touche) in outils() {
            if ctx.input(|i| i.modifiers.is_none() && i.key_pressed(touche)) {
                self.outil = outil;
                self.selection = None;
            }
        }
    }

    /// En haut : annuler et image à gauche, outils au centre, sortie à droite.
    fn barre_outils(&mut self, ctx: &egui::Context, action: &mut Action) {
        egui::TopBottomPanel::top("outils-editeur")
            .show_separator_line(false)
            .frame(
                egui::Frame::none()
                    .fill(theme::FOND)
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ECART;
                    if theme::bouton(ui, Icone::Annuler, None, Genre::Nu)
                        .on_hover_text(t!("Annuler (Ctrl+Z)", "Undo (Ctrl+Z)"))
                        .clicked()
                    {
                        self.annuler();
                    }
                    self.menus_image(ui);

                    // Outils centrés dans la fenêtre (ou juste après les menus si elle est étroite).
                    let largeur = 10.0 * 38.0 + 9.0 * ECART;
                    let ici = ui.cursor().min.x;
                    ui.add_space((ctx.screen_rect().center().x - largeur / 2.0 - ici).max(0.0));
                    for (outil, icone, nom, touche) in outils() {
                        if option(ui, icone, &format!("{nom}  ({})", touche.name()), self.outil == outil) {
                            self.outil = outil;
                            self.selection = None;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::bouton(
                            ui,
                            Icone::Enregistrer,
                            Some(t!("Enregistrer", "Save")),
                            Genre::Pilule,
                        )
                        .on_hover_text("Ctrl+S")
                        .clicked()
                        {
                            *action = Action::Enregistrer(self.composer());
                            self.modifie = false;
                        }
                        ui.add_space(6.0);
                        if option(ui, Icone::Dossier, t!("Enregistrer sous…", "Save as…"), false) {
                            *action = Action::EnregistrerSous(self.composer());
                        }
                        if option(ui, Icone::Copier, t!("Copier (Ctrl+C)", "Copy (Ctrl+C)"), false) {
                            *action = Action::Copier(self.composer());
                        }
                    });
                });
            });

    }

    /// Ce qui touche toute l'image : effets et taille.
    fn menus_image(&mut self, ui: &mut egui::Ui) {
        let effets_avant = self.effets;
        ui.scope(|ui| {
            theme::sans_boites(ui);
            ui.spacing_mut().button_padding.x = 8.0;
            ui.menu_button(t!("Effets", "Effects"), |ui| {
                ui.visuals_mut().widgets.inactive.bg_fill = theme::BORDURE;
                ui.checkbox(&mut self.effets.ombre, t!("Ombre portée", "Drop shadow"));
                ui.checkbox(&mut self.effets.coins, t!("Coins arrondis", "Rounded corners"));
                ui.checkbox(&mut self.effets.bordure, t!("Bordure", "Border"));
                ui.checkbox(&mut self.effets.dechire, t!("Papier déchiré", "Torn paper"));
            });
            ui.menu_button(t!("Redimensionner", "Resize"), |ui| {
                ui.add(
                    egui::Slider::new(&mut self.echelle, 10.0..=200.0)
                        .suffix(" %")
                        .text(t!("Échelle", "Scale")),
                );
                let (w, h) = self.taille_redimensionnee();
                ui.label(theme::discret(format!(
                    "{} × {}  →  {w} × {h} px",
                    self.base.width(),
                    self.base.height()
                )));
                if ui.button(t!("Appliquer", "Apply")).clicked() {
                    self.redimensionner();
                    ui.close_menu();
                }
            });
        });
        // Effets changés : on peut annuler.
        if self.effets != effets_avant {
            let effets = std::mem::replace(&mut self.effets, effets_avant);
            self.memoriser();
            self.effets = effets;
        }
    }

    /// Capsule du bas : couleur, taille, style de l'outil (ou de la forme choisie).
    fn barre_proprietes(&mut self, ctx: &egui::Context) {
        let avant = (
            self.couleur,
            self.epaisseur,
            self.taille_texte,
            self.style_fleche,
            self.style_cadre,
            self.rempli,
            self.epaisseur_surligneur,
            self.police.clone(),
        );
        let mut supprimer = false;
        let contexte = self.contexte();
        let forme_choisie = self.selection.is_some();
        if contexte == Contexte::Rien && !forme_choisie {
            return;
        }

        // (Un id par contenu : egui centre d'après la taille de l'image précédente.)
        egui::Area::new(egui::Id::new(("capsule", contexte, forme_choisie)))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -BAS_CAPSULE))
            .order(egui::Order::Middle)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(theme::PANNEAU)
                    .rounding(HAUT_CAPSULE / 2.0)
                    .inner_margin(egui::Margin::symmetric(16.0, 4.0))
                    .show(ui, |ui| ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = ECART;
                    ui.set_min_height(HAUT_CAPSULE - 8.0);

                    if contexte != Contexte::Rien {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for c in PALETTE {
                            if theme::pastille(ui, c, self.couleur == c).clicked() {
                                self.couleur = c;
                            }
                        }
                        let libre = !PALETTE.contains(&self.couleur);
                        theme::pastille_libre(ui, &mut self.couleur, libre);
                        ui.spacing_mut().item_spacing.x = ECART;
                    }

                    match contexte {
                        Contexte::Fleche | Contexte::Cadre | Contexte::Trait => {
                            ui.add_space(GROUPE);
                            choix_tailles(ui, &EPAISSEURS, &mut self.epaisseur, false);
                        }
                        Contexte::Surligneur => {
                            ui.add_space(GROUPE);
                            choix_tailles(
                                ui,
                                &EPAISSEURS_SURLIGNEUR,
                                &mut self.epaisseur_surligneur,
                                false,
                            );
                            ui.add_space(GROUPE);
                            for (libre, icone, nom) in [
                                (true, Icone::Gribouillis, t!("À main levée", "Freehand")),
                                (false, Icone::SurligneurZone, t!("Zone rectangulaire", "Rectangle area")),
                            ] {
                                if option(ui, icone, nom, self.surligneur_libre == libre) {
                                    self.surligneur_libre = libre;
                                    self.outil = Outil::Surligneur;
                                }
                            }
                        }
                        Contexte::Texte => {
                            ui.add_space(GROUPE);
                            choix_tailles(ui, &TAILLES, &mut self.taille_texte, true);
                            ui.add_space(GROUPE);
                            let polices = self.polices.clone();
                            theme::sans_boites(ui);
                            egui::ComboBox::from_id_salt("choix-police")
                                .width(120.0)
                                .selected_text(
                                    egui::RichText::new(polices.nom(&self.police))
                                        .family(polices.famille(&self.police)),
                                )
                                .show_ui(ui, |ui| {
                                    for (cle, nom) in polices.liste() {
                                        let texte = egui::RichText::new(nom.as_str())
                                            .size(16.0)
                                            .family(polices.famille(cle));
                                        ui.selectable_value(&mut self.police, cle.clone(), texte);
                                    }
                                })
                                .response
                                .on_hover_text(t!("Police", "Font"));
                            self.choix_numero(ui);
                        }
                        _ => {}
                    }

                    match contexte {
                        Contexte::Fleche => {
                            ui.add_space(GROUPE);
                            for (style, icone, nom) in styles_fleche() {
                                if option(ui, icone, nom, self.style_fleche == style) {
                                    self.style_fleche = style;
                                }
                            }
                        }
                        Contexte::Cadre => {
                            ui.add_space(GROUPE);
                            for (style, icone, nom) in styles_cadre() {
                                if option(ui, icone, nom, self.style_cadre == style) {
                                    self.style_cadre = style;
                                }
                            }
                            let nom = t!("Forme pleine (pour masquer)", "Filled shape (to hide content)");
                            ui.add_space(GROUPE);
                            if option(ui, Icone::Rempli, nom, self.rempli) {
                                self.rempli = !self.rempli;
                            }
                        }
                        _ => {}
                    }

                    if forme_choisie {
                        if contexte != Contexte::Rien {
                            ui.add_space(GROUPE);
                        }
                        if option(ui, Icone::Corbeille, t!("Supprimer la forme (Suppr)", "Delete shape (Del)"), false) {
                            supprimer = true;
                        }
                    }
                }));
            });
        if supprimer {
            self.supprimer_selection();
            return;
        }

        // Réglage changé avec une forme choisie : on l'applique à la forme.
        let apres = (
            self.couleur,
            self.epaisseur,
            self.taille_texte,
            self.style_fleche,
            self.style_cadre,
            self.rempli,
            self.epaisseur_surligneur,
            self.police.clone(),
        );
        if apres != avant {
            let Some(i) = self.selection.filter(|i| *i < self.formes.len()) else {
                return;
            };
            self.memoriser();
            let f = &mut self.formes[i];
            f.appliquer_style(apres.0, apres.1, apres.2);
            f.changer_police(&apres.7);
            match f {
                Forme::Fleche { style, .. } => *style = apres.3,
                Forme::Rectangle { style, rempli, .. } => {
                    *style = apres.4;
                    *rempli = apres.5;
                }
                Forme::Trait {
                    epaisseur,
                    surligneur,
                    ..
                } => *epaisseur = if *surligneur { apres.6 } else { apres.1 },
                _ => {}
            }
        }
    }

    fn barre_etat(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("etat-editeur")
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(theme::FOND).inner_margin(egui::Margin {
                left: 16.0,
                right: 16.0,
                // La place de la capsule : l'image ne bouge pas quand elle change.
                top: HAUT_CAPSULE + 4.0,
                bottom: 6.0,
            }))
            .show(ctx, |ui| {
                let aide = if self.saisie.is_some() {
                    t!("Entrée : nouvelle ligne · Ctrl+Entrée ou ✔ : valider · Échap ou × : annuler", "Enter: new line · Ctrl+Enter or ✔: confirm · Esc or ×: cancel")
                } else if self.selection.is_some() {
                    t!("Glisser pour déplacer · poignées pour redimensionner · Suppr pour effacer · Échap pour désélectionner", "Drag to move · handles to resize · Del to delete · Esc to deselect")
                } else {
                    match self.outil {
                        Outil::Selection => t!("Cliquer sur une annotation pour la modifier", "Click an annotation to edit it"),
                        Outil::Fleche => t!("Glisser pour tracer une flèche · clic sur une annotation pour la modifier", "Drag to draw an arrow · click an annotation to edit it"),
                        Outil::Cadre => t!("Glisser pour tracer la forme", "Drag to draw the shape"),
                        Outil::Bulle => t!("Glisser (ou cliquer) pour poser une bulle, puis écrire dedans", "Drag (or click) to place a callout, then type in it"),
                        Outil::Surligneur => {
                            t!("Glisser pour surligner (main levée ou zone : barre du bas)", "Drag to highlight (freehand or area: bottom bar)")
                        }
                        Outil::Crayon => t!("Glisser pour dessiner à main levée", "Drag to draw freehand"),
                        Outil::Texte => t!("Cliquer pour écrire · double-clic sur un texte pour le modifier", "Click to type · double-click a text to edit it"),
                        Outil::Etape => t!("Cliquer pour poser le numéro suivant", "Click to place the next number"),
                        Outil::Flou => t!("Glisser sur ce qui doit rester secret", "Drag over what must stay hidden"),
                        Outil::Recadrer => t!("Glisser pour garder seulement cette zone", "Drag to keep only this area"),
                    }
                };
                ui.horizontal(|ui| {
                    let recent = self
                        .message
                        .as_ref()
                        .filter(|(_, t)| t.elapsed() < Duration::from_secs(4));
                    match recent {
                        Some((m, _)) => {
                            ui.label(
                                egui::RichText::new(format!("✔ {m}"))
                                    .color(theme::VERT)
                                    .size(13.0),
                            );
                            ctx.request_repaint_after(Duration::from_millis(500));
                        }
                        None => {
                            ui.label(theme::discret(aide));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let m = rendu::marge(&self.effets) * 2;
                        ui.label(theme::discret(format!(
                            "{} × {} px",
                            self.base.width() + m,
                            self.base.height() + m
                        )));
                    });
                });
            });
    }

    fn canevas(&mut self, ctx: &egui::Context) {
        let polices = self.polices.clone();
        let mesure = |texte: &str, taille: f32, police: &str| -> Vec2 {
            ctx.fonts(|f| {
                f.layout_no_wrap(
                    texte.to_string(),
                    polices.id(taille, police),
                    Color32::WHITE,
                )
                .size()
            })
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::FOND))
            .show(ctx, |ui| {
                // ── Mise en page : l'image (et la marge de l'ombre) centrée ──
                let marge = rendu::marge(&self.effets) as f32;
                let (bw, bh) = (self.base.width() as f32, self.base.height() as f32);
                let dispo = ui.max_rect().shrink(20.0);
                let total = vec2(bw + 2.0 * marge, bh + 2.0 * marge);
                let s = (dispo.width() / total.x)
                    .min(dispo.height() / total.y)
                    .min(1.0);
                let zone = Rect::from_center_size(dispo.center(), total * s);
                let image_rect =
                    Rect::from_min_size(zone.min + vec2(marge, marge) * s, vec2(bw, bh) * s);
                let vers_image =
                    |p: Pos2| pos2((p.x - image_rect.min.x) / s, (p.y - image_rect.min.y) / s);
                let vers_ecran = |p: Pos2| image_rect.min + p.to_vec2() * s;
                let dans_image = |p: Pos2| pos2(p.x.clamp(0.0, bw), p.y.clamp(0.0, bh));
                let tol = 6.0 / s;

                let rep = ui.allocate_rect(zone, Sense::click_and_drag());
                let peintre = ui.painter_at(ui.max_rect());

                // ── Image + effets (aperçu) ──
                self.dessiner_effets_dessous(&peintre, image_rect, s);
                if let Some(t) = &self.fond {
                    let arrondi = if self.effets.coins { 16.0 * s } else { 0.0 };
                    egui::Image::new(egui::load::SizedTexture::from_handle(t))
                        .rounding(arrondi)
                        .paint_at(ui, image_rect);
                }

                // ── Formes ──
                let en_saisie = self.saisie.as_ref().and_then(|x| x.index);
                for (i, f) in self.formes.iter().enumerate() {
                    let masquer_texte = Some(i) == en_saisie;
                    if masquer_texte && matches!(f, Forme::Texte { .. }) {
                        continue;
                    }
                    dessiner_forme(&peintre, f, &vers_ecran, s, masquer_texte, &polices);
                }
                self.dessiner_effets_dessus(&peintre, image_rect, s);

                // ── Souris ──
                let survol = rep.hover_pos().map(vers_image);
                let poignee_sous =
                    |p: Pos2, sel: Option<usize>, formes: &[Forme]| -> Option<usize> {
                        let f = formes.get(sel?)?;
                        f.poignees()
                            .iter()
                            .position(|q| (*q - p).length() <= tol * 1.4)
                    };

                if let Some(p) = survol {
                    let curseur = if poignee_sous(p, self.selection, &self.formes).is_some() {
                        egui::CursorIcon::Crosshair
                    } else if let Some(i) = self.forme_sous(p, tol, &mesure) {
                        if self.outil == Outil::Selection || Some(i) == self.selection {
                            egui::CursorIcon::Move
                        } else {
                            egui::CursorIcon::PointingHand
                        }
                    } else {
                        match self.outil {
                            Outil::Selection => egui::CursorIcon::Default,
                            Outil::Texte => egui::CursorIcon::Text,
                            Outil::Etape => egui::CursorIcon::PointingHand,
                            _ => egui::CursorIcon::Crosshair,
                        }
                    };
                    ctx.set_cursor_icon(curseur);
                }

                // Début d'un glisser : poignée, déplacement ou nouvelle forme.
                if rep.drag_started() && self.saisie.is_none() {
                    let origine = ctx.input(|i| i.pointer.press_origin()).map(vers_image);
                    if let Some(p) = origine {
                        if let Some(k) = poignee_sous(p, self.selection, &self.formes) {
                            let index = self.selection.unwrap_or(0);
                            self.memoriser();
                            self.geste = Some(Geste::Poignee {
                                index,
                                poignee: k,
                                origine: self.formes[index].clone(),
                            });
                        } else if let Some(i) = self.forme_sous(p, tol, &mesure).filter(|i| {
                            self.outil == Outil::Selection || Some(*i) == self.selection
                        }) {
                            self.selectionner(Some(i));
                            self.memoriser();
                            self.geste = Some(Geste::Deplacer {
                                index: i,
                                depart: p,
                                origine: self.formes[i].clone(),
                            });
                        } else if self.outil == Outil::Crayon
                            || (self.outil == Outil::Surligneur && self.surligneur_libre)
                        {
                            self.selection = None;
                            self.geste = Some(Geste::Libre(vec![dans_image(p)]));
                        } else if !matches!(
                            self.outil,
                            Outil::Selection | Outil::Texte | Outil::Etape
                        ) {
                            self.selection = None;
                            let q = dans_image(p);
                            self.geste = Some(Geste::Trace { a: q, b: q });
                        } else {
                            self.selection = None;
                        }
                    }
                }

                if rep.dragged() {
                    if let Some(p) = rep.interact_pointer_pos().map(vers_image) {
                        match &mut self.geste {
                            Some(Geste::Trace { b, .. }) => *b = dans_image(p),
                            Some(Geste::Libre(points)) => {
                                let q = dans_image(p);
                                let loin = points
                                    .last()
                                    .map_or(true, |dernier| (q - *dernier).length() >= 1.5 / s);
                                if loin {
                                    points.push(q);
                                }
                            }
                            Some(Geste::Deplacer {
                                index,
                                depart,
                                origine,
                            }) => {
                                let mut f = origine.clone();
                                f.deplacer(p - *depart);
                                self.formes[*index] = f;
                            }
                            Some(Geste::Poignee {
                                index,
                                poignee,
                                origine,
                            }) => {
                                self.formes[*index] = origine.avec_poignee(*poignee, p);
                            }
                            None => {}
                        }
                    }
                }

                if rep.drag_stopped() {
                    match self.geste.take() {
                        Some(Geste::Trace { a, b }) => self.terminer_trace(a, b),
                        Some(Geste::Libre(points)) => self.terminer_libre(points),
                        autre => self.geste = autre,
                    }
                }

                // Clic simple : sélectionner, écrire, poser un numéro ou une bulle.
                if rep.clicked() && self.saisie.is_none() {
                    if let Some(p) = rep.interact_pointer_pos().map(vers_image) {
                        let sous = self.forme_sous(p, tol, &mesure);
                        let ecrit_sous = sous.filter(|i| {
                            matches!(self.formes[*i], Forme::Texte { .. } | Forme::Bulle { .. })
                        });
                        match self.outil {
                            Outil::Texte => match ecrit_sous {
                                Some(i) => self.modifier_texte(i),
                                None => {
                                    self.selection = None;
                                    self.saisie = Some(Saisie {
                                        pos: dans_image(p),
                                        texte: String::new(),
                                        index: None,
                                        largeur: None,
                                    });
                                }
                            },
                            Outil::Etape if sous.is_none() => {
                                let numero = self.prochain_numero();
                                self.numero_choisi = self.numero_choisi.map(|_| numero + 1);
                                let forme = Forme::Etape {
                                    centre: dans_image(p),
                                    numero,
                                    couleur: self.couleur,
                                    rayon: self.taille_texte * 0.6,
                                };
                                self.ajouter(forme);
                            }
                            Outil::Bulle if sous.is_none() => {
                                let coin = dans_image(p);
                                self.creer_bulle(Rect::from_min_size(coin, vec2(240.0, 80.0)));
                            }
                            _ => self.selectionner(sous),
                        }
                    }
                }
                if rep.double_clicked() && self.saisie.is_none() {
                    if let Some(p) = rep.interact_pointer_pos().map(vers_image) {
                        if let Some(i) = self.forme_sous(p, tol, &mesure).filter(|i| {
                            matches!(self.formes[*i], Forme::Texte { .. } | Forme::Bulle { .. })
                        }) {
                            self.modifier_texte(i);
                        }
                    }
                }

                // ── Aperçus et sélection ──
                match &self.geste {
                    Some(Geste::Trace { a, b }) => self.apercu(&peintre, *a, *b, &vers_ecran, s),
                    Some(Geste::Libre(points)) => {
                        let forme = self.forme_libre(points.clone());
                        dessiner_forme(&peintre, &forme, &vers_ecran, s, false, &polices);
                    }
                    _ => {}
                }
                if self.outil == Outil::Etape && self.geste.is_none() {
                    if let Some(p) = rep.hover_pos() {
                        if self.forme_sous(vers_image(p), tol, &mesure).is_none() {
                            let r = self.taille_texte * 0.6 * s;
                            peintre.circle_filled(p, r, self.couleur.gamma_multiply(0.45));
                            peintre.text(
                                p,
                                Align2::CENTER_CENTER,
                                self.prochain_numero().to_string(),
                                FontId::proportional(r * 1.25),
                                Color32::WHITE,
                            );
                        }
                    }
                }
                if let Some(f) = self.selection.and_then(|i| self.formes.get(i)) {
                    let trait_ = Stroke::new(1.5_f32, theme::accent());
                    let poignees = f.poignees();
                    // Le cadre ne sert qu'aux formes sans poignées.
                    if poignees.is_empty() {
                        let boite = f.boite(&mesure);
                        let cadre = Rect::from_min_max(vers_ecran(boite.min), vers_ecran(boite.max));
                        peintre.rect_stroke(cadre.expand(5.0), 6.0, trait_);
                    }
                    for q in poignees {
                        peintre.circle(vers_ecran(q), 5.0, Color32::WHITE, trait_);
                    }
                }

                // Fin d'un déplacement (après l'affichage, pour éviter un saut).
                if rep.drag_stopped() {
                    self.geste = None;
                }

                self.champ_texte(ctx, &vers_ecran, s);
            });
    }

    /// Ouvre la saisie sur un texte ou une bulle existants.
    fn modifier_texte(&mut self, i: usize) {
        let saisie = match &self.formes[i] {
            Forme::Texte {
                pos,
                texte,
                couleur,
                taille,
                police,
            } => {
                self.couleur = *couleur;
                self.taille_texte = *taille;
                self.police = police.clone();
                Saisie {
                    pos: *pos,
                    texte: texte.clone(),
                    index: Some(i),
                    largeur: None,
                }
            }
            Forme::Bulle {
                rect,
                texte,
                couleur,
                taille,
                police,
                ..
            } => {
                self.couleur = *couleur;
                self.taille_texte = *taille;
                self.police = police.clone();
                Saisie {
                    pos: rect.min + vec2(MARGE_BULLE, MARGE_BULLE * 0.7),
                    texte: texte.clone(),
                    index: Some(i),
                    largeur: Some(rect.width() - 2.0 * MARGE_BULLE),
                }
            }
            _ => return,
        };
        self.saisie = Some(saisie);
        self.selection = None;
    }

    /// Champ de saisie posé sur l'image, avec ✔ et ✕ à droite.
    fn champ_texte(&mut self, ctx: &egui::Context, vers_ecran: &dyn Fn(Pos2) -> Pos2, s: f32) {
        let taille = (self.taille_texte * s).max(8.0);
        let fonte_saisie = self.polices.id(taille, &self.police);
        let mut fin_saisie = None; // Some(true) = valider, Some(false) = abandonner

        // Dans une bulle, on écrit avec la couleur lisible sur la bulle.
        let dans_bulle = self
            .saisie
            .as_ref()
            .and_then(|x| x.index)
            .and_then(|i| self.formes.get(i))
            .is_some_and(|f| matches!(f, Forme::Bulle { .. }));
        let encre = if dans_bulle {
            encre_sur(self.couleur)
        } else {
            self.couleur
        };

        if let Some(saisie) = &mut self.saisie {
            let largeur = saisie.largeur.map_or(320.0, |l| (l * s).max(120.0));
            egui::Area::new(egui::Id::new("saisie-texte"))
                .fixed_pos(vers_ecran(saisie.pos) - vec2(6.0, 6.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(Color32::from_black_alpha(if dans_bulle { 40 } else { 150 }))
                        .rounding(10.0)
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                let champ = ui.add(
                                    egui::TextEdit::multiline(&mut saisie.texte)
                                        .font(fonte_saisie)
                                        .text_color(encre)
                                        .desired_width(largeur)
                                        .desired_rows(1)
                                        .frame(false)
                                        .hint_text(t!("Écris ici…", "Type here…")),
                                );
                                let ok = theme::bouton(ui, Icone::Valider, None, Genre::Pilule)
                                    .on_hover_text(t!("Valider (Ctrl+Entrée)", "Confirm (Ctrl+Enter)"));
                                let non = theme::bouton(ui, Icone::Fermer, None, Genre::Nu)
                                    .on_hover_text(t!("Annuler (Échap)", "Cancel (Esc)"));

                                let (ctrl_entree, echap) = ui.input(|i| {
                                    (
                                        i.modifiers.command && i.key_pressed(egui::Key::Enter),
                                        i.key_pressed(egui::Key::Escape),
                                    )
                                });
                                if echap || non.clicked() {
                                    fin_saisie = Some(false);
                                } else if ctrl_entree || ok.clicked() {
                                    fin_saisie = Some(true);
                                } else if champ.lost_focus() {
                                    // Clic ailleurs = valider (sauf sur ✕).
                                    fin_saisie = Some(!non.hovered());
                                } else if !champ.has_focus() && !ok.hovered() && !non.hovered() {
                                    champ.request_focus();
                                }
                            });
                        });
                });
        }

        let Some(valider) = fin_saisie else { return };
        let Some(saisie) = self.saisie.take() else {
            return;
        };
        if !valider {
            return;
        }
        let texte = saisie.texte.trim_end().to_string();
        let couleur = self.couleur;
        let taille = self.taille_texte;
        let police = self.police.clone();
        match saisie.index {
            Some(i) if i < self.formes.len() => {
                self.memoriser();
                let est_bulle = matches!(self.formes[i], Forme::Bulle { .. });
                if est_bulle {
                    if let Forme::Bulle {
                        texte: t,
                        couleur: c,
                        taille: z,
                        police: f,
                        ..
                    } = &mut self.formes[i]
                    {
                        *t = texte;
                        *c = couleur;
                        *z = taille;
                        *f = police;
                    }
                    self.selection = Some(i);
                } else if texte.trim().is_empty() {
                    self.formes.remove(i);
                } else {
                    self.formes[i] = Forme::Texte {
                        pos: saisie.pos,
                        texte,
                        couleur,
                        taille,
                        police,
                    };
                    self.selection = Some(i);
                }
            }
            _ => {
                if !texte.trim().is_empty() {
                    self.ajouter(Forme::Texte {
                        pos: saisie.pos,
                        texte,
                        couleur,
                        taille,
                        police,
                    });
                }
            }
        }
    }

    /// Ombre (sous l'image).
    fn dessiner_effets_dessous(&self, p: &egui::Painter, r: Rect, s: f32) {
        let arrondi = if self.effets.coins { 16.0 * s } else { 0.0 };
        if self.effets.ombre {
            let ombre = egui::epaint::Shadow {
                offset: vec2(0.0, 6.0 * s),
                blur: 22.0 * s,
                spread: 0.0,
                color: Color32::from_black_alpha(150),
            };
            p.add(ombre.as_shape(r, arrondi));
        }
    }

    /// Bordure et papier déchiré (par-dessus).
    fn dessiner_effets_dessus(&self, p: &egui::Painter, r: Rect, s: f32) {
        let arrondi = if self.effets.coins { 16.0 * s } else { 0.0 };
        if self.effets.bordure {
            p.rect_stroke(
                r.shrink(1.5 * s),
                arrondi,
                Stroke::new(3.0 * s, Color32::from_rgb(58, 62, 74)),
            );
        }
        if self.effets.dechire {
            // On « mange » le bas de l'image avec la couleur du fond.
            let largeur = self.base.width() as f32;
            let mut x = 0.0;
            while x < largeur {
                let x2 = (x + 3.5).min(largeur);
                let h1 = rendu::hauteur_dechirure(x);
                let h2 = rendu::hauteur_dechirure(x2);
                let points = vec![
                    pos2(r.min.x + x * s, r.max.y - h1 * s),
                    pos2(r.min.x + x2 * s, r.max.y - h2 * s),
                    pos2(r.min.x + x2 * s, r.max.y + 1.0),
                    pos2(r.min.x + x * s, r.max.y + 1.0),
                ];
                p.add(egui::Shape::convex_polygon(
                    points,
                    theme::FOND,
                    Stroke::NONE,
                ));
                x = x2;
            }
        }
    }

    /// Aperçu de la forme en cours de tracé (coordonnées image).
    fn apercu(
        &self,
        peintre: &egui::Painter,
        a: Pos2,
        b: Pos2,
        vers_ecran: &dyn Fn(Pos2) -> Pos2,
        s: f32,
    ) {
        let forme = match self.outil {
            Outil::Fleche => Forme::Fleche {
                de: a,
                a: b,
                couleur: self.couleur,
                epaisseur: self.epaisseur,
                style: self.style_fleche,
            },
            Outil::Cadre => Forme::Rectangle {
                rect: Rect::from_two_pos(a, b),
                couleur: self.couleur,
                epaisseur: self.epaisseur,
                style: self.style_cadre,
                rempli: self.rempli,
            },
            Outil::Surligneur => Forme::Surligneur {
                rect: Rect::from_two_pos(a, b),
                couleur: translucide(self.couleur),
            },
            Outil::Bulle => {
                let rect = Rect::from_two_pos(a, b);
                Forme::Bulle {
                    rect,
                    queue: pos2(
                        rect.min.x + rect.width() * 0.25,
                        rect.max.y + (rect.height() * 0.6).clamp(24.0, 70.0),
                    ),
                    couleur: self.couleur,
                    texte: String::new(),
                    taille: self.taille_texte,
                    police: self.police.clone(),
                }
            }
            Outil::Flou | Outil::Recadrer => {
                let r = Rect::from_min_max(vers_ecran(a.min(b)), vers_ecran(a.max(b)));
                if self.outil == Outil::Flou {
                    peintre.rect_filled(r, 0.0, Color32::from_gray(128).gamma_multiply(0.6));
                    peintre.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::WHITE));
                } else {
                    peintre.rect_stroke(r, 0.0, Stroke::new(2.0_f32, Color32::WHITE));
                    peintre.rect_stroke(r.expand(1.0), 0.0, Stroke::new(1.0_f32, Color32::BLACK));
                }
                return;
            }
            _ => return,
        };
        dessiner_forme(peintre, &forme, vers_ecran, s, false, &self.polices);
    }
}

fn en_texture(image: &RgbaImage) -> egui::ColorImage {
    let taille = [image.width() as usize, image.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(taille, image.as_raw())
}

/// Bouton d'option sans boîte. Vrai si on vient de cliquer.
fn option(ui: &mut egui::Ui, icone: Icone, nom: &str, choisie: bool) -> bool {
    let genre = if choisie { Genre::Choisi } else { Genre::Nu };
    theme::bouton(ui, icone, None, genre).on_hover_text(nom).clicked()
}

/// Pastilles de taille (trait ou texte) : 4 tailles prédéfinies.
fn choix_tailles(ui: &mut egui::Ui, valeurs: &[f32], courant: &mut f32, texte: bool) {
    for (k, v) in valeurs.iter().enumerate() {
        let (r, rep) = ui.allocate_exact_size(vec2(28.0, 34.0), Sense::click());
        let choisi = (*courant - v).abs() < 0.5;
        if ui.is_rect_visible(r) {
            let p = ui.painter();
            let encre = if choisi {
                theme::accent_clair()
            } else {
                theme::encre_nue(rep.hovered())
            };
            if texte {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "A",
                    FontId::proportional(10.0 + k as f32 * 3.5),
                    encre,
                );
            } else {
                p.circle_filled(r.center(), 1.5 + k as f32 * 1.9, encre);
            }
        }
        if rep
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{v:.0} px"))
            .clicked()
        {
            *courant = *v;
        }
    }
}

/// Dessine une forme avec egui (coordonnées image → écran).
fn dessiner_forme(
    p: &egui::Painter,
    f: &Forme,
    vers_ecran: &dyn Fn(Pos2) -> Pos2,
    s: f32,
    masquer_texte: bool,
    polices: &Polices,
) {
    let ecran = |r: &Rect| Rect::from_min_max(vers_ecran(r.min), vers_ecran(r.max));
    match f {
        Forme::Fleche {
            de,
            a,
            couleur,
            epaisseur,
            style,
        } => {
            let geo = rendu::geometrie_fleche(*de, *a, *epaisseur, *style);
            let trait_ = Stroke::new(epaisseur * s, *couleur);
            for (u, v) in geo.traits {
                p.line_segment([vers_ecran(u), vers_ecran(v)], trait_);
                // Bouts arrondis, comme dans le rendu final.
                p.circle_filled(vers_ecran(u), epaisseur * s / 2.0, *couleur);
                p.circle_filled(vers_ecran(v), epaisseur * s / 2.0, *couleur);
            }
            for poly in geo.pleins {
                let points = poly.into_iter().map(vers_ecran).collect();
                p.add(egui::Shape::convex_polygon(points, *couleur, Stroke::NONE));
            }
        }
        Forme::Rectangle {
            rect,
            couleur,
            epaisseur,
            style,
            rempli,
        } => {
            let r = ecran(rect);
            let trait_ = Stroke::new(epaisseur * s, *couleur);
            match style {
                StyleCadre::Ellipse => {
                    let points = points_ellipse(r);
                    if *rempli {
                        p.add(egui::Shape::convex_polygon(points, *couleur, Stroke::NONE));
                    } else {
                        p.add(egui::Shape::closed_line(points, trait_));
                    }
                }
                _ => {
                    let arrondi = if *style == StyleCadre::Arrondi {
                        (ARRONDI * s).min(r.width() / 2.0).min(r.height() / 2.0)
                    } else {
                        0.0
                    };
                    if *rempli {
                        p.rect_filled(r, arrondi, *couleur);
                    } else {
                        p.rect_stroke(r, arrondi, trait_);
                    }
                }
            }
        }
        Forme::Bulle {
            rect,
            queue,
            couleur,
            texte,
            taille,
            police,
        } => {
            let r = ecran(rect);
            let arrondi = (ARRONDI * s).min(r.width() / 2.0).min(r.height() / 2.0);
            let queue_points = rendu::triangle_queue(*rect, *queue)
                .into_iter()
                .map(vers_ecran)
                .collect();
            p.add(egui::Shape::convex_polygon(
                queue_points,
                *couleur,
                Stroke::NONE,
            ));
            p.rect_filled(r, arrondi, *couleur);
            if !masquer_texte {
                p.text(
                    vers_ecran(rect.min + vec2(MARGE_BULLE, MARGE_BULLE * 0.7)),
                    Align2::LEFT_TOP,
                    texte,
                    polices.id(taille * s, police),
                    encre_sur(*couleur),
                );
            }
        }
        Forme::Surligneur { rect, couleur } => {
            p.rect_filled(ecran(rect), 0.0, *couleur);
        }
        Forme::Trait {
            points,
            couleur,
            epaisseur,
            surligneur,
        } => {
            let largeur = epaisseur * s;
            let ecran_pts: Vec<Pos2> = points.iter().map(|q| vers_ecran(*q)).collect();
            if ecran_pts.len() == 1 {
                p.circle_filled(ecran_pts[0], largeur / 2.0, *couleur);
            } else if !ecran_pts.is_empty() {
                p.add(egui::Shape::line(
                    ecran_pts.clone(),
                    Stroke::new(largeur, *couleur),
                ));
                if !*surligneur {
                    for q in [ecran_pts[0], ecran_pts[ecran_pts.len() - 1]] {
                        p.circle_filled(q, largeur / 2.0, *couleur);
                    }
                }
            }
        }
        Forme::Texte {
            pos,
            texte,
            couleur,
            taille,
            police,
        } => {
            p.text(
                vers_ecran(*pos),
                Align2::LEFT_TOP,
                texte,
                polices.id(taille * s, police),
                *couleur,
            );
        }
        Forme::Etape {
            centre,
            numero,
            couleur,
            rayon,
        } => {
            let c = vers_ecran(*centre);
            p.circle_filled(c, (rayon + 2.5) * s, Color32::WHITE);
            p.circle_filled(c, rayon * s, *couleur);
            p.text(
                c,
                Align2::CENTER_CENTER,
                numero.to_string(),
                FontId::proportional(rayon * 1.25 * s),
                Color32::WHITE,
            );
        }
        // Les flous sont déjà dans l'image de fond.
        Forme::Flou { .. } => {}
    }
}

fn points_ellipse(r: Rect) -> Vec<Pos2> {
    let c = r.center();
    let (a, b) = (r.width() / 2.0, r.height() / 2.0);
    (0..64)
        .map(|k| {
            let t = k as f32 / 64.0 * std::f32::consts::TAU;
            c + vec2(t.cos() * a, t.sin() * b)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editeur(w: u32, h: u32) -> (egui::Context, Editeur) {
        let polices = Polices::charger();
        let ctx = egui::Context::default();
        polices.installer(&ctx);
        let base = RgbaImage::from_pixel(w, h, image::Rgba([240, 240, 240, 255]));
        (ctx, Editeur::new(0, String::new(), base, Calques::default(), polices))
    }

    /// Une image de l'interface : (triangles à dessiner).
    fn image(ctx: &egui::Context, ed: &mut Editeur) -> usize {
        let entree = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let s = ctx.run(entree, |ctx| {
            ed.ui(ctx);
        });
        ctx.tessellate(s.shapes, 1.0)
            .iter()
            .map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => m.indices.len() / 3,
                _ => 0,
            })
            .sum()
    }

    /// Chaque outil, avec et sans forme choisie, se dessine sans planter.
    #[test]
    fn tous_les_outils_se_dessinent() {
        let (ctx, mut ed) = editeur(300, 200);
        for (outil, ..) in outils() {
            ed.outil = outil;
            ed.selection = None;
            assert!(image(&ctx, &mut ed) > 0);
            ed.terminer_trace(pos2(20.0, 20.0), pos2(120.0, 90.0));
            assert!(image(&ctx, &mut ed) > 0);
        }
    }

    /// La mise à jour partielle donne la même image qu'un calcul complet.
    #[test]
    fn flou_partiel_identique() {
        let (ctx, mut ed) = editeur(90, 70);
        for (x, y, p) in ed.base.enumerate_pixels_mut() {
            *p = image::Rgba([(x * 2) as u8, (y * 3) as u8, (x * y) as u8, 255]);
        }
        let flou = |x: f32, y: f32| Forme::Flou { rect: Rect::from_min_size(pos2(x, y), vec2(33.5, 25.0)) };
        let mut ecran = egui::ColorImage::default();
        // Posé, un 2e par-dessus, déplacé, débordant de l'image, tous enlevés.
        let etapes = [vec![], vec![flou(5.3, 6.0)], vec![flou(5.3, 6.0), flou(20.0, 20.7)],
            vec![flou(40.0, 9.0), flou(20.0, 20.7)], vec![flou(-10.0, 60.0)], vec![]];
        for (k, formes) in etapes.into_iter().enumerate() {
            ed.formes = formes;
            let s = ctx.run(egui::RawInput::default(), |ctx| ed.rafraichir_fond(ctx));
            let id = ed.fond.as_ref().map(|t| t.id());
            let deltas: Vec<_> = s.textures_delta.set.iter().filter(|(i, _)| Some(*i) == id).collect();
            assert_eq!(deltas.len(), 1);
            let egui::ImageData::Color(morceau) = &deltas[0].1.image else { panic!() };
            match deltas[0].1.pos {
                None => ecran = (**morceau).clone(),
                Some([x, y]) => {
                    let [l, h] = morceau.size;
                    for j in 0..h {
                        for i in 0..l {
                            ecran[(x + i, y + j)] = morceau[(i, j)];
                        }
                    }
                }
            }
            assert_eq!(deltas[0].1.pos.is_some(), k > 0);
            assert!(ecran.pixels == en_texture(&rendu::composer_flous(&ed.base, &ed.formes)).pixels);
        }
    }

    /// `cargo test --release vitesse_editeur -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn vitesse_editeur() {
        let (ctx, mut ed) = editeur(3840, 2160);
        let t = Instant::now();
        image(&ctx, &mut ed);
        println!("ouverture 4K : {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
        for outil in [Outil::Fleche, Outil::Cadre, Outil::Texte, Outil::Surligneur] {
            ed.outil = outil;
            (0..20).for_each(|_| drop(image(&ctx, &mut ed)));
            let mut temps: Vec<f64> = (0..2000)
                .map(|_| {
                    let t = Instant::now();
                    image(&ctx, &mut ed);
                    t.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            temps.sort_by(f64::total_cmp);
            println!("image : {:.0} µs, {} triangles", temps[1000], image(&ctx, &mut ed));
        }
        ed.formes.push(Forme::Flou { rect: Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 200.0)) });
        let t = Instant::now();
        image(&ctx, &mut ed);
        println!("flou posé 4K : {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}
