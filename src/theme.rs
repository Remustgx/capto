//! Habillage de Capto : couleurs, style egui, boutons à icône.

use crate::icones::{self, Icone};
use eframe::egui::{
    self, pos2, vec2, Color32, FontId, Rect, Response, RichText, Sense, Stroke, TextStyle, Ui,
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};

/// Couleur d'accent choisie dans les réglages (orange par défaut).
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0xFF6A3D);
/// Accent avec lequel le style egui a été construit (pour le refaire si besoin).
static ACCENT_APPLIQUE: AtomicU32 = AtomicU32::new(u32::MAX);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Accent {
    Orange,
    Bleu,
    Vert,
    Violet,
    Rose,
    Turquoise,
}

impl Accent {
    pub const TOUS: [Accent; 6] = [
        Accent::Orange,
        Accent::Bleu,
        Accent::Vert,
        Accent::Violet,
        Accent::Rose,
        Accent::Turquoise,
    ];

    pub fn nom(self) -> &'static str {
        match self {
            Accent::Orange => "Orange",
            Accent::Bleu => t!("Bleu", "Blue"),
            Accent::Vert => t!("Vert", "Green"),
            Accent::Violet => "Violet",
            Accent::Rose => t!("Rose", "Pink"),
            Accent::Turquoise => "Turquoise",
        }
    }

    fn rgb(self) -> u32 {
        match self {
            Accent::Orange => 0xFF6A3D,
            Accent::Bleu => 0x3B82F6,
            Accent::Vert => 0x22C55E,
            Accent::Violet => 0x8B5CF6,
            Accent::Rose => 0xEC4899,
            Accent::Turquoise => 0x14B8A6,
        }
    }

    pub fn couleur(self) -> Color32 {
        couleur_de(self.rgb())
    }
}

pub fn definir_accent(a: Accent) {
    ACCENT_RGB.store(a.rgb(), Ordering::Relaxed);
}

fn couleur_de(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn melange(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn accent() -> Color32 {
    couleur_de(ACCENT_RGB.load(Ordering::Relaxed))
}

pub fn accent_clair() -> Color32 {
    melange(accent(), Color32::WHITE, 0.2)
}

pub fn accent_sombre() -> Color32 {
    melange(accent(), Color32::BLACK, 0.15)
}
pub const FOND: Color32 = Color32::from_rgb(22, 24, 29);
pub const PANNEAU: Color32 = Color32::from_rgb(31, 34, 41);
pub const CARTE: Color32 = Color32::from_rgb(41, 45, 54);
pub const SURVOL: Color32 = Color32::from_rgb(52, 57, 68);
pub const BORDURE: Color32 = Color32::from_rgb(54, 59, 71);
pub const TEXTE: Color32 = Color32::from_rgb(228, 231, 238);
pub const TEXTE_DOUX: Color32 = Color32::from_rgb(138, 145, 160);
pub const VERT: Color32 = Color32::from_rgb(76, 190, 110);

/// À appeler à chaque image : ne fait quelque chose que si le style a été
/// remplacé (par exemple si le système bascule en thème clair).
pub fn appliquer(ctx: &egui::Context) {
    let voulu = ACCENT_RGB.load(Ordering::Relaxed);
    if ctx.style().visuals.panel_fill == PANNEAU && ACCENT_APPLIQUE.load(Ordering::Relaxed) == voulu
    {
        return;
    }
    ACCENT_APPLIQUE.store(voulu, Ordering::Relaxed);
    let mut style = (*ctx.style()).clone();

    let mut v = egui::Visuals::dark();
    v.panel_fill = PANNEAU;
    v.window_fill = PANNEAU;
    v.extreme_bg_color = FOND;
    v.faint_bg_color = CARTE;
    v.code_bg_color = CARTE;
    v.hyperlink_color = accent();
    v.selection.bg_fill = accent();
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.window_stroke = Stroke::new(1.0_f32, BORDURE);
    v.window_rounding = egui::Rounding::same(12.0);
    v.menu_rounding = egui::Rounding::same(10.0);

    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = egui::Rounding::same(8.0);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDURE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXTE);
    v.widgets.inactive.bg_fill = CARTE;
    v.widgets.inactive.weak_bg_fill = CARTE;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXTE);
    v.widgets.hovered.bg_fill = SURVOL;
    v.widgets.hovered.weak_bg_fill = SURVOL;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent().gamma_multiply(0.7));
    v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.active.bg_fill = accent();
    v.widgets.active.weak_bg_fill = accent();
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
    v.widgets.open.weak_bg_fill = SURVOL;
    style.visuals = v;

    style.spacing.item_spacing = vec2(8.0, 8.0);
    style.spacing.button_padding = vec2(12.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.menu_margin = egui::Margin::same(10.0);
    style.spacing.window_margin = egui::Margin::same(14.0);

    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(22.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.5));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.5));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(12.0));

    ctx.set_style(style);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Discret : fond transparent, apparaît au survol.
    Normal,
    /// Sélectionné (outil actif, option activée).
    Actif,
    /// Action principale, en orange.
    Principal,
    /// Principal, aux bouts ronds (éditeur).
    Pilule,
    /// Sans aucune boîte, même au survol (éditeur).
    Nu,
    /// `Nu` choisi : couleur d'accent et petit trait dessous.
    Choisi,
}

