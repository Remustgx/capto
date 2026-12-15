//! Windows : la fenêtre des effets vidéo (clics, halo, projecteur…).
//!
//! Une fenêtre Win32 « layered » mise à jour par `UpdateLayeredWindow`, à
//! partir d'une image dessinée sur le CPU. Une fenêtre egui (OpenGL) ne
//! convient pas : pour laisser passer les clics, elle doit être layered, et
//! Windows ne compose alors plus son alpha (écran noir ou blanc, voir
//! A_FAIRE.md). Créée et mise à jour sur le fil principal : la boucle de
//! winit distribue ses messages.

use std::cell::RefCell;

/// Une image en pixels BGRA prémultipliés (le format d'`UpdateLayeredWindow`).
pub struct Toile {
    pub w: i32,
    pub h: i32,
    pub(crate) px: Vec<u32>,
}

/// Couleur prémultipliée [r, g, b, a] (comme `egui::Color32`).
pub type Couleur = [u8; 4];

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

impl Toile {
    pub(crate) fn new(w: i32, h: i32) -> Self {
        Self { w, h, px: vec![0; (w.max(0) * h.max(0)) as usize] }
    }

    pub fn effacer(&mut self) {
        self.px.fill(0);
    }

    /// Pose `c` avec la couverture `cov` (0..1) sur le pixel (x, y).
    pub(crate) fn poser(&mut self, x: i32, y: i32, c: Couleur, cov: f32) {
        if cov <= 0.0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) as usize;
        let d = self.px[i];
        let sa = c[3] as f32 * cov;
        let reste = 1.0 - sa / 255.0;
        let canal = |s: u8, decalage: u32| {
            let dst = ((d >> decalage) & 0xff) as f32;
            ((s as f32 * cov + dst * reste).round().min(255.0) as u32) << decalage
        };
        self.px[i] = canal(c[3], 24) | canal(c[0], 16) | canal(c[1], 8) | canal(c[2], 0);
    }

    /// Remplit la boîte (x0, y0, x1, y1) avec la couverture donnée par `cov`
    /// au centre de chaque pixel.
    fn remplir(&mut self, boite: (f32, f32, f32, f32), c: Couleur, cov: impl Fn(f32, f32) -> f32) {
        let (x0, y0) = ((boite.0.floor() as i32).max(0), (boite.1.floor() as i32).max(0));
        let (x1, y1) = ((boite.2.ceil() as i32).min(self.w), (boite.3.ceil() as i32).min(self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let k = cov(x as f32 + 0.5, y as f32 + 0.5);
                self.poser(x, y, c, clamp01(k));
            }
        }
    }

    pub fn disque(&mut self, cx: f32, cy: f32, r: f32, c: Couleur) {
        let b = r + 1.0;
        self.remplir((cx - b, cy - b, cx + b, cy + b), c, |x, y| r - (x - cx).hypot(y - cy) + 0.5);
    }

    pub fn anneau(&mut self, cx: f32, cy: f32, r: f32, epaisseur: f32, c: Couleur) {
        let b = r + epaisseur / 2.0 + 1.0;
        self.remplir((cx - b, cy - b, cx + b, cy + b), c, |x, y| {
            epaisseur / 2.0 - ((x - cx).hypot(y - cy) - r).abs() + 0.5
        });
    }

    /// Tout l'écran assombri de `c`, sauf un disque de rayon `r` autour de (cx, cy).
    pub fn projecteur(&mut self, cx: f32, cy: f32, r: f32, c: Couleur) {
        let (w, h) = (self.w as f32, self.h as f32);
        self.remplir((0.0, 0.0, w, h), c, |x, y| (x - cx).hypot(y - cy) - r + 0.5);
    }

    pub fn triangle(&mut self, p: [(f32, f32); 3], c: Couleur) {
        // Distance signée à chaque côté (positive dedans), quel que soit le sens.
        let aire = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        let sens = if aire < 0.0 { -1.0 } else { 1.0 };
        let cote = |a: (f32, f32), b: (f32, f32), x: f32, y: f32| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            sens * (dx * (y - a.1) - dy * (x - a.0)) / dx.hypot(dy).max(1e-6)
        };
        let xs = p.map(|q| q.0);
        let ys = p.map(|q| q.1);
        let boite = (
            xs.iter().cloned().fold(f32::MAX, f32::min) - 1.0,
            ys.iter().cloned().fold(f32::MAX, f32::min) - 1.0,
            xs.iter().cloned().fold(f32::MIN, f32::max) + 1.0,
            ys.iter().cloned().fold(f32::MIN, f32::max) + 1.0,
        );
        self.remplir(boite, c, |x, y| {
            cote(p[0], p[1], x, y).min(cote(p[1], p[2], x, y)).min(cote(p[2], p[0], x, y)) + 0.5
        });
    }

    /// Rectangle (x0, y0, x1, y1) aux coins arrondis de rayon `r`.
    pub fn rectangle(&mut self, b: (f32, f32, f32, f32), r: f32, c: Couleur) {
        let (cx, cy) = ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0);
        let (hx, hy) = ((b.2 - b.0) / 2.0 - r, (b.3 - b.1) / 2.0 - r);
        self.remplir(b, c, |x, y| {
            let (qx, qy) = ((x - cx).abs() - hx, (y - cy).abs() - hy);
            let dehors = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0);
            r - dehors + 0.5
        });
    }

    /// Largeur et hauteur de `texte` en pixels, à la taille `px`.
    pub fn mesurer(texte: &str, px: f32) -> (f32, f32) {
        use ab_glyph::{Font, ScaleFont};
        let Some(f) = fonte() else { return (0.0, 0.0) };
        let f = f.as_scaled(px);
        (texte.chars().map(|ch| f.h_advance(f.glyph_id(ch))).sum(), f.height())
    }

    /// Écrit `texte` à partir du coin haut gauche (x, y).
    pub fn texte(&mut self, x: f32, y: f32, texte: &str, px: f32, c: Couleur) {
        use ab_glyph::{point, Font, ScaleFont};
        let Some(f) = fonte() else { return };
        let echelle = f.as_scaled(px);
        let mut stylo = x;
        for ch in texte.chars() {
            let g = echelle.scaled_glyph(ch);
            let avance = echelle.h_advance(g.id);
            let g = ab_glyph::Glyph { position: point(stylo, y + echelle.ascent()), ..g };
            if let Some(o) = f.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, cov| self.poser(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, c, cov));
            }
            stylo += avance;
        }
    }
}

