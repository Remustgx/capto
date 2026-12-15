//! Windows : le sélecteur de zone en fenêtres natives, une par écran.
//!
//! Comme mark-shot : des fenêtres Win32 dessinées sur le CPU, créées une
//! fois puis cachées et réutilisées. Les fenêtres egui (OpenGL) mettaient
//! ~350 ms chacune à se créer, et gardées ouvertes elles rendaient les
//! vrais écrans noirs (A_FAIRE.md). Ici l'image est posée avant que la
//! fenêtre n'apparaisse : pas d'éclair.
//!
//! Glisser = zone (elle peut chevaucher deux écrans) · Entrée ou Espace =
//! l'écran sous la souris · Échap / clic droit = annuler.

use std::cell::RefCell;

use eframe::egui;
use image::RgbaImage;

use crate::calque::{Calque, DefWindowProcW, ShowWindow, Toile};
use crate::capture::{self, Ecran};
use crate::selection::Issue;

#[link(name = "user32")]
extern "system" {
    fn SetCapture(h: isize) -> isize;
    fn ReleaseCapture() -> i32;
    fn SetForegroundWindow(h: isize) -> i32;
    fn SetCursor(c: isize) -> isize;
    fn LoadCursorW(instance: isize, nom: usize) -> isize;
    fn RegisterHotKey(h: isize, id: i32, modif: u32, touche: u32) -> i32;
    fn UnregisterHotKey(h: isize, id: i32) -> i32;
}

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_SPACE: u32 = 0x20;
/// Touches prises même sans le clavier (Windows peut refuser de nous le donner).
const TOUCHES: [u32; 3] = [VK_ESCAPE, VK_RETURN, VK_SPACE];

/// La fenêtre d'un écran et son image (claire, et assombrie par le voile).
struct Fenetre {
    calque: Calque,
    ecran: Ecran,
    image: RgbaImage,
    clair: Vec<u32>,
    sombre: Vec<u32>,
}

#[derive(Default)]
struct Etat {
    fenetres: Vec<Fenetre>,
    /// Coins du rectangle tracé, en pixels du bureau.
    debut: Option<[i32; 2]>,
    fin: Option<[i32; 2]>,
    souris: [i32; 2],
    pour_video: bool,
    ouvert: bool,
    issue: Option<(Option<Ecran>, Issue)>,
    ctx: Option<egui::Context>,
}

thread_local! {
    static ETAT: RefCell<Etat> = RefCell::default();
}

/// Ouvre le sélecteur sur ces écrans (fil principal). Le résultat se lit
/// avec `prendre`, la fenêtre principale est réveillée quand il arrive.
pub fn ouvrir(ctx: &egui::Context, images: Vec<(Ecran, RgbaImage)>, pour_video: bool) {
    ETAT.with_borrow_mut(|etat| {
        // Les fenêtres des écrans qui ont disparu ou changé sont refaites.
        etat.fenetres.retain(|f| images.iter().any(|(e, _)| meme_place(e, &f.ecran)));
        for (e, image) in images {
            let (clair, sombre) = convertir(&image);
            match etat.fenetres.iter_mut().find(|f| meme_place(&e, &f.ecran)) {
                Some(f) => {
                    (f.ecran, f.image, f.clair, f.sombre) = (e, image, clair, sombre);
                }
                None => {
                    // layered, toujours devant, pas dans la barre des tâches.
                    const EX: u32 = 0x0008_0000 | 0x0000_0008 | 0x0000_0080;
                    let titre = format!("Capto – sélection {},{}", e.x, e.y);
                    let Some(calque) =
                        Calque::creer_avec("CaptoSelection", procedure, EX, &titre, e.x, e.y, e.w as i32, e.h as i32)
                    else {
                        continue;
                    };
                    etat.fenetres.push(Fenetre { calque, ecran: e, image, clair, sombre });
                }
            }
        }
        etat.debut = None;
        etat.fin = None;
        etat.pour_video = pour_video;
        etat.issue = None;
        etat.ctx = Some(ctx.clone());
        let p = capture::souris().unwrap_or_default();
        etat.souris = p;
        // Dessinées d'abord, montrées ensuite : elles apparaissent prêtes.
        for i in 0..etat.fenetres.len() {
            dessiner(etat, i);
        }
        for f in &etat.fenetres {
            unsafe { ShowWindow(f.calque.hwnd, 8) }; // SW_SHOWNA
        }
        if let Some(f) = etat.fenetres.iter().find(|f| dedans(&f.ecran, p)).or(etat.fenetres.first()) {
            unsafe {
                SetForegroundWindow(f.calque.hwnd);
                for (id, &t) in TOUCHES.iter().enumerate() {
                    RegisterHotKey(f.calque.hwnd, id as i32 + 1, 0, t);
                }
            }
        }
        etat.ouvert = true;
    });
}

