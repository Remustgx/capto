//! Bannière de mise à jour, en haut de la grande fenêtre.

use super::*;
use crate::maj::{self, Derniere, Progres};

/// Délai entre deux vérifications de mise à jour quand Capto reste ouvert.
const INTERVALLE_MAJ: Duration = Duration::from_secs(6 * 3600);

pub(super) enum EtatMaj {
    Rien,
    /// Vérification en cours ; `true` si demandée depuis les réglages
    /// (on dit alors aussi « à jour » ou l'erreur).
    Verification(Receiver<Result<Derniere, String>>, bool),
    Disponible(Derniere),
    Installation {
        rx: Receiver<Progres>,
        texte: String,
        part: Option<f32>,
    },
    /// Installée : redémarre dès que rien n'est en cours (vidéo, éditeur…).
    Installee(PathBuf),
    /// Message affiché (réussite ou échec), jusqu'à ce qu'on le ferme.
    Message(String),
}

impl EtatMaj {
    /// Au démarrage : message du Capto qu'on vient de mettre à jour, sinon
    /// vérification de la dernière version en arrière-plan.
    pub(super) fn demarrer(ctx: &egui::Context) -> Self {
        if let Some(m) = maj::message_reussite() {
            return EtatMaj::Message(m);
        }
        Self::verifier(ctx, false)
    }

    /// Cherche la dernière version en arrière-plan.
    pub(super) fn verifier(ctx: &egui::Context, demandee: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(maj::verifier());
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
        EtatMaj::Verification(rx, demandee)
    }
}

