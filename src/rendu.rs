//! Dessin des annotations et des effets directement dans l'image
//! (pour copier / enregistrer). Coordonnées en pixels de l'image.

use std::borrow::Cow;
use crate::polices::Polices;
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Forme {
    Fleche {
        de: Pos2,
        a: Pos2,
        couleur: Color32,
        epaisseur: f32,
        #[serde(default)]
        style: StyleFleche,
    },
    Rectangle {
        rect: Rect,
        couleur: Color32,
        epaisseur: f32,
        #[serde(default)]
        style: StyleCadre,
        #[serde(default)]
        rempli: bool,
    },
    /// Bulle de dialogue : fond plein, texte dedans, queue vers `queue`.
    Bulle {
        rect: Rect,
        queue: Pos2,
        couleur: Color32,
        texte: String,
        taille: f32,
        #[serde(default)]
        police: String,
    },
    Surligneur {
        rect: Rect,
        couleur: Color32,
    },
    /// Trait à main levée (crayon, ou surligneur si `surligneur`).
    Trait {
        points: Vec<Pos2>,
        couleur: Color32,
        epaisseur: f32,
        #[serde(default)]
        surligneur: bool,
    },
    Texte {
        pos: Pos2,
        texte: String,
        couleur: Color32,
        taille: f32,
        #[serde(default)]
        police: String,
    },
    Etape {
        centre: Pos2,
        numero: u32,
        couleur: Color32,
        rayon: f32,
    },
    Flou {
        rect: Rect,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StyleFleche {
    #[default]
    Pleine,
    Double,
    Ouverte,
    Pointillee,
    Epaisse,
    Ligne,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StyleCadre {
    #[default]
    Rectangle,
    Arrondi,
    Ellipse,
}

/// Arrondi des cadres « arrondis » et des bulles (pixels image).
pub const ARRONDI: f32 = 12.0;
/// Marge intérieure du texte dans une bulle.
pub const MARGE_BULLE: f32 = 12.0;

/// Effets appliqués à l'image entière, après les annotations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effets {
    pub ombre: bool,
    pub coins: bool,
    pub bordure: bool,
    pub dechire: bool,
}

const MARGE_OMBRE: u32 = 28;

/// Marge ajoutée autour de l'image par les effets (l'ombre agrandit le canevas).
pub fn marge(effets: &Effets) -> u32 {
    if effets.ombre {
        MARGE_OMBRE
    } else {
        0
    }
}

/// Taille de la pointe de flèche (longueur), partagée avec l'aperçu de l'éditeur.
pub fn longueur_pointe(epaisseur: f32) -> f32 {
    (epaisseur * 4.0).max(14.0)
}

/// Image de base + toutes les formes. Les flous d'abord (ils agissent sur
/// la capture, pas sur les annotations), puis le reste dans l'ordre.
pub fn composer(base: &RgbaImage, formes: &[Forme], polices: &Polices) -> RgbaImage {
    let mut image = base.clone();
    for forme in formes.iter().filter(|f| f.est_flou()) {
        dessiner(&mut image, forme, polices);
    }
    for forme in formes.iter().filter(|f| !f.est_flou()) {
        dessiner(&mut image, forme, polices);
    }
    image
}

/// Seulement les flous (le « fond » affiché par l'éditeur).
pub fn composer_flous<'a>(base: &'a RgbaImage, formes: &[Forme]) -> Cow<'a, RgbaImage> {
    let mut image = Cow::Borrowed(base);
    for forme in formes {
        if let Forme::Flou { rect } = forme {
            pixeliser(image.to_mut(), *rect);
        }
    }
    image
}

pub fn appliquer_effets(mut image: RgbaImage, effets: &Effets) -> RgbaImage {
    if effets.bordure {
        bordure(&mut image, 3, [58, 62, 74, 255]);
    }
    if effets.dechire {
        dechirer(&mut image);
    }
    if effets.coins {
        arrondir(&mut image, 16.0);
    }
    if effets.ombre {
        image = ombre(&image);
    }
    image
}