/// Le résultat, une seule fois : l'écran choisi et l'issue.
pub fn prendre() -> Option<(Option<Ecran>, Issue)> {
    ETAT.with_borrow_mut(|e| e.issue.take())
}

fn meme_place(a: &Ecran, b: &Ecran) -> bool {
    (a.x, a.y, a.w, a.h) == (b.x, b.y, b.w, b.h)
}

fn dedans(e: &Ecran, [x, y]: [i32; 2]) -> bool {
    (e.x..e.x + e.w as i32).contains(&x) && (e.y..e.y + e.h as i32).contains(&y)
}

/// RGBA → BGRA opaque, et la même assombrie (voile noir à 110/255).
fn convertir(image: &RgbaImage) -> (Vec<u32>, Vec<u32>) {
    let n = (image.width() * image.height()) as usize;
    let (mut clair, mut sombre) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for p in image.pixels() {
        let [r, g, b, _] = p.0;
        clair.push(0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32);
        let s = |c: u8| c as u32 * 145 / 255;
        sombre.push(0xff00_0000 | s(r) << 16 | s(g) << 8 | s(b));
    }
    (clair, sombre)
}

/// Le rectangle tracé (x0, y0, x1, y1), en pixels du bureau.
fn rectangle(etat: &Etat) -> Option<[i32; 4]> {
    let (a, b) = (etat.debut?, etat.fin?);
    Some([a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])])
}

/// Redessine la fenêtre `i`.
fn dessiner(etat: &mut Etat, i: usize) {
    let r = rectangle(etat);
    let (souris, pour_video, en_glisser) = (etat.souris, etat.pour_video, etat.debut.is_some());
    // Les dimensions s'affichent sur l'écran où commence la zone (sinon celui de la souris).
    let ecran_du_coin = r.and_then(|[x0, y0, ..]| etat.fenetres.iter().position(|f| dedans(&f.ecran, [x0, y0])));
    let f = &mut etat.fenetres[i];
    let e = f.ecran;
    let echelle = e.f.max(1.0);
    let t = &mut f.calque.toile;
    if t.px.len() != f.sombre.len() {
        return; // l'image ne correspond pas à la fenêtre
    }
    let (w, h) = (t.w, t.h);
    let accent = crate::theme::accent().to_array();
    let blanc = [255, 255, 255, 255];

    // Tout assombri, sauf la zone choisie.
    t.px.copy_from_slice(&f.sombre);
    let zone = r.map(|[x0, y0, x1, y1]| [x0 - e.x, y0 - e.y, x1 - e.x, y1 - e.y]);
    if let Some([x0, y0, x1, y1]) = zone {
        let (cx0, cx1) = (x0.clamp(0, w) as usize, x1.clamp(0, w) as usize);
        for y in y0.clamp(0, h)..y1.clamp(0, h) {
            let ligne = y as usize * w as usize;
            t.px[ligne + cx0..ligne + cx1].copy_from_slice(&f.clair[ligne + cx0..ligne + cx1]);
        }
        cadre(t, [x0, y0, x1, y1], (1.5 * echelle).round().max(1.0) as i32, accent);
    }

    let ici = dedans(&e, souris);
    let (mx, my) = (souris[0] - e.x, souris[1] - e.y);
    let police = 14.0 * echelle;

    // Les dimensions de la zone, au-dessus (ou en dessous si pas de place).
    if let (Some([x0, y0, _, y1]), Some([rx0, ry0, rx1, ry1])) = (zone, r) {
        if ecran_du_coin == Some(i) || (ecran_du_coin.is_none() && ici) {
            let texte = format!("{} × {}", rx1 - rx0, ry1 - ry0);
            let haut = if y0 as f32 > 24.0 * echelle { y0 as f32 - 22.0 * echelle } else { y1 as f32 + 4.0 * echelle };
            etiquette(t, x0.max(0) as f32, haut, &texte, police);
        }
    }

    // Réticule et loupe, sur l'écran de la souris.
    if ici {
        let fin = [110, 110, 110, 110]; // blanc à 110/255, prémultiplié
        for x in 0..w {
            t.poser(x, my, fin, 1.0);
        }
        for y in 0..h {
            t.poser(mx, y, fin, 1.0);
        }
        loupe(t, &f.clair, mx, my, echelle, accent, blanc);
    }

    // La petite barre « Plein écran / Annuler », par-dessus le reste.
    if let Some([fond, plein, annuler]) = barre(&e, souris, en_glisser) {
        let police = TAILLE_BARRE * echelle;
        t.rectangle(fond, 14.0 * echelle, [0, 0, 0, 215]);
        for (b, texte, couleur) in [
            (plein, t!("Plein écran (Entrée)", "Full screen (Enter)"), accent),
            (annuler, t!("Annuler (Échap)", "Cancel (Esc)"), [70, 70, 70, 255]),
        ] {
            let survol = sur(b, [mx as f32, my as f32]);
            let c = if survol { couleur.map(|v| v.saturating_add(35)) } else { couleur };
            t.rectangle(b, 9.0 * echelle, c);
            let (lt, ht) = Toile::mesurer(texte, police);
            t.texte((b.0 + b.2 - lt) / 2.0, (b.1 + b.3 - ht) / 2.0, texte, police, blanc);
        }
        let aide = if pour_video {
            t!("ou glisser pour choisir la zone à filmer", "or drag to choose the area to record")
        } else {
            t!("ou glisser pour choisir une zone", "or drag to choose an area")
        };
        let (lt, _) = Toile::mesurer(aide, police * 0.9);
        t.texte((w as f32 - lt) / 2.0, fond.3 - police * 1.5, aide, police * 0.9, [220, 220, 220, 255]);
    }
    f.calque.afficher();
}

