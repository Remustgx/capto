//! Enregistrement vidéo, bulle webcam, liste des vidéos et export GIF.

use super::*;

impl App {
    // ───────────────────────── Vidéo ─────────────────────────

    pub(super) fn demarrer_video(&mut self, ctx: &egui::Context, zone: video::Zone) {
        // Taille de la vidéo (en pixels) : la zone, sinon l'écran.
        let ppp = ctx.pixels_per_point();
        let (largeur, hauteur) = match zone {
            Some([_, _, w, h]) => (w, h),
            // Windows : l'écran filmé, qui n'est pas forcément celui du widget.
            None => match capture::ecran().filter(|_| cfg!(windows)) {
                Some(e) => (e.w, e.h),
                None => ctx
                    .input(|i| i.viewport().monitor_size)
                    .map_or((1920, 1080), |m| ((m.x * ppp) as u32, (m.y * ppp) as u32)),
            },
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
        if self.webcam.actif {
            if self.bulle.is_none() {
                self.ouvrir_bulle(ctx);
            }
            if let (Some(b), Some([x, y, _, h])) = (self.bulle.as_mut(), zone) {
                // Windows : fenêtre native, placée en pixels réels.
                #[cfg(windows)]
                if let Some(e) = capture::ecran() {
                    let cote = b.taille() as i32;
                    b.placer_px(e.x + x as i32 + 24, e.y + (y + h) as i32 - cote - 24);
                }
                let cote = b.taille() as f32;
                // Windows : la zone part du coin de l'écran filmé.
                let (ox, oy) = capture::ecran()
                    .filter(|_| cfg!(windows))
                    .map_or((0, 0), |e| (e.x, e.y));
                // Nouvelle fenêtre : sous Windows, egui convertit sa position
                // avec l'échelle de l'écran principal (voir capture::fenetre_sur).
                let ech = if cfg!(windows) {
                    capture::echelle_principale() * ctx.zoom_factor()
                } else {
                    ppp
                };
                b.placer(
                    (ox + x as i32) as f32 / ech + 24.0,
                    (oy + (y + h) as i32) as f32 / ech - cote / ech - 24.0,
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
        self.statut = t!("Enregistrement vidéo…", "Recording video…").to_string();
    }

    pub(super) fn ouvrir_bulle(&mut self, ctx: &egui::Context) {
        match webcam::Bulle::ouvrir(
            &self.webcam.appareil,
            self.webcam.taille,
            self.webcam.miroir,
            ctx,
        ) {
            Ok(b) => self.bulle = Some(b),
            Err(e) => self.statut = tf!("Webcam : {e}", "Webcam: {e}"),
        }
    }

    /// Affiche la bulle webcam, et la ferme si la caméra ne répond pas.
    pub(super) fn afficher_bulle(&mut self, ctx: &egui::Context) {
        let Some(b) = self.bulle.as_mut() else { return };
        if let Some(e) = b.erreur() {
            self.statut = tf!("Webcam : {e}", "Webcam: {e}");
            self.message_systeme = Some(tf!("Webcam : {e}", "Webcam: {e}"));
            self.bulle = None;
            self.apercu_webcam = false;
            return;
        }
        b.afficher(ctx, theme::accent());
    }

    pub(super) fn suivre_enregistrement(&mut self, ctx: &egui::Context) {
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
                self.statut = tf!(
                    "Vidéo enregistrée : {}",
                    "Video saved: {}",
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

    pub(super) fn ajouter_video(&mut self, ctx: &egui::Context, chemin: PathBuf) {
        let vignette = video::vignette(&chemin).map(|img| texture_de(ctx, &img, "vignette-video"));
        self.videos.push(Video {
            nom: video::nom(&chemin),
            chemin,
            vignette,
        });
        self.video_courante = Some(self.videos.len() - 1);
    }

    pub(super) fn recevoir_vignettes_videos(&mut self, ctx: &egui::Context) {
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

    pub(super) fn lancer_export_gif(&mut self, ctx: &egui::Context, index: usize) {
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
        self.statut = t!("Export GIF en cours…", "Exporting GIF…").to_string();
    }

    pub(super) fn suivre_export_gif(&mut self) {
        let Some((_, rx)) = &self.export_gif else {
            return;
        };
        let Ok(resultat) = rx.try_recv() else { return };
        self.export_gif = None;
        self.statut = match resultat {
            Ok(gif) => tf!(
                "GIF prêt : {}",
                "GIF ready: {}",
                gif.file_name().unwrap_or_default().to_string_lossy()
            ),
            Err(e) => e,
        };
    }

    /// La vidéo `index`, puis celles cochées, dans un nouveau fichier.
    pub(super) fn lancer_fusion(&mut self, ctx: &egui::Context, index: usize) {
        let Some(v) = self.videos.get(index) else { return };
        let mut videos = vec![v.chemin.clone()];
        videos.append(&mut self.a_fusionner);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::montage::fusionner(&videos));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        self.fusion = Some(rx);
        self.statut = t!("Fusion en cours…", "Merging…").to_string();
    }

    pub(super) fn suivre_fusion(&mut self, ctx: &egui::Context) {
        let Some(Ok(resultat)) = self.fusion.as_ref().map(|rx| rx.try_recv()) else { return };
        self.fusion = None;
        match resultat {
            Ok(chemin) => {
                self.statut = tf!(
                    "Vidéos fusionnées : {}",
                    "Videos merged: {}",
                    chemin.file_name().unwrap_or_default().to_string_lossy()
                );
                self.ajouter_video(ctx, chemin);
            }
            Err(e) => self.statut = e,
        }
    }

    pub(super) fn supprimer_video(&mut self, index: usize) {
        let Some(v) = self.videos.get(index) else {
            return;
        };
        if let Err(e) = trash::delete(&v.chemin) {
            self.statut = tf!("Impossible de mettre à la corbeille : {e}", "Cannot move to trash: {e}");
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
        self.statut = t!("Vidéo mise à la corbeille", "Video moved to trash").to_string();
    }
}
