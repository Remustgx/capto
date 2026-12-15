//! Sélecteur de zone façon Screenpresso : l'écran est figé, on trace un
//! rectangle. Loupe et dimensions en direct.
//!
//! Glisser = choisir la zone · Plein écran (bouton, Entrée ou Espace) = tout l'écran · Annuler (bouton, Échap, clic droit)

use eframe::egui::{self, pos2, vec2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use image::RgbaImage;

pub enum Issue {
    EnCours,
    Annulee,
    /// L'image découpée et sa zone [x, y, largeur, hauteur] (None = tout).
    Validee(RgbaImage, Option<[u32; 4]>),
}

pub struct Selection {
    image: RgbaImage,
    texture: egui::TextureHandle,
    debut: Option<Pos2>,
    fin: Option<Pos2>,
    /// La zone servira à filmer (texte d'aide différent).
    pour_video: bool,
    /// Windows : images dessinées en place d'affilée avant d'apparaître
    /// (255 = fenêtre montrée). Voir `App::afficher_selection`.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub en_place: u8,
}

impl Selection {
    pub fn new(ctx: &egui::Context, image: RgbaImage, pour_video: bool) -> Self {
        let taille = [image.width() as usize, image.height() as usize];
        let texture = ctx.load_texture(
            "selection-zone",
            egui::ColorImage::from_rgba_unmultiplied(taille, image.as_raw()),
            egui::TextureOptions::NEAREST,
        );
        Self {
            image,
            texture,
            debut: None,
            fin: None,
            pour_video,
            en_place: 0,
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context) -> Issue {
        let (echap, entree, fermer) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space),
                i.viewport().close_requested(),
            )
        });
        if echap || fermer {
            return Issue::Annulee;
        }
        if entree && self.debut.is_none() {
            return Issue::Validee(self.image.clone(), None);
        }

        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);

        // Windows, plusieurs écrans : le clavier suit la souris. eframe redessine
        // la fenêtre *active* à chaque mouvement de souris, même ailleurs ;
        // l'écran survolé se redessinait en alternance avec l'actif (saccades,
        // éclairs blancs). L'écran survolé devient donc l'actif.
        if cfg!(windows) {
            let (survol, actif) = ctx.input(|i| (i.pointer.hover_pos().is_some(), i.viewport().focused));
            if survol && actif == Some(false) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        let mut issue = Issue::EnCours;

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let ecran = ui.max_rect();
                let (w, h) = (self.image.width() as f32, self.image.height() as f32);
                let s = (ecran.width() / w).min(ecran.height() / h);
                let zone_image = Rect::from_center_size(ecran.center(), vec2(w, h) * s);
                let vers_px = |p: Pos2| {
                    let v = (p - zone_image.min) / s;
                    pos2(v.x.clamp(0.0, w), v.y.clamp(0.0, h))
                };

                let rep = ui.allocate_rect(ecran, Sense::click_and_drag());
                if rep.secondary_clicked() {
                    issue = Issue::Annulee;
                    return;
                }
                if rep.drag_started() {
                    self.debut = rep.interact_pointer_pos();
                    self.fin = self.debut;
                }
                if rep.dragged() {
                    if let Some(p) = rep.interact_pointer_pos() {
                        self.fin = Some(p);
                    }
                }

                let peintre = ui.painter();
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                peintre.image(self.texture.id(), zone_image, uv, Color32::WHITE);

                let accent = crate::theme::accent();
                let voile = Color32::from_black_alpha(110);
                let selection = match (self.debut, self.fin) {
                    (Some(a), Some(b)) => Some(Rect::from_two_pos(a, b)),
                    _ => None,
                };

                match selection {
                    Some(r) => {
                        // Assombrir tout sauf la zone choisie.
                        let bandes = [
                            Rect::from_min_max(ecran.min, pos2(ecran.max.x, r.min.y)),
                            Rect::from_min_max(pos2(ecran.min.x, r.max.y), ecran.max),
                            Rect::from_min_max(pos2(ecran.min.x, r.min.y), pos2(r.min.x, r.max.y)),
                            Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(ecran.max.x, r.max.y)),
                        ];
                        for b in bandes {
                            peintre.rect_filled(b, 0.0, voile);
                        }
                        peintre.rect_stroke(r, 0.0, Stroke::new(1.5_f32, accent));

                        let (a, b) = (vers_px(r.min), vers_px(r.max));
                        let dims = format!("{} × {}", (b.x - a.x).round(), (b.y - a.y).round());
                        let haut = if r.min.y > ecran.min.y + 24.0 {
                            r.min.y - 22.0
                        } else {
                            r.max.y + 4.0
                        };
                        etiquette(peintre, pos2(r.min.x, haut), &dims);
                    }
                    None => {
                        peintre.rect_filled(ecran, 0.0, voile);
                        // La barre « Plein écran / Annuler » (comme le sélecteur Windows).
                        let police = FontId::proportional(20.0);
                        let texte = |t: &str, c| peintre.layout_no_wrap(t.to_string(), police.clone(), c);
                        let (g1, g2) = (
                            texte(t!("Plein écran (Entrée)", "Full screen (Enter)"), Color32::WHITE),
                            texte(t!("Annuler (Échap)", "Cancel (Esc)"), Color32::WHITE),
                        );
                        let aide = texte(
                            if self.pour_video {
                                t!("ou glisser pour choisir la zone à filmer", "or drag to choose the area to record")
                            } else {
                                t!("ou glisser pour choisir une zone", "or drag to choose an area")
                            },
                            Color32::from_gray(220),
                        );
                        let (m, ecart) = (16.0, 12.0);
                        let (b1, b2) = (g1.size() + vec2(2.0 * m, m), g2.size() + vec2(2.0 * m, m));
                        let largeur = b1.x + b2.x + 3.0 * ecart;
                        let haut = ecran.min.y + 16.0;
                        let fond = Rect::from_min_size(
                            pos2(ecran.center().x - largeur / 2.0, haut),
                            vec2(largeur, b1.y + 3.0 * ecart + aide.size().y),
                        );
                        let plein = Rect::from_min_size(fond.min + vec2(ecart, ecart), b1);
                        let annuler = Rect::from_min_size(pos2(plein.max.x + ecart, plein.min.y), b2);
                        peintre.rect_filled(fond, 14.0, Color32::from_black_alpha(215));
                        let souris = ctx.input(|i| i.pointer.hover_pos());
                        for (b, g, c) in [(plein, g1, accent), (annuler, g2, Color32::from_gray(70))] {
                            let survol = souris.is_some_and(|p| b.contains(p));
                            if survol {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let c = if survol { Color32::from_rgb(c.r().saturating_add(35), c.g().saturating_add(35), c.b().saturating_add(35)) } else { c };
                            peintre.rect_filled(b, 9.0, c);
                            peintre.galley(b.center() - g.size() / 2.0, g, Color32::WHITE);
                        }
                        peintre.galley(
                            pos2(fond.center().x - aide.size().x / 2.0, plein.max.y + ecart),
                            aide,
                            Color32::WHITE,
                        );
                        if rep.clicked() {
                            let p = rep.interact_pointer_pos();
                            if p.is_some_and(|p| plein.contains(p)) {
                                issue = Issue::Validee(self.image.clone(), None);
                                return;
                            }
                            if p.is_some_and(|p| annuler.contains(p)) {
                                issue = Issue::Annulee;
                                return;
                            }
                        }
                    }
                }

                if rep.drag_stopped() {
                    if let Some(r) = selection {
                        let (a, b) = (vers_px(r.min), vers_px(r.max));
                        let (x, y) = (a.x.round() as u32, a.y.round() as u32);
                        let (lw, lh) = ((b.x - a.x).round() as u32, (b.y - a.y).round() as u32);
                        if lw >= 3 && lh >= 3 {
                            let decoupe =
                                image::imageops::crop_imm(&self.image, x, y, lw, lh).to_image();
                            issue = Issue::Validee(decoupe, Some([x, y, lw, lh]));
                            return;
                        }
                    }
                    self.debut = None;
                    self.fin = None;
                }

                // Réticule et loupe sous le curseur.
                if let Some(p) = ctx.input(|i| i.pointer.hover_pos()) {
                    let fin = Stroke::new(1.0_f32, Color32::from_white_alpha(110));
                    peintre.line_segment([pos2(ecran.min.x, p.y), pos2(ecran.max.x, p.y)], fin);
                    peintre.line_segment([pos2(p.x, ecran.min.y), pos2(p.x, ecran.max.y)], fin);
                    loupe(peintre, &self.texture, ecran, p, vers_px(p), w, h);
                }
            });

        issue
    }
}