/// Taille du texte de la barre, en points.
const TAILLE_BARRE: f32 = 20.0;

/// La barre de l'écran `e` (sous la souris, hors glisser), en pixels de cet
/// écran : [fond, bouton Plein écran, bouton Annuler].
fn barre(e: &Ecran, souris: [i32; 2], en_glisser: bool) -> Option<[(f32, f32, f32, f32); 3]> {
    if en_glisser || !dedans(e, souris) {
        return None;
    }
    let s = e.f.max(1.0);
    let police = TAILLE_BARRE * s;
    let (m, ecart) = (0.8 * police, 0.6 * police);
    let (l1, h) = Toile::mesurer(t!("Plein écran (Entrée)", "Full screen (Enter)"), police);
    let (l2, _) = Toile::mesurer(t!("Annuler (Échap)", "Cancel (Esc)"), police);
    let (b1, b2, bh) = (l1 + 2.0 * m, l2 + 2.0 * m, h + m);
    let largeur = b1 + b2 + 3.0 * ecart;
    let (x0, y0) = ((e.w as f32 - largeur) / 2.0, 16.0 * s);
    let haut_boutons = y0 + ecart;
    let fond = (x0, y0, x0 + largeur, haut_boutons + bh + ecart + 1.5 * police);
    let plein = (x0 + ecart, haut_boutons, x0 + ecart + b1, haut_boutons + bh);
    let annuler = (plein.2 + ecart, haut_boutons, plein.2 + ecart + b2, haut_boutons + bh);
    Some([fond, plein, annuler])
}

fn sur(b: (f32, f32, f32, f32), [x, y]: [f32; 2]) -> bool {
    x >= b.0 && x < b.2 && y >= b.1 && y < b.3
}

/// Le bouton de la barre sous `point` (bureau) : Some(true) = Plein écran,
/// Some(false) = Annuler.
fn bouton_sous(etat: &Etat, point: [i32; 2]) -> Option<bool> {
    let e = etat.fenetres.iter().map(|f| f.ecran).find(|e| dedans(e, point))?;
    let [_, plein, annuler] = barre(&e, point, etat.debut.is_some())?;
    let p = [(point[0] - e.x) as f32, (point[1] - e.y) as f32];
    if sur(plein, p) {
        Some(true)
    } else if sur(annuler, p) {
        Some(false)
    } else {
        None
    }
}

/// Contour de `b` (x0, y0, x1, y1), à l'intérieur, épais de `ep` pixels.
fn cadre(t: &mut Toile, [x0, y0, x1, y1]: [i32; 4], ep: i32, c: [u8; 4]) {
    for (bx0, by0, bx1, by1) in [
        (x0, y0, x1, y0 + ep),
        (x0, y1 - ep, x1, y1),
        (x0, y0, x0 + ep, y1),
        (x1 - ep, y0, x1, y1),
    ] {
        for y in by0.max(0)..by1.min(t.h) {
            for x in bx0.max(0)..bx1.min(t.w) {
                t.poser(x, y, c, 1.0);
            }
        }
    }
}

