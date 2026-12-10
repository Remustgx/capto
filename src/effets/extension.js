// Capto – effets d'enregistrement (extension GNOME Shell, format GNOME 45+).
//
// Dessine pendant les enregistrements vidéo de Capto :
//   - clic gauche : éclat orange (anneau + étincelles)
//   - clic droit  : double onde bleue
//   - clic milieu : éclat vert
//   - halo optionnel qui suit le curseur
//   - roulette    : petites flèches qui s'envolent près du curseur
//   - clavier     : pastille en bas au centre
//   - comète      : traînée lumineuse derrière le curseur
//   - projecteur  : l'écran s'assombrit, sauf un cercle autour du curseur
// Couleur et taille réglables (méthode Configurer).
// Capto pilote l'extension par D-Bus (org.capto.Effets, sur org.gnome.Shell).
// Sans « battement » de Capto pendant 3 s, tout s'arrête tout seul.

import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GObject from 'gi://GObject';
import Shell from 'gi://Shell';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const INTERFACE = `<node>
  <interface name="org.capto.Effets">
    <method name="Version"><arg type="s" direction="out" name="version"/></method>
    <method name="Configurer">
      <arg type="s" direction="in" name="couleur"/>
      <arg type="d" direction="in" name="echelle"/>
      <arg type="b" direction="in" name="comete"/>
      <arg type="b" direction="in" name="projecteur"/>
    </method>
    <method name="Activer">
      <arg type="b" direction="in" name="clics"/>
      <arg type="b" direction="in" name="halo"/>
    </method>
    <method name="Desactiver"/>
    <method name="Battement"/>
    <method name="Touche"><arg type="s" direction="in" name="texte"/></method>
    <method name="Roulette"><arg type="i" direction="in" name="sens"/></method>
  </interface>
</node>`;

const ORANGE = '255,106,61';
const BLEU = '59,130,246';
const VERT = '34,197,94';

// ───────────── Projecteur (petit shader, comme l'assombrissement de GNOME) ─────────────

const PROJECTEUR_DECLARATIONS = `
uniform vec2 centre;
uniform vec2 taille;
uniform float rayon;
`;
const PROJECTEUR_CODE = `
vec2 p = cogl_tex_coord_in[0].xy * taille;
float d = distance(p, centre);
float a = smoothstep(rayon, rayon + 22.0, d) * 0.62;
cogl_color_out = vec4(0.0, 0.0, 0.0, a);
`;

// Créée à la première utilisation : si GNOME change quelque chose, seul le
// projecteur est perdu, pas toute l'extension.
let EffetProjecteur = null;

function classeProjecteur() {
    EffetProjecteur ??= GObject.registerClass(
class CaptoEffetProjecteur extends Shell.GLSLEffect {
    _init(params) {
        super._init(params);
        this._lieuCentre = this.get_uniform_location('centre');
        this._lieuTaille = this.get_uniform_location('taille');
        this._lieuRayon = this.get_uniform_location('rayon');
    }

    vfunc_build_pipeline() {
        // Le type du « crochet » a changé de bibliothèque selon les versions de GNOME.
        const crochets = Shell.SnippetHook ?? Cogl.SnippetHook;
        this.add_glsl_snippet(crochets.FRAGMENT, PROJECTEUR_DECLARATIONS, PROJECTEUR_CODE, true);
    }

    regler(x, y, largeur, hauteur, rayon) {
        this.set_uniform_float(this._lieuCentre, 2, [x, y]);
        this.set_uniform_float(this._lieuTaille, 2, [largeur, hauteur]);
        this.set_uniform_float(this._lieuRayon, 1, [rayon]);
        this.queue_repaint();
    }
});
    return EffetProjecteur;
}

export default class CaptoEffets extends Extension {
    enable() {
        this._actif = false;
        this._minuteur = 0;
        this._delaiTouches = 0;
        this._boutons = 0;
        this._halo = null;
        this._bulle = null;
        this._projecteur = null;
        this._effetProjecteur = null;
        this._couleur = ORANGE;
        this._echelle = 1;
        this._comete = false;
        this._avecProjecteur = false;
        this._dernierePosition = null;
        this._dbus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._dbus.export(Gio.DBus.session, '/org/capto/Effets');
    }

    disable() {
        this.Desactiver();
        if (this._dbus) {
            this._dbus.unexport();
            this._dbus = null;
        }
    }

    // ───────────── Méthodes D-Bus ─────────────

    Version() {
        return '3';
    }

    Configurer(couleur, echelle, comete, projecteur) {
        this._couleur = /^\d{1,3},\d{1,3},\d{1,3}$/.test(couleur) ? couleur : ORANGE;
        this._echelle = Math.min(Math.max(echelle, 0.5), 2);
        this._comete = comete;
        this._avecProjecteur = projecteur;
    }

    // Clic droit : bleu, sauf si la couleur choisie est déjà du bleu.
    _couleurDroite() {
        return this._couleur === '59,130,246' ? ORANGE : BLEU;
    }

