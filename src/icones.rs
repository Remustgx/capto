//! Icônes dessinées à la main (vectorielles) : nettes à toutes les tailles,
//! et aucune dépendance aux emojis de la police.
//!
//! Chaque icône est tracée dans une grille de 18 × 18, mise à l'échelle.

use eframe::egui::{vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icone {
    Pointeur,
    Ciseaux,
    Fusion,
    Son,
    Video,
    Stop,
    Pause,
    Lire,
    Gif,
    SurligneurZone,
    Gribouillis,
    FlecheDouble,
    FlecheOuverte,
    FlechePointillee,
    FlecheEpaisse,
    Ligne,
    Arrondi,
    Ellipse,
    Bulle,
    Rempli,
    Valider,
    Fermer,
    Zone,
    Fenetre,
    Minuteur,
    Fleche,
    Rectangle,
    Surligneur,
    Texte,
    Etape,
    Flou,
    Recadrer,
    Annuler,
    Copier,
    Enregistrer,
    Dossier,
    Corbeille,
    Reglages,
    Editer,
    Agrandir,
    /// Pile de photos : ouvrir l'historique.
    Galerie,
}

pub fn dessiner(p: &Painter, r: Rect, icone: Icone, c: Color32) {
    let s = r.width() / 18.0;
    let pt = |x: f32, y: f32| -> Pos2 { r.min + vec2(x, y) * s };
    let trait_ = Stroke::new(1.6 * s, c);
    let ligne = |points: Vec<Pos2>| {
        p.add(Shape::line(points, trait_));
    };
    let ferme = |points: Vec<Pos2>| {
        p.add(Shape::closed_line(points, trait_));
    };

    match icone {
        Icone::Pointeur => {
            ferme(vec![
                pt(4.0, 1.5),
                pt(4.0, 15.0),
                pt(7.5, 11.5),
                pt(10.0, 16.5),
                pt(12.2, 15.5),
                pt(9.8, 10.5),
                pt(14.5, 10.5),
            ]);
        }
        Icone::FlecheDouble => {
            ligne(vec![pt(6.0, 12.0), pt(12.0, 6.0)]);
            p.add(Shape::convex_polygon(
                vec![pt(15.5, 2.5), pt(14.0, 9.0), pt(9.0, 4.0)],
                c,
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![pt(2.5, 15.5), pt(4.0, 9.0), pt(9.0, 14.0)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::FlecheOuverte => {
            ligne(vec![pt(3.0, 15.0), pt(15.0, 3.0)]);
            ligne(vec![pt(8.0, 3.0), pt(15.0, 3.0), pt(15.0, 10.0)]);
        }
        Icone::FlechePointillee => {
            for k in 0..3 {
                let t = k as f32 * 3.2;
                ligne(vec![pt(3.0 + t, 15.0 - t), pt(4.8 + t, 13.2 - t)]);
            }
            p.add(Shape::convex_polygon(
                vec![pt(15.5, 2.5), pt(14.0, 10.0), pt(8.0, 4.0)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::FlecheEpaisse => {
            p.add(Shape::convex_polygon(
                vec![pt(2.5, 14.5), pt(9.0, 7.0), pt(11.0, 9.0), pt(3.5, 15.5)],
                c,
                Stroke::NONE,
            ));
            p.add(Shape::convex_polygon(
                vec![pt(16.0, 2.0), pt(14.0, 12.0), pt(6.0, 4.0)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::Ligne => {
            ligne(vec![pt(3.0, 15.0), pt(15.0, 3.0)]);
        }
        Icone::Arrondi => {
            p.rect_stroke(
                Rect::from_min_max(pt(2.5, 4.0), pt(15.5, 14.0)),
                4.0 * s,
                trait_,
            );
        }
        Icone::Ellipse => {
            let centre = pt(9.0, 9.0);
            let points: Vec<Pos2> = (0..32)
                .map(|k| {
                    let t = k as f32 / 32.0 * std::f32::consts::TAU;
                    centre + vec2(t.cos() * 7.0, t.sin() * 5.2) * s
                })
                .collect();
            ferme(points);
        }
        Icone::Bulle => {
            p.rect_stroke(
                Rect::from_min_max(pt(1.5, 2.5), pt(16.5, 12.0)),
                3.0 * s,
                trait_,
            );
            ligne(vec![pt(5.0, 12.0), pt(4.0, 16.0), pt(9.0, 12.0)]);
        }
        Icone::Rempli => {
            p.rect_filled(Rect::from_min_max(pt(3.0, 3.0), pt(15.0, 15.0)), 2.5 * s, c);
        }
        Icone::Valider => {
            let gras = Stroke::new(2.2 * s, c);
            p.add(Shape::line(
                vec![pt(3.5, 9.5), pt(7.5, 13.5), pt(14.5, 4.5)],
                gras,
            ));
        }
        Icone::Fermer => {
            let gras = Stroke::new(2.2 * s, c);
            p.line_segment([pt(4.5, 4.5), pt(13.5, 13.5)], gras);
            p.line_segment([pt(13.5, 4.5), pt(4.5, 13.5)], gras);
        }
        Icone::Video => {
            p.rect_stroke(
                Rect::from_min_max(pt(1.5, 4.5), pt(12.0, 13.5)),
                2.0 * s,
                trait_,
            );
            p.add(Shape::convex_polygon(
                vec![pt(12.5, 9.0), pt(16.5, 5.5), pt(16.5, 12.5)],
                c,
                Stroke::NONE,
            ));
            // Le point rouge « REC » : on comprend tout de suite qu'on filme.
            p.circle_filled(pt(6.75, 9.0), 2.3 * s, Color32::from_rgb(240, 72, 72));
        }
        Icone::Stop => {
            p.rect_filled(Rect::from_min_max(pt(4.0, 4.0), pt(14.0, 14.0)), 2.0 * s, c);
        }
        Icone::Pause => {
            p.rect_filled(Rect::from_min_max(pt(4.5, 3.5), pt(7.5, 14.5)), 1.0 * s, c);
            p.rect_filled(
                Rect::from_min_max(pt(10.5, 3.5), pt(13.5, 14.5)),
                1.0 * s,
                c,
            );
        }
        Icone::Lire => {
            p.add(Shape::convex_polygon(
                vec![pt(5.0, 3.0), pt(15.0, 9.0), pt(5.0, 15.0)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::Gif => {
            p.rect_stroke(
                Rect::from_min_max(pt(1.0, 4.0), pt(17.0, 14.0)),
                2.0 * s,
                trait_,
            );
            p.text(
                pt(9.0, 9.2),
                Align2::CENTER_CENTER,
                "GIF",
                FontId::proportional(7.0 * s),
                c,
            );
        }
        Icone::Son => {
            ferme(vec![pt(2.5, 7.0), pt(5.5, 7.0), pt(9.5, 3.5), pt(9.5, 14.5), pt(5.5, 11.0), pt(2.5, 11.0)]);
            ligne(vec![pt(12.0, 6.5), pt(13.0, 9.0), pt(12.0, 11.5)]);
            ligne(vec![pt(14.3, 4.5), pt(16.0, 9.0), pt(14.3, 13.5)]);
        }
        Icone::Fusion => {
            ligne(vec![pt(3.5, 2.5), pt(9.0, 9.0), pt(14.5, 2.5)]);
            ligne(vec![pt(9.0, 9.0), pt(9.0, 15.5)]);
            ligne(vec![pt(5.8, 12.5), pt(9.0, 15.7), pt(12.2, 12.5)]);
        }
        Icone::Ciseaux => {
            p.circle_stroke(pt(5.0, 13.5), 2.6 * s, trait_);
            p.circle_stroke(pt(13.0, 13.5), 2.6 * s, trait_);
            ligne(vec![pt(6.8, 11.6), pt(13.0, 2.0)]);
            ligne(vec![pt(11.2, 11.6), pt(5.0, 2.0)]);
        }
        Icone::Zone => {
            let l = 5.0;
            for (x, y, dx, dy) in [
                (2.0, 2.0, 1.0, 1.0),
                (16.0, 2.0, -1.0, 1.0),
                (2.0, 16.0, 1.0, -1.0),
                (16.0, 16.0, -1.0, -1.0),
            ] {
                ligne(vec![pt(x, y + dy * l), pt(x, y), pt(x + dx * l, y)]);
            }
            p.circle_filled(pt(9.0, 9.0), 1.5 * s, c);
        }
        Icone::Fenetre => {
            p.rect_stroke(
                Rect::from_min_max(pt(2.0, 3.0), pt(16.0, 15.0)),
                2.0 * s,
                trait_,
            );
            p.rect_filled(Rect::from_min_max(pt(2.0, 3.0), pt(16.0, 6.5)), 1.5 * s, c);
        }
        Icone::Minuteur => {
            p.circle_stroke(pt(9.0, 10.0), 6.5 * s, trait_);
            ligne(vec![pt(9.0, 6.5), pt(9.0, 10.0), pt(11.5, 11.5)]);
            ligne(vec![pt(7.0, 1.8), pt(11.0, 1.8)]);
        }
        Icone::Fleche => {
            ligne(vec![pt(3.0, 15.0), pt(12.0, 6.0)]);
            p.add(Shape::convex_polygon(
                vec![pt(15.5, 2.5), pt(14.0, 10.0), pt(8.0, 4.0)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::Rectangle => {
            p.rect_stroke(
                Rect::from_min_max(pt(2.5, 4.0), pt(15.5, 14.0)),
                1.5 * s,
                trait_,
            );
        }
        Icone::Surligneur => {
            // Un feutre penché, avec sa trace translucide.
            p.rect_filled(
                Rect::from_min_max(pt(1.0, 14.8), pt(17.0, 17.5)),
                1.0 * s,
                c.gamma_multiply(0.45),
            );
            ferme(vec![
                pt(11.5, 1.5),
                pt(16.5, 6.5),
                pt(9.0, 14.0),
                pt(4.0, 9.0),
            ]);
            p.add(Shape::convex_polygon(
                vec![pt(4.0, 9.0), pt(9.0, 14.0), pt(2.5, 15.0)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::SurligneurZone => {
            p.rect_filled(
                Rect::from_min_max(pt(1.5, 9.5), pt(16.5, 15.5)),
                1.5 * s,
                c.gamma_multiply(0.45),
            );
            ligne(vec![pt(3.0, 4.0), pt(15.0, 4.0)]);
            ligne(vec![pt(3.0, 12.5), pt(12.0, 12.5)]);
        }
        Icone::Gribouillis => {
            let points = vec![
                pt(2.0, 12.0),
                pt(5.0, 6.0),
                pt(8.0, 12.0),
                pt(11.0, 6.0),
                pt(14.0, 12.0),
                pt(16.5, 7.0),
            ];
            p.add(Shape::line(
                points,
                Stroke::new(3.2 * s, c.gamma_multiply(0.55)),
            ));
        }
        Icone::Texte => {
            let gras = Stroke::new(2.0 * s, c);
            p.line_segment([pt(3.5, 3.5), pt(14.5, 3.5)], gras);
            p.line_segment([pt(9.0, 3.5), pt(9.0, 15.5)], gras);
        }
        Icone::Etape => {
            p.circle_filled(pt(9.0, 9.0), 7.5 * s, c);
            p.text(
                pt(9.0, 9.2),
                Align2::CENTER_CENTER,
                "1",
                FontId::proportional(11.0 * s),
                Color32::from_rgb(22, 24, 29),
            );
        }
        Icone::Flou => {
            for i in 0..3 {
                for j in 0..3 {
                    let coin = pt(2.0 + 5.0 * i as f32, 2.0 + 5.0 * j as f32);
                    let opacite = if (i + j) % 2 == 0 { 1.0 } else { 0.35 };
                    p.rect_filled(
                        Rect::from_min_size(coin, vec2(4.0, 4.0) * s),
                        0.8 * s,
                        c.gamma_multiply(opacite),
                    );
                }
            }
        }
        Icone::Recadrer => {
            ligne(vec![pt(5.0, 1.5), pt(5.0, 13.0), pt(16.5, 13.0)]);
            ligne(vec![pt(1.5, 5.0), pt(13.0, 5.0), pt(13.0, 16.5)]);
        }
        Icone::Annuler => {
            // Arc de cercle de la gauche, par le haut, jusqu'en bas.
            let centre = pt(10.0, 10.0);
            let rayon = 5.5 * s;
            let points: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let angle = (180.0 + 270.0 * k as f32 / 16.0).to_radians();
                    centre + vec2(angle.cos(), angle.sin()) * rayon
                })
                .collect();
            ligne(points);
            p.add(Shape::convex_polygon(
                vec![pt(1.8, 8.5), pt(7.2, 8.5), pt(4.5, 12.5)],
                c,
                Stroke::NONE,
            ));
        }
        Icone::Copier => {
            ligne(vec![
                pt(4.5, 12.5),
                pt(2.0, 12.5),
                pt(2.0, 2.0),
                pt(12.5, 2.0),
                pt(12.5, 4.5),
            ]);
            p.rect_stroke(
                Rect::from_min_max(pt(5.5, 5.5), pt(16.0, 16.0)),
                1.5 * s,
                trait_,
            );
        }
        Icone::Enregistrer => {
            ferme(vec![
                pt(2.0, 2.0),
                pt(13.0, 2.0),
                pt(16.0, 5.0),
                pt(16.0, 16.0),
                pt(2.0, 16.0),
            ]);
            p.rect_stroke(Rect::from_min_max(pt(5.5, 2.0), pt(11.5, 6.5)), 0.0, trait_);
            p.rect_stroke(
                Rect::from_min_max(pt(5.0, 10.0), pt(13.0, 16.0)),
                0.0,
                trait_,
            );
        }
        Icone::Dossier => {
            ferme(vec![
                pt(1.5, 3.5),
                pt(7.0, 3.5),
                pt(8.5, 5.5),
                pt(16.5, 5.5),
                pt(16.5, 15.0),
                pt(1.5, 15.0),
            ]);
        }
        Icone::Corbeille => {
            ligne(vec![pt(2.0, 4.5), pt(16.0, 4.5)]);
            ligne(vec![
                pt(7.0, 4.5),
                pt(7.0, 2.5),
                pt(11.0, 2.5),
                pt(11.0, 4.5),
            ]);
            ferme(vec![
                pt(4.0, 4.5),
                pt(14.0, 4.5),
                pt(13.0, 16.0),
                pt(5.0, 16.0),
            ]);
            ligne(vec![pt(7.5, 7.5), pt(7.5, 13.0)]);
            ligne(vec![pt(10.5, 7.5), pt(10.5, 13.0)]);
        }
        Icone::Reglages => {
            let centre = pt(9.0, 9.0);
            p.circle_stroke(centre, 3.2 * s, trait_);
            let dent = Stroke::new(2.4 * s, c);
            for k in 0..8 {
                let angle = (k as f32 * 45.0).to_radians();
                let d = vec2(angle.cos(), angle.sin());
                p.line_segment([centre + d * 5.0 * s, centre + d * 7.8 * s], dent);
            }
        }
        Icone::Editer => {
            ferme(vec![
                pt(3.0, 15.0),
                pt(3.5, 11.5),
                pt(12.5, 2.5),
                pt(15.5, 5.5),
                pt(6.5, 14.5),
            ]);
            ligne(vec![pt(10.5, 4.5), pt(13.5, 7.5)]);
        }
        Icone::Galerie => {
            // La photo de derrière (on n'en voit que deux bords)…
            ligne(vec![pt(5.5, 2.5), pt(15.5, 2.5), pt(15.5, 12.0)]);
            // … et celle de devant : une montagne et un soleil.
            p.rect_stroke(Rect::from_min_max(pt(2.5, 5.5), pt(12.5, 15.5)), 1.5 * s, trait_);
            ligne(vec![pt(3.0, 14.5), pt(6.0, 10.5), pt(8.5, 13.0), pt(10.0, 11.5), pt(12.0, 14.0)]);
            p.circle_filled(pt(9.8, 8.4), 1.2 * s, c);
        }
        Icone::Agrandir => {
            ligne(vec![pt(10.0, 2.5), pt(15.5, 2.5), pt(15.5, 8.0)]);
            ligne(vec![pt(15.5, 2.5), pt(10.0, 8.0)]);
            ligne(vec![pt(8.0, 15.5), pt(2.5, 15.5), pt(2.5, 10.0)]);
            ligne(vec![pt(2.5, 15.5), pt(8.0, 10.0)]);
        }
    }
}

/// Petit logo Capto : carré arrondi orange avec le viseur.
pub fn logo(p: &Painter, r: Rect, accent: Color32) {
    p.rect_filled(r, r.width() * 0.28, accent);
    dessiner(p, r.shrink(r.width() * 0.22), Icone::Zone, Color32::WHITE);
}