fn etiquette(t: &mut Toile, x: f32, y: f32, texte: &str, police: f32) {
    let (lt, ht) = Toile::mesurer(texte, police);
    let m = police * 0.3;
    t.rectangle((x - m, y - m, x + lt + m, y + ht + m), m, [0, 0, 0, 200]);
    t.texte(x, y, texte, police, [255, 255, 255, 255]);
}

/// 21 × 21 pixels autour du curseur, agrandis 7 fois, et leurs coordonnées.
fn loupe(t: &mut Toile, clair: &[u32], mx: i32, my: i32, echelle: f32, accent: [u8; 4], blanc: [u8; 4]) {
    const DEMI: i32 = 10;
    let zoom = (7.0 * echelle).round() as i32;
    let taille = (2 * DEMI + 1) * zoom;
    let marge = (24.0 * echelle) as i32;
    let mut x0 = mx + marge;
    if x0 + taille > t.w {
        x0 = mx - marge - taille;
    }
    let mut y0 = my + marge;
    if y0 + taille + marge > t.h {
        y0 = my - marge - taille;
    }
    let (w, h) = (t.w, t.h);
    for dy in 0..taille {
        for dx in 0..taille {
            let (sx, sy) = (mx - DEMI + dx / zoom, my - DEMI + dy / zoom);
            let (x, y) = (x0 + dx, y0 + dy);
            if x < 0 || y < 0 || x >= w || y >= h {
                continue;
            }
            t.px[(y * w + x) as usize] =
                if sx < 0 || sy < 0 || sx >= w || sy >= h { 0xff00_0000 } else { clair[(sy * w + sx) as usize] };
        }
    }
    let c = [x0 + DEMI * zoom, y0 + DEMI * zoom];
    cadre(t, [c[0], c[1], c[0] + zoom, c[1] + zoom], 1, accent);
    let ep = (2.0 * echelle).round() as i32;
    cadre(t, [x0 - ep, y0 - ep, x0 + taille + ep, y0 + taille + ep], ep, blanc);
    let police = 14.0 * echelle;
    etiquette(t, x0 as f32, (y0 + taille) as f32 + 8.0 * echelle, &format!("{mx}, {my}"), police);
}

/// Redessine les fenêtres touchées par un changement de souris ou de zone.
fn rafraichir(etat: &mut Etat, avant_souris: [i32; 2], avant_zone: Option<[i32; 4]>) {
    let zone = rectangle(etat);
    let touche = |e: &Ecran, z: Option<[i32; 4]>| {
        z.is_some_and(|[x0, y0, x1, y1]| {
            x0 < e.x + e.w as i32 && x1 > e.x && y0 < e.y + e.h as i32 && y1 > e.y
        })
    };
    for i in 0..etat.fenetres.len() {
        let e = etat.fenetres[i].ecran;
        if dedans(&e, etat.souris) || dedans(&e, avant_souris) || touche(&e, zone) || touche(&e, avant_zone) {
            dessiner(etat, i);
        }
    }
}