/// La police des touches affichées : Segoe UI, toujours présente sous Windows.
fn fonte() -> Option<&'static ab_glyph::FontVec> {
    static FONTE: std::sync::OnceLock<Option<ab_glyph::FontVec>> = std::sync::OnceLock::new();
    FONTE
        .get_or_init(|| {
            let dossier = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
            let octets = std::fs::read(format!("{dossier}\\Fonts\\segoeui.ttf")).ok()?;
            ab_glyph::FontVec::try_from_vec(octets).ok()
        })
        .as_ref()
}

// ───────────────────────── Win32 ─────────────────────────

#[repr(C)]
struct ClasseFenetre {
    taille: u32,
    style: u32,
    procedure: Procedure,
    extra_classe: i32,
    extra_fenetre: i32,
    instance: isize,
    icone: isize,
    curseur: isize,
    fond: isize,
    menu: *const u16,
    nom: *const u16,
    petite_icone: isize,
}

#[repr(C)]
struct EnteteBitmap {
    taille: u32,
    largeur: i32,
    hauteur: i32,
    plans: u16,
    bits: u16,
    compression: u32,
    taille_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    couleurs: u32,
    importantes: u32,
}

#[repr(C)]
struct Fusion {
    operation: u8,
    drapeaux: u8,
    alpha: u8,
    format: u8,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(c: *const ClasseFenetre) -> u16;
    fn CreateWindowExW(
        ex: u32, classe: *const u16, titre: *const u16, style: u32,
        x: i32, y: i32, l: i32, h: i32, parent: isize, menu: isize, instance: isize, param: isize,
    ) -> isize;
    fn DestroyWindow(h: isize) -> i32;
    pub(crate) fn DefWindowProcW(h: isize, m: u32, w: usize, l: isize) -> isize;
    pub(crate) fn ShowWindow(h: isize, commande: i32) -> i32;
    fn GetDC(h: isize) -> isize;
    fn ReleaseDC(h: isize, dc: isize) -> i32;
    fn UpdateLayeredWindow(
        h: isize, dc_ecran: isize, pos: *const [i32; 2], taille: *const [i32; 2],
        dc: isize, origine: *const [i32; 2], cle: u32, fusion: *const Fusion, drapeaux: u32,
    ) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn DeleteDC(dc: isize) -> i32;
    fn CreateDIBSection(dc: isize, info: *const EnteteBitmap, usage: u32, bits: *mut *mut u32, section: isize, decalage: u32) -> isize;
    fn SelectObject(dc: isize, objet: isize) -> isize;
    fn DeleteObject(objet: isize) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(nom: *const u16) -> isize;
}