/// Bouton avec icône, et texte optionnel.
pub fn bouton(ui: &mut Ui, icone: Icone, texte: Option<&str>, genre: Genre) -> Response {
    const ICONE: f32 = 18.0;
    let galet = texte.map(|t| {
        ui.painter()
            .layout_no_wrap(t.to_string(), FontId::proportional(14.5), TEXTE)
    });
    let largeur_texte = galet.as_ref().map_or(0.0, |g| g.size().x + 8.0);
    let (rect, rep) = ui.allocate_exact_size(
        vec2(10.0 + ICONE + largeur_texte + 10.0, 34.0),
        Sense::click(),
    );

    if ui.is_rect_visible(rect) {
        let survol = rep.hovered();
        let appui = rep.is_pointer_button_down_on();
        let (fond, encre) = match genre {
            Genre::Principal | Genre::Pilule => (
                if appui {
                    accent_sombre()
                } else if survol {
                    accent_clair()
                } else {
                    accent()
                },
                Color32::WHITE,
            ),
            Genre::Actif => (accent().gamma_multiply(0.22), accent_clair()),
            Genre::Nu => (Color32::TRANSPARENT, encre_nue(survol)),
            Genre::Choisi => (Color32::TRANSPARENT, accent_clair()),
            Genre::Normal => (
                if appui {
                    CARTE
                } else if survol {
                    SURVOL
                } else {
                    Color32::TRANSPARENT
                },
                if survol { Color32::WHITE } else { TEXTE },
            ),
        };

        let p = ui.painter();
        if fond != Color32::TRANSPARENT {
            p.rect_filled(rect, if genre == Genre::Pilule { 17.0 } else { 8.0 }, fond);
        }
        if genre == Genre::Choisi {
            let bas = pos2(rect.center().x, rect.max.y - 2.0);
            p.rect_filled(Rect::from_center_size(bas, vec2(12.0, 2.5)), 1.25, accent());
        }
        if genre == Genre::Actif {
            p.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, accent().gamma_multiply(0.8)));
        }
        let zone = Rect::from_center_size(
            pos2(rect.min.x + 10.0 + ICONE / 2.0, rect.center().y),
            vec2(ICONE, ICONE),
        );
        icones::dessiner(p, zone, icone, encre);
        if let Some(g) = galet {
            let pos = pos2(zone.max.x + 8.0, rect.center().y - g.size().y / 2.0);
            p.galley_with_override_text_color(pos, g, encre);
        }
    }

    rep.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pastille de couleur ronde (palette de l'éditeur).
pub fn pastille(ui: &mut Ui, couleur: Color32, choisie: bool) -> Response {
    let (rect, rep) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let rayon = if rep.hovered() { 9.5 } else { 8.5 };
        if choisie {
            p.circle_stroke(rect.center(), 10.5, Stroke::new(1.5_f32, Color32::WHITE));
        }
        p.circle_filled(rect.center(), rayon, couleur);
        if couleur == Color32::BLACK {
            p.circle_stroke(rect.center(), rayon, Stroke::new(1.0_f32, BORDURE));
        }
    }
    rep.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Encre des options sans boîte : grise, blanche au survol.
pub fn encre_nue(survol: bool) -> Color32 {
    if survol {
        Color32::WHITE
    } else {
        Color32::from_rgb(172, 178, 191)
    }
}

/// Menus et listes de cette zone sans boîte (seul le texte s'éclaire au survol).
pub fn sans_boites(ui: &mut Ui) {
    let w = &mut ui.visuals_mut().widgets;
    for (etat, survol) in [
        (&mut w.inactive, false),
        (&mut w.hovered, true),
        (&mut w.active, true),
        (&mut w.open, true),
    ] {
        etat.weak_bg_fill = Color32::TRANSPARENT;
        etat.bg_stroke = Stroke::NONE;
        etat.fg_stroke.color = encre_nue(survol);
    }
}

/// Pastille « autre couleur » : anneau arc-en-ciel, qui ouvre le sélecteur.
pub fn pastille_libre(ui: &mut Ui, couleur: &mut Color32, choisie: bool) {
    let (rect, rep) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let point = |k: u32| rect.center() + egui::Vec2::angled(k as f32 / 12.0 * std::f32::consts::TAU) * 8.0;
        for k in 0..12 {
            let teinte = egui::ecolor::Hsva::new(k as f32 / 12.0, 0.75, 1.0, 1.0);
            p.line_segment([point(k), point(k + 1)], Stroke::new(2.5_f32, teinte));
        }
        if choisie {
            p.circle_stroke(rect.center(), 10.5, Stroke::new(1.5_f32, Color32::WHITE));
            p.circle_filled(rect.center(), 5.0, *couleur);
        }
    }
    let rep = rep
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(t!("Autre couleur", "Other color"));
    let id = ui.make_persistent_id("autre-couleur");
    if rep.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    egui::popup::popup_above_or_below_widget(
        ui,
        id,
        &rep,
        egui::AboveOrBelow::Above,
        egui::popup::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.spacing_mut().slider_width = 275.0;
            egui::color_picker::color_picker_color32(ui, couleur, egui::color_picker::Alpha::Opaque);
        },
    );
}

/// Logo + nom, pour l'en-tête de la fenêtre principale.
pub fn entete_logo(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
    icones::logo(ui.painter(), rect, accent());
    ui.label(
        RichText::new(crate::app::NOM)
            .size(20.0)
            .strong()
            .color(Color32::WHITE),
    );
}

/// Séparateur vertical discret.
pub fn separateur(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, 26.0), Sense::hover());
    ui.painter().line_segment(
        [rect.center_top(), rect.center_bottom()],
        Stroke::new(1.0_f32, BORDURE),
    );
}

/// Petit texte grisé.
pub fn discret(texte: impl Into<String>) -> RichText {
    RichText::new(texte).color(TEXTE_DOUX).size(12.5)
}