/// Termine : cache les fenêtres, garde l'issue, réveille la fenêtre principale.
fn conclure(etat: &mut Etat, issue: Issue, ecran: Option<Ecran>) {
    if !etat.ouvert {
        return;
    }
    etat.ouvert = false;
    unsafe { ReleaseCapture() };
    for f in &etat.fenetres {
        unsafe {
            for id in 1..=TOUCHES.len() as i32 {
                UnregisterHotKey(f.calque.hwnd, id);
            }
            ShowWindow(f.calque.hwnd, 0); // SW_HIDE
        }
    }
    etat.issue = Some((ecran, issue));
    if let Some(ctx) = &etat.ctx {
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

/// Entrée / Espace : tout l'écran sous la souris.
fn tout_l_ecran(etat: &mut Etat) {
    let Some(f) = etat.fenetres.iter().find(|f| dedans(&f.ecran, etat.souris)).or(etat.fenetres.first()) else {
        return;
    };
    let (e, image) = (f.ecran, f.image.clone());
    conclure(etat, Issue::Validee(image, None), Some(e));
}

/// Fin du glisser : la zone (≥ 3 px), découpée dans les écrans qu'elle couvre.
fn valider_zone(etat: &mut Etat) {
    let Some([x0, y0, x1, y1]) = rectangle(etat) else { return };
    etat.debut = None;
    etat.fin = None;
    if x1 - x0 < 3 || y1 - y0 < 3 {
        rafraichir(etat, etat.souris, Some([x0, y0, x1, y1]));
        return;
    }
    let images: Vec<(Ecran, RgbaImage)> = etat.fenetres.iter().map(|f| (f.ecran, f.image.clone())).collect();
    let (tout, assemblee) = capture::assembler(&images);
    let (zx, zy, zl, zh) = ((x0 - tout.x) as u32, (y0 - tout.y) as u32, (x1 - x0) as u32, (y1 - y0) as u32);
    let ecrans: Vec<Ecran> = images.iter().map(|(e, _)| *e).collect();
    let Some((ecran, zone)) = capture::zone_sur_ecran(&tout, &ecrans, [zx, zy, zl, zh]) else {
        return;
    };
    // Une image peut chevaucher deux écrans ; une vidéo filme un seul écran.
    let image = if etat.pour_video {
        let f = etat.fenetres.iter().find(|f| meme_place(&f.ecran, &ecran));
        f.map(|f| image::imageops::crop_imm(&f.image, zone[0], zone[1], zone[2], zone[3]).to_image())
    } else {
        Some(image::imageops::crop_imm(&assemblee, zx, zy, zl, zh).to_image())
    };
    if let Some(image) = image {
        conclure(etat, Issue::Validee(image, Some(zone)), Some(ecran));
    }
}

unsafe extern "system" fn procedure(h: isize, m: u32, w: usize, l: isize) -> isize {
    const WM_SETCURSOR: u32 = 0x0020;
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_HOTKEY: u32 = 0x0312;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONDOWN: u32 = 0x0201;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONUP: u32 = 0x0205;
    const IDC_CROSS: usize = 32515;

    if m == WM_SETCURSOR {
        const IDC_HAND: usize = 32649;
        let main = ETAT.with(|e| e.try_borrow().is_ok_and(|e| e.ouvert && bouton_sous(&e, e.souris).is_some()));
        SetCursor(LoadCursorW(0, if main { IDC_HAND } else { IDC_CROSS }));
        return 1;
    }
    // Un message envoyé pendant qu'on traite le précédent (ShowWindow,
    // SetCapture…) : rien à faire de plus que Windows.
    let traite = ETAT.with(|etat| {
        let Ok(mut etat) = etat.try_borrow_mut() else { return false };
        let etat = &mut *etat;
        if !etat.ouvert {
            return false;
        }
        let Some(origine) = etat.fenetres.iter().find(|f| f.calque.hwnd == h).map(|f| [f.ecran.x, f.ecran.y]) else {
            return false;
        };
        // Coordonnées de la souris dans la fenêtre → pixels du bureau.
        let point = [origine[0] + (l & 0xffff) as i16 as i32, origine[1] + ((l >> 16) & 0xffff) as i16 as i32];
        let touche = |vk: u32| match vk {
            VK_ESCAPE => Some(false),
            VK_RETURN | VK_SPACE => Some(true),
            _ => None,
        };
        match m {
            WM_MOUSEMOVE => {
                let (avant, zone) = (etat.souris, rectangle(etat));
                etat.souris = point;
                if etat.debut.is_some() {
                    etat.fin = Some(point);
                }
                rafraichir(etat, avant, zone);
            }
            WM_LBUTTONDOWN => {
                match bouton_sous(etat, point) {
                    Some(true) => return { tout_l_ecran(etat); true },
                    Some(false) => return { conclure(etat, Issue::Annulee, None); true },
                    None => {}
                }
                SetCapture(h);
                etat.debut = Some(point);
                etat.fin = Some(point);
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                etat.fin = Some(point);
                valider_zone(etat);
            }
            WM_RBUTTONUP => conclure(etat, Issue::Annulee, None),
            WM_KEYDOWN | WM_HOTKEY => {
                let vk = if m == WM_HOTKEY { ((l >> 16) & 0xffff) as u32 } else { w as u32 };
                match touche(vk) {
                    Some(false) => conclure(etat, Issue::Annulee, None),
                    Some(true) if etat.debut.is_none() => tout_l_ecran(etat),
                    _ => {}
                }
            }
            _ => return false,
        }
        true
    });
    if traite {
        0
    } else {
        DefWindowProcW(h, m, w, l)
    }
}