fn large(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Procédure de fenêtre Win32.
pub(crate) type Procedure = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

/// Une fenêtre layered et son image (aussi utilisée par `selecteur`).
pub(crate) struct Calque {
    pub(crate) hwnd: isize,
    dc: isize,
    bitmap: isize,
    ancien: isize,
    bits: *mut u32,
    pos: [i32; 2],
    pub(crate) toile: Toile,
}

impl Calque {
    fn creer(nom: &str, x: i32, y: i32, w: i32, h: i32) -> Option<Self> {
        // layered + transparent : la souris traverse ; tool window : pas dans
        // la barre des tâches ; noactivate : ne vole pas le clavier.
        const EX: u32 = 0x0008_0000 | 0x0000_0020 | 0x0000_0008 | 0x0000_0080 | 0x0800_0000;
        let c = Self::creer_avec("CaptoEffets", DefWindowProcW, EX, &format!("Capto – {nom}"), x, y, w, h)?;
        unsafe { ShowWindow(c.hwnd, 4) }; // SW_SHOWNOACTIVATE
        Some(c)
    }

    /// Crée la fenêtre (cachée) de la classe `classe`, menée par `procedure`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn creer_avec(
        classe: &str,
        procedure: Procedure,
        ex: u32,
        titre: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) -> Option<Self> {
        const WS_POPUP: u32 = 0x8000_0000;
        let classe = large(classe);
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            // Échoue sans dommage si la classe existe déjà (deuxième enregistrement).
            RegisterClassExW(&ClasseFenetre {
                taille: std::mem::size_of::<ClasseFenetre>() as u32,
                style: 0,
                procedure,
                extra_classe: 0,
                extra_fenetre: 0,
                instance,
                icone: 0,
                curseur: 0,
                fond: 0,
                menu: std::ptr::null(),
                nom: classe.as_ptr(),
                petite_icone: 0,
            });
            let titre = large(titre);
            let hwnd = CreateWindowExW(ex, classe.as_ptr(), titre.as_ptr(), WS_POPUP, x, y, w, h, 0, 0, instance, 0);
            if hwnd == 0 {
                return None;
            }
            let info = EnteteBitmap {
                taille: std::mem::size_of::<EnteteBitmap>() as u32,
                largeur: w,
                hauteur: -h, // de haut en bas, comme la toile
                plans: 1,
                bits: 32,
                compression: 0,
                taille_image: 0,
                x_ppm: 0,
                y_ppm: 0,
                couleurs: 0,
                importantes: 0,
            };
            let dc = CreateCompatibleDC(0);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
            if dc == 0 || bitmap == 0 || bits.is_null() {
                if bitmap != 0 {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                DestroyWindow(hwnd);
                return None;
            }
            let ancien = SelectObject(dc, bitmap);
            Some(Self { hwnd, dc, bitmap, ancien, bits, pos: [x, y], toile: Toile::new(w, h) })
        }
    }

    /// Envoie la toile à l'écran (même si la fenêtre est cachée : Windows
    /// la garde, elle apparaît déjà dessinée).
    pub(crate) fn afficher(&self) {
        self.envoyer(&self.pos);
    }

    /// Comme `afficher`, mais la fenêtre reste où elle est (déplacée à la souris).
    pub(crate) fn afficher_sur_place(&self) {
        self.envoyer(std::ptr::null());
    }

    /// Pose la fenêtre en (x, y), pixels réels.
    pub(crate) fn placer(&mut self, x: i32, y: i32) {
        self.pos = [x, y];
        self.afficher();
    }

    fn envoyer(&self, pos: *const [i32; 2]) {
        let t = &self.toile;
        let fusion = Fusion { operation: 0, drapeaux: 0, alpha: 255, format: 1 }; // AC_SRC_ALPHA
        unsafe {
            std::ptr::copy_nonoverlapping(t.px.as_ptr(), self.bits, t.px.len());
            let ecran = GetDC(0);
            UpdateLayeredWindow(self.hwnd, ecran, pos, &[t.w, t.h], self.dc, &[0, 0], 0, &fusion, 2); // ULW_ALPHA
            ReleaseDC(0, ecran);
        }
    }
}