fn etiquette(peintre: &egui::Painter, pos: Pos2, texte: &str) {
    let police = FontId::proportional(14.0);
    let galet = peintre.layout_no_wrap(texte.to_string(), police, Color32::WHITE);
    let fond = Rect::from_min_size(pos, galet.size()).expand(4.0);
    peintre.rect_filled(fond, 4.0, Color32::from_black_alpha(200));
    peintre.galley(pos, galet, Color32::WHITE);
}

fn loupe(
    peintre: &egui::Painter,
    texture: &egui::TextureHandle,
    ecran: Rect,
    curseur: Pos2,
    px: Pos2,
    w: f32,
    h: f32,
) {
    const DEMI: f32 = 10.0; // pixels de part et d'autre du curseur
    const TAILLE: f32 = 147.0; // 21 pixels × 7

    let mut coin = curseur + vec2(24.0, 24.0);
    if coin.x + TAILLE > ecran.max.x {
        coin.x = curseur.x - 24.0 - TAILLE;
    }
    if coin.y + TAILLE + 24.0 > ecran.max.y {
        coin.y = curseur.y - 24.0 - TAILLE;
    }
    let cadre = Rect::from_min_size(coin, vec2(TAILLE, TAILLE));

    let (cx, cy) = (px.x.floor(), px.y.floor());
    let uv = Rect::from_min_max(
        pos2((cx - DEMI) / w, (cy - DEMI) / h),
        pos2((cx + DEMI + 1.0) / w, (cy + DEMI + 1.0) / h),
    );
    peintre.rect_filled(cadre, 0.0, Color32::BLACK);
    peintre.image(texture.id(), cadre, uv, Color32::WHITE);

    // Le pixel visé, encadré au centre.
    let cote = TAILLE / (2.0 * DEMI + 1.0);
    let centre = Rect::from_center_size(cadre.center(), vec2(cote, cote));
    peintre.rect_stroke(centre, 0.0, Stroke::new(1.0_f32, crate::theme::accent()));
    peintre.rect_stroke(cadre, 0.0, Stroke::new(2.0_f32, Color32::WHITE));

    etiquette(
        peintre,
        pos2(cadre.min.x, cadre.max.y + 6.0),
        &format!("{}, {}", cx as i32, cy as i32),
    );
}