    Activer(clics, halo) {
        this.Desactiver();
        this._actif = true;
        this._clics = clics;
        this._dernierBattement = GLib.get_monotonic_time();
        const [, , mods] = global.get_pointer();
        this._boutons = mods & this._masqueBoutons();

        if (this._avecProjecteur) {
            try {
                this._projecteur = new St.Widget({
                    style: 'background-color: black;',
                    reactive: false,
                    x: 0,
                    y: 0,
                    width: global.stage.width,
                    height: global.stage.height,
                });
                this._effetProjecteur = new (classeProjecteur())();
                this._projecteur.add_effect(this._effetProjecteur);
                Main.uiGroup.add_child(this._projecteur);
            } catch (e) {
                console.warn(`Capto : projecteur indisponible (${e})`);
                this._projecteur?.destroy();
                this._projecteur = null;
                this._effetProjecteur = null;
            }
        }

        if (halo) {
            const t = Math.round(48 * this._echelle);
            this._halo = new St.Widget({
                style: `border-radius: ${t / 2}px; border: 2px solid rgba(${this._couleur},0.85);` +
                    ` background-color: rgba(${this._couleur},0.14);`,
                width: t,
                height: t,
                reactive: false,
            });
            Main.uiGroup.add_child(this._halo);
        }
        this._dernierePosition = null;
        this._dernierPointeur = null;
        this._minuteur = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 16, () => this._suivre());
    }

    Desactiver() {
        this._actif = false;
        if (this._minuteur) {
            GLib.source_remove(this._minuteur);
            this._minuteur = 0;
        }
        if (this._delaiTouches) {
            GLib.source_remove(this._delaiTouches);
            this._delaiTouches = 0;
        }
        this._halo?.destroy();
        this._halo = null;
        this._projecteur?.destroy();
        this._projecteur = null;
        this._effetProjecteur = null;
        this._bulle?.destroy();
        this._bulle = null;
    }

    Battement() {
        this._dernierBattement = GLib.get_monotonic_time();
    }

    Touche(texte) {
        if (!this._actif)
            return;
        const moniteur = this._moniteur();
        if (!this._bulle) {
            this._bulle = new St.Label({
                style: `font-size: ${Math.round(26 * this._echelle)}px; font-weight: bold; color: white;` +
                    ' background-color: rgba(22,24,29,0.86); border-radius: 16px;' +
                    ` padding: 10px 24px; border: 2px solid rgba(${this._couleur},0.95);`,
                reactive: false,
            });
            Main.uiGroup.add_child(this._bulle);
        }
        const bulle = this._bulle;
        bulle.remove_all_transitions();
        bulle.text = texte;
        bulle.opacity = 255;
        const [, largeur] = bulle.get_preferred_width(-1);
        const [, hauteur] = bulle.get_preferred_height(largeur);
        bulle.set_position(
            Math.floor(moniteur.x + (moniteur.width - largeur) / 2),
            Math.floor(moniteur.y + moniteur.height - hauteur - 80));
        // Petit rebond à chaque touche.
        bulle.set_pivot_point(0.5, 0.5);
        bulle.scale_x = 1.08;
        bulle.scale_y = 1.08;
        bulle.ease({scale_x: 1, scale_y: 1, duration: 140, mode: Clutter.AnimationMode.EASE_OUT_QUAD});

        if (this._delaiTouches)
            GLib.source_remove(this._delaiTouches);
        this._delaiTouches = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1600, () => {
            this._delaiTouches = 0;
            this._bulle?.ease({opacity: 0, duration: 400, mode: Clutter.AnimationMode.EASE_OUT_QUAD});
            return GLib.SOURCE_REMOVE;
        });
    }

    Roulette(sens) {
        if (!this._actif)
            return;
        const [x, y] = global.get_pointer();
        const fleche = new St.Label({
            text: sens > 0 ? '▲' : '▼',
            style: `font-size: ${Math.round(20 * this._echelle)}px; font-weight: bold; color: white;` +
                ` text-shadow: 0px 0px 6px rgba(${this._couleur},1);`,
            reactive: false,
        });
        Main.uiGroup.add_child(fleche);
        const e = this._echelle;
        fleche.set_position(x + 20 * e, y - 12 * e);
        fleche.ease({
            y: y - 12 * e + (sens > 0 ? -30 : 30) * e,
            opacity: 0,
            duration: 520,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onComplete: () => fleche.destroy(),
        });
    }

    // ───────────── Interne ─────────────

    _masqueBoutons() {
        return Clutter.ModifierType.BUTTON1_MASK |
            Clutter.ModifierType.BUTTON2_MASK |
            Clutter.ModifierType.BUTTON3_MASK;
    }

    _moniteur() {
        const index = global.display.get_current_monitor();
        return Main.layoutManager.monitors[index] ?? Main.layoutManager.primaryMonitor;
    }

    _suivre() {
        // Capto ne donne plus de nouvelles : on s'arrête.
        if (GLib.get_monotonic_time() - this._dernierBattement > 3000000) {
            this._minuteur = 0;
            this.Desactiver();
            return GLib.SOURCE_REMOVE;
        }
        const [x, y, mods] = global.get_pointer();
        // Souris immobile : rien à redessiner (le projecteur couvre tout l'écran).
        const q = this._dernierPointeur;
        const bouge = !q || q[0] !== x || q[1] !== y;
        this._dernierPointeur = [x, y];
        if (this._halo && bouge) {
            const t = this._halo.width;
            this._halo.set_position(x - t / 2, y - t / 2);
        }
        if (this._effetProjecteur && bouge) {
            this._effetProjecteur.regler(x, y, this._projecteur.width, this._projecteur.height,
                90 * this._echelle);
        }
        if (this._comete && bouge) {
            const p = this._dernierePosition;
            // Une pastille tous les 12 px : la traînée reste continue sans
            // créer des dizaines d'éléments animés par seconde.
            if (!p || Math.hypot(x - p[0], y - p[1]) >= 12 * this._echelle) {
                this._etincelleComete(x, y);
                this._dernierePosition = [x, y];
            }
        }

        if (this._clics) {
            const boutons = mods & this._masqueBoutons();
            const nouveaux = boutons & ~this._boutons;
            if (nouveaux & Clutter.ModifierType.BUTTON1_MASK)
                this._eclat(x, y, this._couleur, false);
            if (nouveaux & Clutter.ModifierType.BUTTON3_MASK)
                this._eclat(x, y, this._couleurDroite(), true);
            if (nouveaux & Clutter.ModifierType.BUTTON2_MASK)
                this._eclat(x, y, VERT, false);
            this._boutons = boutons;
        }
        return GLib.SOURCE_CONTINUE;
    }

    _etincelleComete(x, y) {
        const t = Math.max(4, Math.round(12 * this._echelle));
        const point = new St.Widget({
            style: `border-radius: ${t / 2}px; background-color: rgba(${this._couleur},0.75);`,
            width: t,
            height: t,
            reactive: false,
        });
        point.set_position(x - t / 2, y - t / 2);
        point.set_pivot_point(0.5, 0.5);
        Main.uiGroup.add_child(point);
        point.ease({
            scale_x: 0.15,
            scale_y: 0.15,
            opacity: 0,
            duration: 420,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onComplete: () => point.destroy(),
        });
    }

    _anneau(x, y, rgb, delai, epaisseur) {
        const t = Math.round(26 * this._echelle);
        const anneau = new St.Widget({
            style: `border-radius: ${t / 2}px; border: ${epaisseur}px solid rgba(${rgb},0.95);`,
            width: t,
            height: t,
            reactive: false,
        });
        anneau.set_position(x - t / 2, y - t / 2);
        anneau.set_pivot_point(0.5, 0.5);
        Main.uiGroup.add_child(anneau);
        anneau.ease({
            scale_x: 3.4,
            scale_y: 3.4,
            opacity: 0,
            delay: delai,
            duration: 520,
            mode: Clutter.AnimationMode.EASE_OUT_CUBIC,
            onComplete: () => anneau.destroy(),
        });
    }

    _eclat(x, y, rgb, double) {
        // Le point d'impact.
        const e = this._echelle;
        const tc = Math.round(16 * e);
        const coeur = new St.Widget({
            style: `border-radius: ${tc / 2}px; background-color: rgba(${rgb},0.9);`,
            width: tc,
            height: tc,
            reactive: false,
        });
        coeur.set_position(x - tc / 2, y - tc / 2);
        coeur.set_pivot_point(0.5, 0.5);
        Main.uiGroup.add_child(coeur);
        coeur.ease({
            scale_x: 0.2,
            scale_y: 0.2,
            opacity: 0,
            duration: 380,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onComplete: () => coeur.destroy(),
        });

        if (double) {
            // Clic droit : double onde.
            this._anneau(x, y, rgb, 0, 3);
            this._anneau(x, y, rgb, 120, 2);
            return;
        }

        // Clic gauche / milieu : anneau + étincelles projetées.
        this._anneau(x, y, rgb, 0, 3);
        for (let k = 0; k < 8; k++) {
            const angle = k * Math.PI / 4 + Math.PI / 8;
            const te = Math.max(4, Math.round(6 * e));
            const etincelle = new St.Widget({
                style: `border-radius: ${te / 2}px; background-color: rgba(${rgb},1);`,
                width: te,
                height: te,
                reactive: false,
            });
            etincelle.set_position(x - te / 2, y - te / 2);
            Main.uiGroup.add_child(etincelle);
            etincelle.ease({
                x: x - te / 2 + Math.cos(angle) * 40 * e,
                y: y - te / 2 + Math.sin(angle) * 40 * e,
                opacity: 0,
                duration: 480,
                mode: Clutter.AnimationMode.EASE_OUT_QUAD,
                onComplete: () => etincelle.destroy(),
            });
        }
    }
}