impl Drop for Calque {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.ancien);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
            DestroyWindow(self.hwnd);
        }
    }
}

thread_local! {
    /// Une fenêtre par usage (effets, décompte, flash), créée à la demande.
    static CALQUES: RefCell<std::collections::HashMap<&'static str, Calque>> = RefCell::default();
}

#[link(name = "user32")]
extern "system" {
    fn GetSystemMetrics(indice: i32) -> i32;
}

/// L'écran visé, en pixels réels : (x, y, largeur, hauteur, pixels par point).
/// Celui qu'on filme ou capture, sinon l'écran principal à l'échelle `f`.
pub fn zone(f: f32) -> (i32, i32, i32, i32, f32) {
    crate::capture::ecran().map_or_else(
        || unsafe { (0, 0, GetSystemMetrics(0), GetSystemMetrics(1), f) },
        |e| (e.x, e.y, e.w as i32, e.h as i32, e.f),
    )
}

/// Dessine une image dans la fenêtre `nom`, posée sur (x, y, w, h) en pixels réels.
pub fn dessiner(nom: &'static str, (x, y, w, h): (i32, i32, i32, i32), dessin: impl FnOnce(&mut Toile)) {
    CALQUES.with_borrow_mut(|calques| {
        if calques.get(nom).is_some_and(|c| c.pos != [x, y] || c.toile.w != w || c.toile.h != h) {
            calques.remove(nom); // l'écran visé a changé
        }
        if !calques.contains_key(nom) {
            let Some(c) = Calque::creer(nom, x, y, w, h) else { return };
            calques.insert(nom, c);
        }
        let Some(c) = calques.get_mut(nom) else { return };
        c.toile.effacer();
        dessin(&mut c.toile);
        c.afficher();
    });
}

/// Retire la fenêtre `nom` (rien si elle n'existe pas).
pub fn fermer(nom: &'static str) {
    CALQUES.with_borrow_mut(|c| c.remove(nom));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disque_plein_au_centre_vide_dehors() {
        let mut t = Toile::new(20, 20);
        t.disque(10.0, 10.0, 5.0, [255, 0, 0, 255]);
        assert_eq!(t.px[10 * 20 + 10], 0xffff_0000);
        assert_eq!(t.px[0], 0);
    }

    #[test]
    fn melange_premultiplie() {
        let mut t = Toile::new(1, 1);
        t.poser(0, 0, [0, 0, 255, 255], 1.0);
        t.poser(0, 0, [128, 0, 0, 128], 1.0); // rouge à 50 % par-dessus du bleu
        assert_eq!(t.px[0], 0xff80_007f);
    }

    #[test]
    fn projecteur_troue_autour_du_curseur() {
        let mut t = Toile::new(100, 10);
        t.projecteur(5.0, 5.0, 20.0, [0, 0, 0, 140]);
        assert_eq!(t.px[5 * 100 + 5], 0);
        assert_eq!(t.px[5 * 100 + 90] >> 24, 140);
    }
}
