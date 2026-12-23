//! Historique des captures (images en mémoire ou relues du disque, vignettes,

//! suppression) et ses sorties (copier, enregistrer, glisser).

use super::*;
impl App {
    // ───────────────────────── Historique ─────────────────────────

    /// L'image complète d'une entrée (lue sur le disque si besoin).
    pub(super) fn image(&mut self, index: usize) -> Option<&RgbaImage> {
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
                        self.statut = tf!("Impossible de lire l'image : {e}", "Cannot read the image: {e}");
                        return None;
                    }
                }
            }
        }
        self.historique[index].image.as_ref()
    }

    pub(super) fn preparer_apercu(&mut self, ctx: &egui::Context, index: usize) {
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

    /// Libère l'image complète et l'aperçu des entrées qu'on ne regarde plus
    /// (Capto tourne toute la journée) ; ils seront relus du disque au besoin.
    pub(super) fn liberer_images(&mut self) {
        let garder = [self.courante, self.editeur.as_ref().map(|e| e.index)];
        for (i, c) in self.historique.iter_mut().enumerate() {
            // Sans fichier, ou avec des retouches non enregistrées, l'image
            // n'existe qu'en mémoire : on la garde.
            if c.chemin.is_some() && !c.modifiee && !garder.contains(&Some(i)) {
                c.image = None;
                c.apercu = None;
                // L'image d'origine (pleine taille) : relue de .capto/ au besoin,
                // seulement si elle y est bien (l'écriture a pu échouer).
                if c.chemin.as_deref().is_some_and(projet::existe) {
                    c.projet = None;
                }
            }
        }
    }

    pub(super) fn recevoir_vignettes(&mut self, ctx: &egui::Context) {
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
    pub(super) fn importer_deposes(&mut self, ctx: &egui::Context) {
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
                Err(e) => self.statut = tf!("Image illisible : {e}", "Unreadable image: {e}"),
            }
        }
    }

    pub(super) fn supprimer(&mut self, index: usize) {
        if index >= self.historique.len() {
            return;
        }
        if let Some(chemin) = &self.historique[index].chemin {
            if let Err(e) = trash::delete(chemin) {
                self.statut = tf!("Impossible de mettre à la corbeille : {e}", "Cannot move to trash: {e}");
                return;
            }
            projet::corbeille(chemin);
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
        self.statut = t!("Capture mise à la corbeille", "Screenshot moved to trash").to_string();
    }

    // ───────────────────────── Sorties ─────────────────────────

    /// Glisser une carte vers un dossier, un courriel ou un site web.
    pub(super) fn glisser(&mut self, g: Glisse) {
        let chemin = match g {
            Glisse::Video(i) => self.videos.get(i).map(|v| v.chemin.clone()),
            Glisse::Image(i) => self.historique.get(i).and_then(|c| match (&c.chemin, &c.image) {
                (Some(p), _) if !c.modifiee => Some(p.clone()),
                // Pas encore écrite (ou retouchée) : une copie à jour dans le cache.
                (_, Some(image)) => {
                    let dossier = crate::securite::dossier_cache()?.join("glisser");
                    std::fs::create_dir_all(&dossier).ok()?;
                    let nom: String = c.nom.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).collect();
                    let p = dossier.join(format!("{}.png", if nom.is_empty() { "capture" } else { &nom }));
                    sortie::sauvegarder_sur(image, &p).ok().map(|_| p)
                }
                _ => None,
            }),
        };
        if let Some(chemin) = chemin {
            if let Err(e) = crate::glisser::glisser(&chemin) {
                self.statut = e;
            }
        }
    }

    pub(super) fn copier(&mut self, image: &RgbaImage) -> Result<(), String> {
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

    pub(super) fn copier_entree(&mut self, index: usize) {
        let Some(image) = self.image(index).cloned() else {
            return;
        };
        self.statut = match self.copier(&image) {
            Ok(()) => t!("Copiée dans le presse-papier", "Copied to clipboard").to_string(),
            Err(e) => tf!("Presse-papier : {e}", "Clipboard: {e}"),
        };
    }

    /// Enregistre l'entrée `index` : par-dessus son fichier, ou dans un nouveau.
    pub(super) fn enregistrer(&mut self, index: usize) {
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
                self.statut = tf!("Enregistrée : {nom}", "Saved: {nom}");
                if let Some((base, calques)) = &self.historique[index].projet {
                    if let Err(e) = projet::enregistrer(&p, base, calques) {
                        self.statut = tf!(
                            "Image enregistrée, annotations non gardées : {e}",
                            "Image saved, annotations not kept: {e}"
                        );
                    }
                }
                self.historique[index].chemin = Some(p);
                self.historique[index].modifiee = false;
            }
            Err(e) => self.statut = e,
        }
        self.notifier_editeur();
    }

    /// Montre le dernier message dans l'éditeur ouvert.
    pub(super) fn notifier_editeur(&mut self) {
        let message = self.statut.clone();
        if let Some(ed) = self.editeur.as_mut() {
            ed.notifier(message);
        }
    }

    pub(super) fn enregistrer_sous(&mut self, image: &RgbaImage) {
        let nom = format!(
            "capture_{}.png",
            chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
        );
        let choix = rfd::FileDialog::new()
            .set_title(t!("Enregistrer sous", "Save as"))
            .set_directory(sortie::dossier_captures())
            .set_file_name(nom)
            .add_filter(t!("Image PNG", "PNG image"), &["png"])
            .save_file();
        let Some(mut chemin) = choix else {
            return;
        };
        let est_png = chemin
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"));
        if !est_png {
            // « photo.jpg » → « photo.jpg.png » : la boîte n'a pas demandé la
            // permission d'écraser ce fichier-là.
            chemin.as_mut_os_string().push(".png");
            if chemin.exists() {
                self.statut = tf!("Ce fichier existe déjà : {}", "This file already exists: {}", chemin.display());
                self.notifier_editeur();
                return;
            }
        }
        self.statut = match sortie::sauvegarder_sur(image, &chemin) {
            Ok(()) => tf!("Enregistrée sous {}", "Saved as {}", chemin.display()),
            Err(e) => e,
        };
        self.notifier_editeur();
    }

    /// Remplace l'image d'une entrée (retour de l'éditeur).
    pub(super) fn remplacer_image(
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
        c.modifiee = true;
        if sauver {
            self.enregistrer(index);
        }
    }
}