impl App {
    /// Reçoit le résultat de la vérification et la progression de l'installation.
    pub(super) fn suivre_maj(&mut self, ctx: &egui::Context) {
        // Capto reste ouvert des jours dans la barre : on revérifie de temps en temps.
        if matches!(self.maj, EtatMaj::Rien) {
            let ecoule = self.derniere_verif_maj.elapsed();
            if ecoule >= INTERVALLE_MAJ {
                self.derniere_verif_maj = Instant::now();
                self.maj = EtatMaj::verifier(ctx, false);
            } else {
                // Réveille l'interface à l'heure, même si rien d'autre ne bouge.
                ctx.request_repaint_after(INTERVALLE_MAJ - ecoule);
            }
        }
        match &mut self.maj {
            EtatMaj::Verification(rx, demandee) => match rx.try_recv() {
                Ok(Ok(d)) if maj::plus_recente(maj::VERSION, &d.version) => {
                    self.statut = tf!("Nouvelle version de Capto : {}", "New Capto version: {}", d.version);
                    self.maj = EtatMaj::Disponible(d);
                }
                Ok(Ok(_)) if *demandee => {
                    self.maj = EtatMaj::Message(tf!(
                        "Capto est à jour (version {}).",
                        "Capto is up to date (version {}).",
                        maj::VERSION
                    ))
                }
                Ok(Err(e)) if *demandee => self.maj = EtatMaj::Message(maj::aide(&e)),
                // Au démarrage, pas de connexion… : silence, on réessaiera au prochain.
                Ok(_) | Err(TryRecvError::Disconnected) => self.maj = EtatMaj::Rien,
                Err(TryRecvError::Empty) => {}
            },
            EtatMaj::Installation { rx, texte, part } => {
                let mut fin = None;
                for p in rx.try_iter() {
                    match p {
                        Progres::Etape { texte: t, part: f } => {
                            *texte = t;
                            *part = f;
                        }
                        Progres::Fin(r) => fin = Some(r),
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(250));
                match fin {
                    Some(Ok(exe)) => self.maj = EtatMaj::Installee(exe),
                    Some(Err(e)) => self.maj = EtatMaj::Message(maj::aide(&e)),
                    None => {}
                }
            }
            EtatMaj::Installee(exe) => {
                let occupe = self.enregistrement.is_some()
                    || self.editeur.is_some()
                    || self.montage.is_some()
                    || self.export_gif.is_some()
                    || self.fusion.is_some()
                    || !matches!(self.etape, Etape::Repos);
                if occupe {
                    ctx.request_repaint_after(Duration::from_secs(1));
                } else {
                    self.maj = match maj::relancer(exe) {
                        Ok(()) => {
                            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
                            EtatMaj::Rien
                        }
                        Err(e) => EtatMaj::Message(maj::aide(&e)),
                    };
                }
            }
            _ => {}
        }
    }

    /// Après un plantage (envoi automatique décoché) : proposer d'envoyer le rapport.
    fn dessiner_plantage(&mut self, ctx: &egui::Context) {
        let Some(rapport) = &self.plantage else { return };
        let mut fini = false;
        let mut envoye = false;
        egui::TopBottomPanel::top("plantage")
            .frame(egui::Frame::none().fill(theme::PANNEAU).inner_margin(egui::Margin::symmetric(16.0, 8.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!(
                            "Capto a planté la dernière fois. Envoyer le rapport aide à corriger le problème.",
                            "Capto crashed last time. Sending the report helps fix the problem.",
                        ))
                        .color(theme::TEXTE),
                    )
                    .on_hover_text(rapport.as_str());
                    if theme::bouton(ui, Icone::Valider, Some(t!("Envoyer", "Send")), Genre::Principal)
                        .on_hover_text(t!("Envoie le rapport aux développeurs", "Sends the report to the developers"))
                        .clicked()
                    {
                        // Le fil efface le rapport une fois reçu (sinon, il revient).
                        crate::plantage::envoyer_en_arriere_plan(rapport.clone());
                        envoye = true;
                    }
                    if theme::bouton(ui, Icone::Fermer, Some(t!("Ignorer", "Dismiss")), Genre::Normal).clicked() {
                        fini = true;
                    }
                });
            });
        if fini {
            crate::plantage::effacer();
        }
        if fini || envoye {
            self.plantage = None;
        }
    }

    /// La bannière (à appeler avant les autres panneaux du haut).
    pub(super) fn dessiner_maj(&mut self, ctx: &egui::Context) {
        self.dessiner_plantage(ctx);
        if matches!(self.maj, EtatMaj::Rien | EtatMaj::Verification(..)) {
            return;
        }
        let mut installer = false;
        let mut fermer = false;
        egui::TopBottomPanel::top("maj")
            .frame(
                egui::Frame::none()
                    .fill(theme::PANNEAU)
                    .inner_margin(egui::Margin::symmetric(16.0, 8.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| match &self.maj {
                    EtatMaj::Disponible(d) => {
                        ui.label(
                            RichText::new(tf!(
                                "Nouvelle version de Capto : {} (tu as {})",
                                "New Capto version: {} (you have {})",
                                d.version,
                                maj::VERSION
                            ))
                            .color(theme::TEXTE),
                        );
                        if theme::bouton(ui, Icone::Enregistrer, Some(t!("Installer", "Install")), Genre::Principal)
                            .on_hover_text(t!("Télécharge, installe et redémarre Capto", "Downloads, installs and restarts Capto"))
                            .clicked()
                        {
                            installer = true;
                        }
                        if theme::bouton(ui, Icone::Annuler, Some(t!("Plus tard", "Later")), Genre::Normal).clicked() {
                            fermer = true;
                        }
                    }
                    EtatMaj::Installation { texte, part, .. } => {
                        ui.label(RichText::new(texte).color(theme::TEXTE));
                        if let Some(p) = part {
                            ui.add(egui::ProgressBar::new(*p).desired_width(220.0));
                        } else {
                            ui.spinner();
                        }
                    }
                    EtatMaj::Installee(_) => {
                        ui.label(
                            RichText::new(t!(
                                "Mise à jour installée : Capto redémarrera quand l'éditeur ou la vidéo en cours sera fini.",
                                "Update installed: Capto will restart once the open editor or current video is done."
                            ))
                            .color(theme::TEXTE),
                        );
                    }
                    EtatMaj::Message(m) => {
                        ui.add(egui::Label::new(RichText::new(m).color(theme::TEXTE)).wrap());
                        if theme::bouton(ui, Icone::Fermer, None, Genre::Normal)
                            .on_hover_text(t!("Fermer", "Close"))
                            .clicked()
                        {
                            fermer = true;
                        }
                    }
                    EtatMaj::Rien | EtatMaj::Verification(..) => {}
                });
            });
        if fermer {
            self.maj = EtatMaj::Rien;
        }
        if installer {
            if let EtatMaj::Disponible(d) = &self.maj {
                let d = d.clone();
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let r = maj::installer(&d, &tx);
                    let _ = tx.send(Progres::Fin(r));
                });
                self.maj = EtatMaj::Installation {
                    rx,
                    texte: t!("Préparation…", "Preparing…").to_string(),
                    part: None,
                };
            }
        }
    }
}