fn dessiner(image: &mut RgbaImage, forme: &Forme, polices: &Polices) {
    match forme {
        Forme::Fleche {
            de,
            a,
            couleur,
            epaisseur,
            style,
        } => {
            let c = couleur.to_srgba_unmultiplied();
            let geo = geometrie_fleche(*de, *a, *epaisseur, *style);
            for (p, q) in geo.traits {
                segment(image, p, q, *epaisseur, c);
            }
            for poly in geo.pleins {
                polygone(image, &poly, c);
            }
        }
        Forme::Rectangle {
            rect,
            couleur,
            epaisseur,
            style,
            rempli,
        } => {
            let c = couleur.to_srgba_unmultiplied();
            let trait_ = if *rempli { None } else { Some(*epaisseur) };
            let r = *rect;
            match style {
                StyleCadre::Rectangle => {
                    remplir_sdf(image, r, &|p| sdf_rect_arrondi(p, r, 0.0), c, trait_)
                }
                StyleCadre::Arrondi => {
                    let rayon = ARRONDI.min(r.width() / 2.0).min(r.height() / 2.0);
                    remplir_sdf(image, r, &|p| sdf_rect_arrondi(p, r, rayon), c, trait_)
                }
                StyleCadre::Ellipse => remplir_sdf(image, r, &|p| sdf_ellipse(p, r), c, trait_),
            }
        }
        Forme::Bulle {
            rect,
            queue,
            couleur,
            texte: t,
            taille,
            police,
        } => {
            let c = couleur.to_srgba_unmultiplied();
            let r = *rect;
            let rayon = ARRONDI.min(r.width() / 2.0).min(r.height() / 2.0);
            let [q1, q2, q3] = triangle_queue(r, *queue);
            let zone = r.union(Rect::from_min_max(*queue, *queue));
            remplir_sdf(
                image,
                zone,
                &|p| sdf_rect_arrondi(p, r, rayon).min(sdf_triangle(p, q1, q2, q3)),
                c,
                None,
            );
            if let Some(fonte) = polices.fonte(police) {
                let encre = encre_sur(*couleur).to_srgba_unmultiplied();
                let pos = r.min + vec2(MARGE_BULLE, MARGE_BULLE * 0.7);
                texte(image, pos, t, encre, *taille, fonte);
            }
        }
        Forme::Trait {
            points,
            couleur,
            epaisseur,
            ..
        } => trace_libre(image, points, *epaisseur, couleur.to_srgba_unmultiplied()),
        Forme::Surligneur { rect, couleur } => {
            let c = couleur.to_srgba_unmultiplied();
            if let Some((x0, y0, x1, y1)) = bornes(image, *rect) {
                for y in y0..y1 {
                    for x in x0..x1 {
                        melanger(image, x as i32, y as i32, c, 1.0);
                    }
                }
            }
        }
        Forme::Texte {
            pos,
            texte: t,
            couleur,
            taille,
            police,
        } => {
            if let Some(fonte) = polices.fonte(police) {
                texte(
                    image,
                    *pos,
                    t,
                    couleur.to_srgba_unmultiplied(),
                    *taille,
                    fonte,
                );
            }
        }
        Forme::Etape {
            centre,
            numero,
            couleur,
            rayon,
        } => {
            disque(image, *centre, rayon + 2.5, [255, 255, 255, 255]);
            disque(image, *centre, *rayon, couleur.to_srgba_unmultiplied());
            if let Some(fonte) = polices.fonte("") {
                texte_centre(
                    image,
                    *centre,
                    &numero.to_string(),
                    [255, 255, 255, 255],
                    rayon * 1.25,
                    fonte,
                );
            }
        }
        Forme::Flou { rect } => pixeliser(image, *rect),
    }
}

/// Texte lisible (noir ou blanc) sur une couleur de fond.
pub fn encre_sur(fond: Color32) -> Color32 {
    let [r, g, b, _] = fond.to_srgba_unmultiplied();
    let luminance = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
    if luminance > 160.0 {
        Color32::from_rgb(20, 20, 24)
    } else {
        Color32::WHITE
    }
}

/// Fond un pixel de couleur `c` (non prémultipliée) avec une couverture 0..1.
fn melanger(image: &mut RgbaImage, x: i32, y: i32, c: [u8; 4], couverture: f32) {
    if x < 0 || y < 0 || x >= image.width() as i32 || y >= image.height() as i32 {
        return;
    }
    let alpha = (c[3] as f32 / 255.0) * couverture.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let p = image.get_pixel_mut(x as u32, y as u32);
    for k in 0..3 {
        p.0[k] = (p.0[k] as f32 * (1.0 - alpha) + c[k] as f32 * alpha).round() as u8;
    }
    p.0[3] = (p.0[3] as f32 + (255.0 - p.0[3] as f32) * alpha).round() as u8;
}

/// Rectangle (en pixels) limité à l'image : (x0, y0, x1, y1), x1/y1 exclus.
fn bornes(image: &RgbaImage, rect: Rect) -> Option<(u32, u32, u32, u32)> {
    let x0 = rect.min.x.floor().max(0.0) as u32;
    let y0 = rect.min.y.floor().max(0.0) as u32;
    let x1 = (rect.max.x.ceil().max(0.0) as u32).min(image.width());
    let y1 = (rect.max.y.ceil().max(0.0) as u32).min(image.height());
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// Trait épais et lissé de `a` à `b`.
fn segment(image: &mut RgbaImage, a: Pos2, b: Pos2, epaisseur: f32, c: [u8; 4]) {
    let r = (epaisseur / 2.0).max(0.5);
    let zone = Rect::from_two_pos(a, b).expand(r + 1.0);
    let Some((x0, y0, x1, y1)) = bornes(image, zone) else {
        return;
    };
    let ab = b - a;
    let longueur2 = ab.length_sq();
    for y in y0..y1 {
        for x in x0..x1 {
            let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
            let t = if longueur2 > 0.0 {
                ((p - a).dot(ab) / longueur2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (p - (a + ab * t)).length();
            let couverture = r + 0.5 - d;
            if couverture > 0.0 {
                melanger(image, x as i32, y as i32, c, couverture);
            }
        }
    }
}

fn disque(image: &mut RgbaImage, centre: Pos2, rayon: f32, c: [u8; 4]) {
    let zone = Rect::from_center_size(centre, vec2(rayon, rayon) * 2.0).expand(1.0);
    let Some((x0, y0, x1, y1)) = bornes(image, zone) else {
        return;
    };
    for y in y0..y1 {
        for x in x0..x1 {
            let d = (pos2(x as f32 + 0.5, y as f32 + 0.5) - centre).length();
            let couverture = rayon + 0.5 - d;
            if couverture > 0.0 {
                melanger(image, x as i32, y as i32, c, couverture);
            }
        }
    }
}

/// Remplit un polygone convexe.
fn polygone(image: &mut RgbaImage, p: &[Pos2], c: [u8; 4]) {
    if p.len() < 3 {
        return;
    }
    // Éventail de triangles depuis le premier sommet.
    for i in 1..p.len() - 1 {
        triangle(image, [p[0], p[i], p[i + 1]], c);
    }
}

fn triangle(image: &mut RgbaImage, p: [Pos2; 3], c: [u8; 4]) {
    let zone = Rect::from_points(&p).expand(1.0);
    let Some((x0, y0, x1, y1)) = bornes(image, zone) else {
        return;
    };
    for y in y0..y1 {
        for x in x0..x1 {
            let q = pos2(x as f32 + 0.5, y as f32 + 0.5);
            let couverture = 0.5 - sdf_triangle(q, p[0], p[1], p[2]);
            if couverture > 0.0 {
                melanger(image, x as i32, y as i32, c, couverture);
            }
        }
    }
}

/// Dessine une forme décrite par une « distance signée » (négative dedans).
/// `trait_` = Some(épaisseur) pour le contour, None pour remplir.
fn remplir_sdf(
    image: &mut RgbaImage,
    zone: Rect,
    sdf: &dyn Fn(Pos2) -> f32,
    c: [u8; 4],
    trait_: Option<f32>,
) {
    let marge = trait_.unwrap_or(0.0) / 2.0 + 2.0;
    let Some((x0, y0, x1, y1)) = bornes(image, zone.expand(marge)) else {
        return;
    };
    for y in y0..y1 {
        for x in x0..x1 {
            let d = sdf(pos2(x as f32 + 0.5, y as f32 + 0.5));
            let couverture = match trait_ {
                Some(ep) => ep / 2.0 + 0.5 - d.abs(),
                None => 0.5 - d,
            };
            if couverture > 0.0 {
                melanger(image, x as i32, y as i32, c, couverture);
            }
        }
    }
}

pub fn sdf_rect_arrondi(p: Pos2, r: Rect, rayon: f32) -> f32 {
    let c = r.center();
    let demi = r.size() / 2.0 - vec2(rayon, rayon);
    let q = vec2((p.x - c.x).abs() - demi.x, (p.y - c.y).abs() - demi.y);
    let dehors = vec2(q.x.max(0.0), q.y.max(0.0)).length();
    dehors + q.x.max(q.y).min(0.0) - rayon
}

pub fn sdf_ellipse(p: Pos2, r: Rect) -> f32 {
    let c = r.center();
    let (a, b) = ((r.width() / 2.0).max(1.0), (r.height() / 2.0).max(1.0));
    let (x, y) = (p.x - c.x, p.y - c.y);
    let f = (x / a).powi(2) + (y / b).powi(2) - 1.0;
    let g = vec2(2.0 * x / (a * a), 2.0 * y / (b * b)).length();
    if g < 1e-6 {
        -a.min(b)
    } else {
        f / g
    }
}

pub fn sdf_triangle(p: Pos2, a: Pos2, b: Pos2, c: Pos2) -> f32 {
    let (e0, e1, e2) = (b - a, c - b, a - c);
    let (v0, v1, v2) = (p - a, p - b, p - c);
    let proj = |v: Vec2, e: Vec2| v - e * (v.dot(e) / e.dot(e).max(1e-6)).clamp(0.0, 1.0);
    let (pq0, pq1, pq2) = (proj(v0, e0), proj(v1, e1), proj(v2, e2));
    let s = (e0.x * e2.y - e0.y * e2.x).signum();
    let d0 = (pq0.dot(pq0), s * (v0.x * e0.y - v0.y * e0.x));
    let d1 = (pq1.dot(pq1), s * (v1.x * e1.y - v1.y * e1.x));
    let d2 = (pq2.dot(pq2), s * (v2.x * e2.y - v2.y * e2.x));
    let dist = d0.0.min(d1.0).min(d2.0);
    let signe = d0.1.min(d1.1).min(d2.1);
    -dist.sqrt() * signe.signum()
}

/// Les trois sommets de la queue d'une bulle : deux sur le bord du cadre,
/// un sur la pointe.
pub fn triangle_queue(r: Rect, pointe: Pos2) -> [Pos2; 3] {
    let c = r.center();
    let d = pointe - c;
    let demi = (r.width().min(r.height()) / 4.0).clamp(4.0, 22.0);
    let rayon = ARRONDI.min(r.width() / 2.0).min(r.height() / 2.0);
    // Bord le plus proche de la direction de la pointe.
    if d.y.abs() * r.width() >= d.x.abs() * r.height() {
        let y = if d.y > 0.0 {
            r.max.y - 1.0
        } else {
            r.min.y + 1.0
        };
        let x = pointe.x.clamp(
            r.min.x + rayon + demi,
            (r.max.x - rayon - demi).max(r.min.x + rayon + demi),
        );
        [pos2(x - demi, y), pos2(x + demi, y), pointe]
    } else {
        let x = if d.x > 0.0 {
            r.max.x - 1.0
        } else {
            r.min.x + 1.0
        };
        let y = pointe.y.clamp(
            r.min.y + rayon + demi,
            (r.max.y - rayon - demi).max(r.min.y + rayon + demi),
        );
        [pos2(x, y - demi), pos2(x, y + demi), pointe]
    }
}

/// Géométrie d'une flèche, partagée par l'aperçu (egui) et le rendu final.
pub struct GeoFleche {
    /// Segments à tracer avec l'épaisseur de la flèche.
    pub traits: Vec<(Pos2, Pos2)>,
    /// Polygones convexes pleins.
    pub pleins: Vec<Vec<Pos2>>,
}

pub fn geometrie_fleche(de: Pos2, a: Pos2, ep: f32, style: StyleFleche) -> GeoFleche {
    let mut geo = GeoFleche {
        traits: Vec::new(),
        pleins: Vec::new(),
    };
    let v = a - de;
    let l = v.length();
    if l < 1.0 {
        return geo;
    }
    let dir = v / l;
    let perp = vec2(-dir.y, dir.x);
    let pointe = longueur_pointe(ep).min(l);
    let tete = |bout: Pos2, d: Vec2, longueur: f32| -> (Vec<Pos2>, Pos2) {
        let base = bout - d * longueur;
        (
            vec![
                bout,
                base + perp * longueur * 0.6,
                base - perp * longueur * 0.6,
            ],
            base,
        )
    };

    match style {
        StyleFleche::Pleine => {
            let (t, base) = tete(a, dir, pointe);
            geo.traits.push((de, base + dir));
            geo.pleins.push(t);
        }
        StyleFleche::Double => {
            let p = pointe.min(l / 2.0);
            let (t1, b1) = tete(a, dir, p);
            let (t2, b2) = tete(de, -dir, p);
            geo.traits.push((b2 - dir, b1 + dir));
            geo.pleins.push(t1);
            geo.pleins.push(t2);
        }
        StyleFleche::Ouverte => {
            geo.traits.push((de, a));
            geo.traits
                .push((a, a - dir * pointe + perp * pointe * 0.55));
            geo.traits
                .push((a, a - dir * pointe - perp * pointe * 0.55));
        }
        StyleFleche::Pointillee => {
            let (t, base) = tete(a, dir, pointe);
            let longueur = (base - de).length();
            let tiret = (ep * 3.0).max(6.0);
            let espace = (ep * 2.0).max(4.0);
            let mut t0 = 0.0;
            while t0 < longueur {
                let t1 = (t0 + tiret).min(longueur);
                geo.traits.push((de + dir * t0, de + dir * t1));
                t0 += tiret + espace;
            }
            geo.pleins.push(t);
        }
        StyleFleche::Epaisse => {
            let tete_l = (ep * 5.0).max(18.0).min(l * 0.7);
            let base = a - dir * tete_l;
            let (w0, w1, wt) = (ep * 0.35, ep * 1.2, (ep * 3.0).max(10.0));
            geo.pleins.push(vec![
                de + perp * w0,
                base + perp * w1,
                base - perp * w1,
                de - perp * w0,
            ]);
            geo.pleins.push(vec![a, base + perp * wt, base - perp * wt]);
        }
        StyleFleche::Ligne => geo.traits.push((de, a)),
    }
    geo
}

/// Trait à main levée : chaque pixel n'est peint qu'une fois (pas de
/// surépaisseur aux jointures, important pour le surligneur translucide).
fn trace_libre(image: &mut RgbaImage, points: &[Pos2], epaisseur: f32, c: [u8; 4]) {
    if points.is_empty() {
        return;
    }
    let r = (epaisseur / 2.0).max(0.5);
    let Some((x0, y0, x1, y1)) = bornes(image, Rect::from_points(points).expand(r + 2.0)) else {
        return;
    };
    let largeur = (x1 - x0) as usize;
    let mut couverture = vec![0f32; largeur * (y1 - y0) as usize];
    let segments: Vec<(Pos2, Pos2)> = if points.len() == 1 {
        vec![(points[0], points[0])]
    } else {
        points.windows(2).map(|w| (w[0], w[1])).collect()
    };
    for (a, b) in segments {
        let Some((sx0, sy0, sx1, sy1)) = bornes(image, Rect::from_two_pos(a, b).expand(r + 1.0))
        else {
            continue;
        };
        for y in sy0.max(y0)..sy1.min(y1) {
            for x in sx0.max(x0)..sx1.min(x1) {
                let d = distance_segment(pos2(x as f32 + 0.5, y as f32 + 0.5), a, b);
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                let i = (y - y0) as usize * largeur + (x - x0) as usize;
                if cov > couverture[i] {
                    couverture[i] = cov;
                }
            }
        }
    }
    for y in y0..y1 {
        for x in x0..x1 {
            let cov = couverture[(y - y0) as usize * largeur + (x - x0) as usize];
            if cov > 0.0 {
                melanger(image, x as i32, y as i32, c, cov);
            }
        }
    }
}

/// Le logo Capto (carré orange arrondi + viseur blanc), pour l'icône.
pub fn logo(taille: u32) -> RgbaImage {
    logo_de(taille, [255, 106, 61, 255])
}

/// Le logo sur un fond de la couleur donnée (rouge = enregistrement).
pub fn logo_de(taille: u32, orange: [u8; 4]) -> RgbaImage {
    let t = taille as f32;
    let mut image = RgbaImage::new(taille, taille);
    let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(t, t)).shrink(t * 0.04);
    let blanc = [255, 255, 255, 255];
    remplir_sdf(
        &mut image,
        r,
        &|p| sdf_rect_arrondi(p, r, t * 0.25),
        orange,
        None,
    );
    let (m, l, ep) = (t * 0.285, t * 0.16, t * 0.065);
    for (x, y, dx, dy) in [
        (m, m, 1.0, 1.0),
        (t - m, m, -1.0, 1.0),
        (m, t - m, 1.0, -1.0),
        (t - m, t - m, -1.0, -1.0),
    ] {
        segment(&mut image, pos2(x, y), pos2(x + dx * l, y), ep, blanc);
        segment(&mut image, pos2(x, y), pos2(x, y + dy * l), ep, blanc);
    }
    disque(&mut image, pos2(t / 2.0, t / 2.0), t * 0.055, blanc);
    image
}

/// « Flou » façon pixelisation : rend le texte illisible pour de bon.
fn pixeliser(image: &mut RgbaImage, rect: Rect) {
    const BLOC: u32 = 10;
    let Some((x0, y0, x1, y1)) = bornes(image, rect) else {
        return;
    };
    let mut by = y0;
    while by < y1 {
        let mut bx = x0;
        while bx < x1 {
            let (fx, fy) = ((bx + BLOC).min(x1), (by + BLOC).min(y1));
            let mut somme = [0u64; 4];
            let mut n = 0u64;
            for y in by..fy {
                for x in bx..fx {
                    let p = image.get_pixel(x, y).0;
                    for k in 0..4 {
                        somme[k] += p[k] as u64;
                    }
                    n += 1;
                }
            }
            let moyenne = image::Rgba(somme.map(|s| (s / n.max(1)) as u8));
            for y in by..fy {
                for x in bx..fx {
                    image.put_pixel(x, y, moyenne);
                }
            }
            bx += BLOC;
        }
        by += BLOC;
    }
}

/// `pos` = coin haut gauche du texte.
fn texte(image: &mut RgbaImage, pos: Pos2, s: &str, c: [u8; 4], taille: f32, police: &FontArc) {
    let echelle = PxScale::from(taille);
    let mise_a_l_echelle = police.as_scaled(echelle);
    let mut x = pos.x;
    let mut y = pos.y + mise_a_l_echelle.ascent();

    for caractere in s.chars() {
        if caractere == '\n' {
            x = pos.x;
            y += mise_a_l_echelle.height() + mise_a_l_echelle.line_gap();
            continue;
        }
        let id = mise_a_l_echelle.glyph_id(caractere);
        let glyphe = id.with_scale_and_position(echelle, ab_glyph::point(x, y));
        x += mise_a_l_echelle.h_advance(id);

        if let Some(contour) = police.outline_glyph(glyphe) {
            let b = contour.px_bounds();
            contour.draw(|gx, gy, couverture| {
                melanger(
                    image,
                    b.min.x as i32 + gx as i32,
                    b.min.y as i32 + gy as i32,
                    c,
                    couverture,
                );
            });
        }
    }
}

/// Un texte seul sur fond transparent (filigrane des vidéos).
pub fn image_texte(s: &str, taille: f32, couleur: Color32, police: &FontArc) -> RgbaImage {
    let t = taille_texte(s, taille, police);
    let mut image = RgbaImage::new(t.x.ceil() as u32 + 4, t.y.ceil() as u32 + 4);
    texte(
        &mut image,
        pos2(2.0, 2.0),
        s,
        couleur.to_srgba_unmultiplied(),
        taille,
        police,
    );
    image
}

/// Taille (largeur, hauteur) d'un texte d'une ligne dessiné par `texte`.
pub fn taille_texte(s: &str, taille: f32, police: &FontArc) -> Vec2 {
    let f = police.as_scaled(PxScale::from(taille));
    let largeur: f32 = s.chars().map(|ch| f.h_advance(f.glyph_id(ch))).sum();
    vec2(largeur, f.height())
}

/// Texte d'une ligne centré sur `centre` (pour les numéros d'étapes).
fn texte_centre(
    image: &mut RgbaImage,
    centre: Pos2,
    s: &str,
    c: [u8; 4],
    taille: f32,
    police: &FontArc,
) {
    let f = police.as_scaled(PxScale::from(taille));
    let largeur: f32 = s.chars().map(|ch| f.h_advance(f.glyph_id(ch))).sum();
    // Hauteur des chiffres ≈ 70 % de la taille.
    let hauteur_chiffres = taille * 0.70;
    let haut = centre.y + hauteur_chiffres / 2.0 - f.ascent();
    texte(
        image,
        pos2(centre.x - largeur / 2.0, haut),
        s,
        c,
        taille,
        police,
    );
}

// ───────────────────────── Effets ─────────────────────────

fn bordure(image: &mut RgbaImage, epaisseur: u32, c: [u8; 4]) {
    let (w, h) = image.dimensions();
    for y in 0..h {
        for x in 0..w {
            if x < epaisseur || y < epaisseur || x + epaisseur >= w || y + epaisseur >= h {
                image.put_pixel(x, y, image::Rgba(c));
            }
        }
    }
}

/// Multiplie l'alpha d'un pixel par `facteur`.
fn attenuer(image: &mut RgbaImage, x: u32, y: u32, facteur: f32) {
    let p = image.get_pixel_mut(x, y);
    p.0[3] = (p.0[3] as f32 * facteur.clamp(0.0, 1.0)).round() as u8;
}

fn arrondir(image: &mut RgbaImage, rayon: f32) {
    let (w, h) = image.dimensions();
    let r = rayon.min(w as f32 / 2.0).min(h as f32 / 2.0);
    let ri = r.ceil() as u32;
    let centres = [
        (r, r),
        (w as f32 - r, r),
        (r, h as f32 - r),
        (w as f32 - r, h as f32 - r),
    ];
    let coins = [
        (0, 0),
        (w.saturating_sub(ri), 0),
        (0, h.saturating_sub(ri)),
        (w.saturating_sub(ri), h.saturating_sub(ri)),
    ];
    for (k, (cx0, cy0)) in coins.into_iter().enumerate() {
        let (cx, cy) = centres[k];
        for y in cy0..(cy0 + ri).min(h) {
            for x in cx0..(cx0 + ri).min(w) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                // Uniquement la partie « extérieure » du coin.
                let dehors_x = if k % 2 == 0 { px < cx } else { px > cx };
                let dehors_y = if k < 2 { py < cy } else { py > cy };
                if dehors_x && dehors_y {
                    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                    attenuer(image, x, y, r + 0.5 - d);
                }
            }
        }
    }
}

/// Hauteur de la déchirure à l'abscisse `x` (pixels) : dents irrégulières
/// mais toujours les mêmes. Partagée avec l'aperçu de l'éditeur.
pub fn hauteur_dechirure(x: f32) -> f32 {
    const PAS: f32 = 7.0;
    let hasard = |k: u32| -> f32 { (k.wrapping_mul(2_654_435_761) >> 24) as f32 / 255.0 };
    let k = (x.max(0.0) / PAS).floor();
    let t = x.max(0.0) / PAS - k;
    let k = k as u32;
    4.0 + 12.0 * (hasard(k) * (1.0 - t) + hasard(k + 1) * t)
}

/// Bord inférieur déchiré.
fn dechirer(image: &mut RgbaImage) {
    let (w, h) = image.dimensions();
    if h < 30 {
        return;
    }
    for x in 0..w {
        let limite = h as f32 - hauteur_dechirure(x as f32);
        for y in (limite.floor().max(0.0) as u32)..h {
            attenuer(image, x, y, limite - y as f32 + 0.5);
        }
    }
}

/// Ombre portée douce : agrandit le canevas de MARGE_OMBRE de chaque côté.
fn ombre(image: &RgbaImage) -> RgbaImage {
    let m = MARGE_OMBRE;
    let (w, h) = image.dimensions();
    let (lw, lh) = (w + 2 * m, h + 2 * m);
    let (dx, dy) = (0u32, 6u32);

    // Masque d'opacité de l'image, décalé vers le bas.
    let mut masque = vec![0f32; (lw * lh) as usize];
    for y in 0..h {
        for x in 0..w {
            let a = image.get_pixel(x, y).0[3] as f32 / 255.0;
            let i = ((y + m + dy).min(lh - 1) * lw + (x + m + dx).min(lw - 1)) as usize;
            masque[i] = a * 0.55;
        }
    }
    for _ in 0..3 {
        flou_boite(&mut masque, lw as usize, lh as usize, 6);
    }

    let mut sortie = RgbaImage::new(lw, lh);
    for y in 0..lh {
        for x in 0..lw {
            let a = masque[(y * lw + x) as usize];
            sortie.put_pixel(x, y, image::Rgba([0, 0, 0, (a * 255.0).round() as u8]));
        }
    }
    // L'image par-dessus son ombre (composition « source over »).
    for y in 0..h {
        for x in 0..w {
            let s = image.get_pixel(x, y).0;
            let d = sortie.get_pixel_mut(x + m, y + m);
            let (sa, da) = (s[3] as f32 / 255.0, d.0[3] as f32 / 255.0);
            let oa = sa + da * (1.0 - sa);
            if oa > 0.0 {
                for k in 0..3 {
                    let v = (s[k] as f32 * sa + d.0[k] as f32 * da * (1.0 - sa)) / oa;
                    d.0[k] = v.round().clamp(0.0, 255.0) as u8;
                }
            }
            d.0[3] = (oa * 255.0).round() as u8;
        }
    }
    sortie
}

/// Flou « boîte » séparable (3 passes ≈ flou gaussien).
fn flou_boite(donnees: &mut [f32], w: usize, h: usize, r: usize) {
    let mut tampon = vec![0f32; w.max(h)];
    let n = (2 * r + 1) as f32;

    for y in 0..h {
        let ligne = &mut donnees[y * w..(y + 1) * w];
        let mut somme = 0.0;
        for i in 0..=2 * r {
            somme += ligne[i.saturating_sub(r).min(w - 1)];
        }
        for x in 0..w {
            tampon[x] = somme / n;
            let sort = x.saturating_sub(r);
            let entre = (x + r + 1).min(w - 1);
            somme += ligne[entre] - ligne[sort];
        }
        ligne.copy_from_slice(&tampon[..w]);
    }

    for x in 0..w {
        let mut somme = 0.0;
        for i in 0..=2 * r {
            somme += donnees[i.saturating_sub(r).min(h - 1) * w + x];
        }
        for y in 0..h {
            tampon[y] = somme / n;
            let sort = y.saturating_sub(r);
            let entre = (y + r + 1).min(h - 1);
            somme += donnees[entre * w + x] - donnees[sort * w + x];
        }
        for y in 0..h {
            donnees[y * w + x] = tampon[y];
        }
    }
}

// ───────────────────── Géométrie des formes (éditeur) ─────────────────────

impl Forme {
    pub fn est_flou(&self) -> bool {
        matches!(self, Forme::Flou { .. })
    }

    /// Rectangle des formes « rectangulaires ».
    pub fn rect(&self) -> Option<Rect> {
        match self {
            Forme::Rectangle { rect, .. }
            | Forme::Bulle { rect, .. }
            | Forme::Surligneur { rect, .. }
            | Forme::Flou { rect } => Some(*rect),
            _ => None,
        }
    }

    fn rect_mut(&mut self) -> Option<&mut Rect> {
        match self {
            Forme::Rectangle { rect, .. }
            | Forme::Bulle { rect, .. }
            | Forme::Surligneur { rect, .. }
            | Forme::Flou { rect } => Some(rect),
            _ => None,
        }
    }

    /// Boîte englobante. `mesure(texte, taille, police)` donne la taille d'un texte.
    pub fn boite(&self, mesure: &dyn Fn(&str, f32, &str) -> Vec2) -> Rect {
        match self {
            Forme::Fleche {
                de, a, epaisseur, ..
            } => Rect::from_two_pos(*de, *a).expand(longueur_pointe(*epaisseur) * 0.6),
            Forme::Texte {
                pos,
                texte,
                taille,
                police,
                ..
            } => Rect::from_min_size(*pos, mesure(texte, *taille, police)),
            Forme::Etape { centre, rayon, .. } => {
                Rect::from_center_size(*centre, vec2(*rayon, *rayon) * 2.0).expand(2.5)
            }
            Forme::Bulle { rect, queue, .. } => rect.union(Rect::from_min_max(*queue, *queue)),
            Forme::Trait {
                points, epaisseur, ..
            } => Rect::from_points(points).expand(epaisseur / 2.0),
            _ => self.rect().unwrap_or(Rect::NOTHING),
        }
    }

    /// Le point `p` touche-t-il la forme ? (`tol` = tolérance en pixels image)
    pub fn touche(&self, p: Pos2, tol: f32, mesure: &dyn Fn(&str, f32, &str) -> Vec2) -> bool {
        match self {
            Forme::Fleche {
                de, a, epaisseur, ..
            } => distance_segment(p, *de, *a) <= epaisseur * 1.2 + tol,
            Forme::Rectangle {
                rect,
                epaisseur,
                style,
                rempli,
                ..
            } => {
                let d = match style {
                    StyleCadre::Ellipse => sdf_ellipse(p, *rect),
                    StyleCadre::Arrondi => sdf_rect_arrondi(p, *rect, ARRONDI),
                    StyleCadre::Rectangle => sdf_rect_arrondi(p, *rect, 0.0),
                };
                if *rempli {
                    d <= tol
                } else {
                    d.abs() <= epaisseur / 2.0 + tol
                }
            }
            Forme::Bulle { rect, queue, .. } => {
                let [q1, q2, q3] = triangle_queue(*rect, *queue);
                rect.expand(tol).contains(p) || sdf_triangle(p, q1, q2, q3) <= tol
            }
            Forme::Etape { centre, rayon, .. } => (p - *centre).length() <= rayon + 2.5 + tol,
            Forme::Trait {
                points, epaisseur, ..
            } => {
                let limite = epaisseur / 2.0 + tol;
                match points.len() {
                    0 => false,
                    1 => (p - points[0]).length() <= limite,
                    _ => points
                        .windows(2)
                        .any(|w| distance_segment(p, w[0], w[1]) <= limite),
                }
            }
            _ => self.boite(mesure).expand(tol).contains(p),
        }
    }

    pub fn deplacer(&mut self, d: Vec2) {
        match self {
            Forme::Fleche { de, a, .. } => {
                *de += d;
                *a += d;
            }
            Forme::Texte { pos, .. } => *pos += d,
            Forme::Etape { centre, .. } => *centre += d,
            Forme::Trait { points, .. } => {
                for q in points.iter_mut() {
                    *q += d;
                }
            }
            Forme::Bulle { rect, queue, .. } => {
                *rect = rect.translate(d);
                *queue += d;
            }
            _ => {
                if let Some(r) = self.rect_mut() {
                    *r = r.translate(d);
                }
            }
        }
    }

    /// Poignées (pixels image) : coins du cadre, bouts de flèche, pointe de bulle.
    pub fn poignees(&self) -> Vec<Pos2> {
        match self {
            Forme::Fleche { de, a, .. } => vec![*de, *a],
            Forme::Texte { .. } | Forme::Etape { .. } | Forme::Trait { .. } => Vec::new(),
            _ => {
                let mut v = match self.rect() {
                    Some(r) => vec![
                        r.left_top(),
                        r.right_top(),
                        r.right_bottom(),
                        r.left_bottom(),
                    ],
                    None => Vec::new(),
                };
                if let Forme::Bulle { queue, .. } = self {
                    v.push(*queue);
                }
                v
            }
        }
    }

    /// Nouvelle version de `self` avec la poignée `i` amenée en `p`.
    pub fn avec_poignee(&self, i: usize, p: Pos2) -> Forme {
        let mut f = self.clone();
        match &mut f {
            Forme::Fleche { de, a, .. } => {
                if i == 0 {
                    *de = p;
                } else {
                    *a = p;
                }
            }
            Forme::Bulle { queue, .. } if i == 4 => *queue = p,
            autre => {
                let coins = self.poignees();
                if coins.len() >= 4 && i < 4 {
                    let oppose = coins[(i + 2) % 4];
                    if let Some(r) = autre.rect_mut() {
                        *r = Rect::from_two_pos(oppose, p);
                    }
                }
            }
        }
        f
    }

    /// Mise à l'échelle (redimensionnement de l'image).
    pub fn mettre_a_l_echelle(&mut self, f: f32) {
        let mul = |p: &mut Pos2| *p = pos2(p.x * f, p.y * f);
        let mul_rect = |r: &mut Rect| {
            *r = Rect::from_min_max(
                pos2(r.min.x * f, r.min.y * f),
                pos2(r.max.x * f, r.max.y * f),
            )
        };
        match self {
            Forme::Fleche {
                de, a, epaisseur, ..
            } => {
                mul(de);
                mul(a);
                *epaisseur = (*epaisseur * f).max(1.0);
            }
            Forme::Texte { pos, taille, .. } => {
                mul(pos);
                *taille = (*taille * f).max(6.0);
            }
            Forme::Etape { centre, rayon, .. } => {
                mul(centre);
                *rayon = (*rayon * f).max(4.0);
            }
            Forme::Rectangle {
                rect, epaisseur, ..
            } => {
                mul_rect(rect);
                *epaisseur = (*epaisseur * f).max(1.0);
            }
            Forme::Bulle {
                rect,
                queue,
                taille,
                ..
            } => {
                mul_rect(rect);
                mul(queue);
                *taille = (*taille * f).max(6.0);
            }
            Forme::Surligneur { rect, .. } | Forme::Flou { rect } => mul_rect(rect),
            Forme::Trait {
                points, epaisseur, ..
            } => {
                for q in points.iter_mut() {
                    mul(q);
                }
                *epaisseur = (*epaisseur * f).max(1.0);
            }
        }
    }

    /// Couleur « opaque » de la forme (pour la palette de l'éditeur).
    pub fn couleur(&self) -> Option<Color32> {
        match self {
            Forme::Fleche { couleur, .. }
            | Forme::Rectangle { couleur, .. }
            | Forme::Bulle { couleur, .. }
            | Forme::Texte { couleur, .. }
            | Forme::Etape { couleur, .. } => Some(*couleur),
            Forme::Trait {
                couleur,
                surligneur: false,
                ..
            } => Some(*couleur),
            Forme::Surligneur { couleur, .. }
            | Forme::Trait {
                couleur,
                surligneur: true,
                ..
            } => {
                let [r, g, b, _] = couleur.to_srgba_unmultiplied();
                Some(Color32::from_rgb(r, g, b))
            }
            Forme::Flou { .. } => None,
        }
    }

    pub fn epaisseur(&self) -> Option<f32> {
        match self {
            Forme::Fleche { epaisseur, .. }
            | Forme::Rectangle { epaisseur, .. }
            | Forme::Trait { epaisseur, .. } => Some(*epaisseur),
            _ => None,
        }
    }

    /// Police d'un texte ou d'une bulle.
    pub fn police(&self) -> Option<&str> {
        match self {
            Forme::Texte { police, .. } | Forme::Bulle { police, .. } => Some(police.as_str()),
            _ => None,
        }
    }

    pub fn changer_police(&mut self, nouvelle: &str) {
        if let Forme::Texte { police, .. } | Forme::Bulle { police, .. } = self {
            *police = nouvelle.to_string();
        }
    }

    /// Taille du texte (ou taille équivalente pour un numéro d'étape).
    pub fn taille(&self) -> Option<f32> {
        match self {
            Forme::Texte { taille, .. } | Forme::Bulle { taille, .. } => Some(*taille),
            Forme::Etape { rayon, .. } => Some(*rayon / 0.6),
            _ => None,
        }
    }

    /// Applique couleur, épaisseur et taille choisies dans la barre d'outils.
    pub fn appliquer_style(&mut self, c: Color32, ep: f32, taille: f32) {
        match self {
            Forme::Fleche {
                couleur, epaisseur, ..
            }
            | Forme::Rectangle {
                couleur, epaisseur, ..
            } => {
                *couleur = c;
                *epaisseur = ep;
            }
            Forme::Surligneur { couleur, .. } => *couleur = translucide(c),
            // L'épaisseur d'un trait est réglée par l'éditeur (crayon ou surligneur).
            Forme::Trait {
                couleur,
                surligneur,
                ..
            } => {
                *couleur = if *surligneur { translucide(c) } else { c };
            }
            Forme::Texte {
                couleur, taille: t, ..
            }
            | Forme::Bulle {
                couleur, taille: t, ..
            } => {
                *couleur = c;
                *t = taille;
            }
            Forme::Etape { couleur, rayon, .. } => {
                *couleur = c;
                *rayon = taille * 0.6;
            }
            Forme::Flou { .. } => {}
        }
    }
}

/// Version translucide d'une couleur, pour le surligneur.
pub fn translucide(c: Color32) -> Color32 {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, 90)
}

fn distance_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    let t = if l2 > 0.0 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - (a + ab * t)).length()
}
