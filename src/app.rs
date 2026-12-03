//! L'éditeur dans Bevy : le client en mode éditeur (monde, caméra, connexion au serveur),
//! plus l'interface (egui), la pose, le choix, le déplacement et l'enregistrement des
//! objets du scénario.
//!
//! Souris : clic sur un objet pour le choisir, glisser un objet pour le déplacer, glisser
//! ailleurs pour déplacer la carte (comme au jeu) ; un type choisi dans la palette se pose
//! d'un clic, autant de fois qu'on veut, jusqu'à Échap ou au clic droit.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext, egui};

use beta1_client::extrapolation::Mouvement;
use beta1_client::hote::{
    EtapeImage, GlobeRes, InterfaceExterne, PoseVehicule, PosesVehicules, Sous, StateRes, Terrain, VehiculesRes,
    VueRes, charte, jeu_ouvert, modele_de, sol, sous,
};
use beta1_client::selection::Textes;
use beta1_client::state::ConnectionStatus;
use beta1_common::affichage::GenreModele;
use beta1_common::geo::{Pos, ZONES};
use beta1_common::protocol::PhaseVol;

use crate::document::{Detail, Document, Genre, Id, Lieu, Objet, Rectangle, lieu_de, pos_de};
use crate::historique::Historique;
use crate::placement::{ECART_FORMATION, places, plus_proche};

/// Rayon de clic sur un objet (pixels).
const PIXELS_CLIC: f32 = 12.0;
/// Rayon de clic au moins (m).
const RAYON_CLIC_MIN: f32 = 3.0;
/// Un appui qui bouge de plus (pixels) est un glisser, pas un clic.
const GLISSER: f32 = 5.0;
/// Décalage d'un objet dupliqué (m, vers l'est).
const DECALAGE_DOUBLE: f32 = 15.0;
/// Rayon d'un dépôt nouvellement posé (m).
const RAYON_DEPOT: f64 = 100.0;
/// Échelle (m par pixel) sous laquelle les noms des objets s'écrivent à côté d'eux.
const ECHELLE_NOMS: f32 = 3.0;

/// L'éditeur, avec le document du fichier ouvert ([`Edition::ouvrir`]).
pub struct EditeurPlugin;

impl Plugin for EditeurPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            // egui sur la caméra des traits (la dernière dessinée) : par-dessus le monde et les traits.
            .insert_resource(EguiGlobalSettings { auto_create_primary_context: false, ..default() })
            .init_resource::<Types>()
            .add_systems(Update, (attacher_egui, connaitre_types))
            .add_systems(
                Update,
                (souris.run_if(jeu_ouvert), dessiner).chain().after(EtapeImage::Dessin).before(EtapeImage::Modeles),
            )
            .add_systems(EguiPrimaryContextPass, interface);
    }
}

/// Ce que fait le clic gauche.
#[derive(Debug, Clone, PartialEq)]
pub enum Outil {
    /// Choisir et glisser les objets.
    Choisir,
    /// Poser cet objet à chaque clic.
    Poser(Detail),
}

/// Un objet qu'on glisse : décalage (m) du curseur à l'objet, pour qu'il ne saute pas.
struct Glisse {
    id: Id,
    decalage: [f32; 2],
}

/// Le fichier ouvert et l'état de l'édition.
#[derive(Resource)]
pub struct Edition {
    chemin: PathBuf,
    doc: Document,
    /// Texte du fichier sur le disque, à la lecture ou au dernier enregistrement.
    disque: String,
    historique: Historique,
    selection: Option<Id>,
    survol: Option<Id>,
    outil: Outil,
    /// Point du sol sous le curseur.
    curseur: Option<Pos>,
    /// Le curseur est sur un panneau d'egui.
    sur_egui: bool,
    glisse: Option<Glisse>,
    /// Appui du bouton gauche : position à l'écran, et s'il a bougé depuis.
    appui: Option<(Vec2, bool)>,
    /// Message en bas de l'écran : texte, erreur.
    message: Option<(String, bool)>,
    /// Le fichier a changé sur le disque depuis sa lecture : son texte.
    conflit: Option<String>,
    /// Filtre de la palette.
    filtre: String,
}

impl Edition {
    /// Ouvre le fichier lu.
    pub fn ouvrir(chemin: PathBuf, texte: String, doc: Document) -> Edition {
        Edition {
            chemin,
            doc,
            disque: texte,
            historique: Historique::default(),
            selection: None,
            survol: None,
            outil: Outil::Choisir,
            curseur: None,
            sur_egui: false,
            glisse: None,
            appui: None,
            message: None,
            conflit: None,
            filtre: String::new(),
        }
    }

    fn modifie(&self) -> bool {
        self.doc.texte() != self.disque
    }

    /// Applique une modification au document, notée dans l'historique (`cle` : voir
    /// [`Historique::noter`]) ; une erreur laisse le document tel quel.
    fn appliquer<T>(
        &mut self,
        cle: Option<&str>,
        t: f64,
        f: impl FnOnce(&mut Document) -> Result<T, String>,
    ) -> Option<T> {
        let mut d = self.doc.clone();
        match f(&mut d) {
            Ok(r) => {
                self.historique.noter(self.doc.texte(), cle, t);
                self.doc = d;
                Some(r)
            }
            Err(e) => {
                self.message = Some((e, true));
                None
            }
        }
    }

    /// Remplace le document par un texte (annuler, rétablir, recharger) ; garde la sélection
    /// si l'objet existe encore.
    fn remplacer(&mut self, texte: &str) {
        match Document::lire(texte) {
            Ok(d) => {
                self.doc = d;
                if self.selection.is_some_and(|id| self.doc.objet(id).is_none()) {
                    self.selection = None;
                }
                self.glisse = None;
            }
            Err(e) => self.message = Some((e, true)),
        }
    }

    fn annuler(&mut self) {
        if let Some(t) = self.historique.annuler(self.doc.texte()) {
            self.remplacer(&t);
        }
    }

    fn retablir(&mut self) {
        if let Some(t) = self.historique.retablir(self.doc.texte()) {
            self.remplacer(&t);
        }
    }

    /// Enregistre, sauf si le fichier a changé sur le disque depuis sa lecture (`forcer` : quand même).
    fn enregistrer(&mut self, forcer: bool) {
        let sur_disque = std::fs::read_to_string(&self.chemin).unwrap_or_default();
        if !forcer && sur_disque != self.disque {
            self.conflit = Some(sur_disque);
            return;
        }
        let texte = self.doc.texte();
        match ecrire(&self.chemin, &texte) {
            Ok(()) => {
                self.disque = texte;
                self.conflit = None;
                self.message = Some((format!("Enregistré : {}", self.chemin.display()), false));
            }
            Err(e) => self.message = Some((format!("Écriture impossible : {e}"), true)),
        }
    }

    /// Relit le fichier sur le disque ; les modifications non enregistrées vont dans l'historique.
    fn recharger(&mut self) {
        match std::fs::read_to_string(&self.chemin) {
            Ok(t) => match Document::lire(&t) {
                Ok(_) => {
                    let avant = self.doc.texte();
                    self.historique.noter(avant, None, 0.0);
                    self.remplacer(&t);
                    self.disque = t;
                    self.conflit = None;
                    self.message = Some(("Fichier relu".to_owned(), false));
                }
                Err(e) => self.message = Some((format!("Fichier illisible : {e}"), true)),
            },
            Err(e) => self.message = Some((format!("Lecture impossible : {e}"), true)),
        }
    }
}

/// Écrit un fichier d'un coup : un fichier voisin, puis un renommage (pas de fichier à moitié écrit).
fn ecrire(chemin: &std::path::Path, texte: &str) -> std::io::Result<()> {
    let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = chemin.with_file_name(format!(".{nom}.editeur"));
    std::fs::write(&tmp, texte)?;
    std::fs::rename(&tmp, chemin)
}

/// Ce que l'éditeur sait d'un type d'unité du catalogue.
#[derive(Debug, Clone)]
struct TypeUnite {
    nom: String,
    vehicule: bool,
    /// Écart en formation (m).
    ecart: f32,
    /// Gabarit au sol (m) d'un véhicule.
    gabarit: [f32; 2],
    modele: Option<String>,
}

/// Ce que l'éditeur sait d'un type d'aéronef.
#[derive(Debug, Clone)]
struct TypeAeronef {
    nom: String,
    modele: Option<String>,
}

/// Types du catalogue reçu au handshake, par identifiant, et leurs noms.
#[derive(Resource, Default)]
struct Types {
    pret: bool,
    unites: BTreeMap<String, TypeUnite>,
    aeronefs: BTreeMap<String, TypeAeronef>,
    /// Ressources : (identifiant, nom), dans l'ordre du catalogue.
    ressources: Vec<(String, String)>,
}

impl Types {
    fn nom_unite<'a>(&'a self, id: &'a str) -> &'a str {
        self.unites.get(id).map_or(id, |t| t.nom.as_str())
    }

    fn nom_ressource<'a>(&'a self, id: &'a str) -> &'a str {
        self.ressources.iter().find(|(r, _)| r == id).map_or(id, |(_, n)| n.as_str())
    }

    /// Nom d'un objet dans les listes.
    fn nom(&self, o: &Objet) -> String {
        match &o.detail {
            Detail::Groupe { membres, .. } => match membres.as_slice() {
                [] => "Groupe vide".to_owned(),
                [m] => self.nom_unite(m).to_owned(),
                [m, reste @ ..] => format!("{} + {}", self.nom_unite(m), reste.len()),
            },
            Detail::Aeronef { genre, .. } => self.aeronefs.get(genre).map_or(genre.as_str(), |t| &t.nom).to_owned(),
            Detail::Depot { stocks, .. } => format!("Dépôt ({} ressources)", stocks.len()),
        }
    }

    /// Identifiants inconnus du catalogue dans un objet.
    fn inconnus(&self, o: &Objet) -> Vec<String> {
        if !self.pret {
            return Vec::new();
        }
        match &o.detail {
            Detail::Groupe { membres, .. } => {
                membres.iter().filter(|m| !self.unites.contains_key(*m)).map(|m| format!("unité « {m} »")).collect()
            }
            Detail::Aeronef { genre, .. } => {
                (!self.aeronefs.contains_key(genre)).then(|| format!("aéronef « {genre} »")).into_iter().collect()
            }
            Detail::Depot { stocks, .. } => stocks
                .iter()
                .filter(|(r, _)| !self.ressources.iter().any(|(x, _)| x == r))
                .map(|(r, _)| format!("ressource « {r} »"))
                .collect(),
        }
    }
}

/// Une fois le catalogue et l'affichage reçus : les types, leurs noms et leurs modèles.
fn connaitre_types(state: Res<StateRes>, mut types: ResMut<Types>) {
    let s = &state.0;
    let (false, Some(c), Some(_)) = (types.pret, &s.catalogue, &s.affichage) else { return };
    let textes = Textes::new(c);
    for u in c.unites() {
        let v = u.vehicule.as_ref();
        types.unites.insert(
            u.id.clone(),
            TypeUnite {
                nom: textes.texte(&format!("unite-{}", u.id)),
                vehicule: v.is_some(),
                ecart: v.map_or(ECART_FORMATION, |v| v.ecart),
                gabarit: v.map_or([0.6, 0.6], |v| [v.longueur, v.largeur]),
                modele: modele_de(s, GenreModele::Unite, Some(&u.id)),
            },
        );
    }
    for a in c.aeronefs() {
        types.aeronefs.insert(
            a.id.clone(),
            TypeAeronef {
                nom: textes.texte(&format!("aeronef-{}", a.id)),
                modele: modele_de(s, GenreModele::Aeronef, Some(&a.id)),
            },
        );
    }
    types.ressources =
        c.ressources().iter().map(|r| (r.id.clone(), textes.texte(&format!("ressource-{}", r.id)))).collect();
    types.pret = true;
    info!(
        "catalogue : {} unités, {} aéronefs, {} ressources",
        types.unites.len(),
        types.aeronefs.len(),
        types.ressources.len()
    );
}

/// egui sur la caméra des traits (ordre 1), une fois qu'elle existe.
fn attacher_egui(
    mut commands: Commands,
    cameras: Query<(Entity, &Camera), Without<PrimaryEguiContext>>,
    mut fait: Local<bool>,
) {
    if *fait {
        return;
    }
    if let Some((e, _)) = cameras.iter().find(|(_, c)| c.order == 1) {
        commands.entity(e).insert(PrimaryEguiContext);
        *fait = true;
    }
}

/// Points où l'on attrape un objet : le sien, et ceux des membres d'un groupe.
fn prises(doc: &Document, types: &Types) -> Vec<(Id, Pos)> {
    let mut v = Vec::new();
    for o in doc.objets() {
        let Some(p) = pos_de(o.lieu) else { continue };
        v.push((o.id, p));
        if let Detail::Groupe { membres, .. } = &o.detail {
            v.extend(membres_places(types, p, membres).into_iter().map(|q| (o.id, q)));
        }
    }
    v
}

/// Places des membres d'un groupe, comme le serveur sur un sol dégagé.
fn membres_places(types: &Types, centre: Pos, membres: &[String]) -> Vec<Pos> {
    let ecart = membres.iter().map(|m| types.unites.get(m).map_or(ECART_FORMATION, |t| t.ecart)).fold(0.0f32, f32::max);
    places(centre, membres.len(), ecart)
}

/// Clic, glisser, pose : ce que fait la souris dans le monde.
#[allow(clippy::too_many_arguments)]
fn souris(
    mut ed: ResMut<Edition>,
    types: Res<Types>,
    vue: Res<VueRes>,
    globe: Res<GlobeRes>,
    terrain: Res<Terrain>,
    fenetres: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    boutons: Res<ButtonInput<MouseButton>>,
    temps: Res<Time>,
) {
    let Some(v) = &vue.0 else { return };
    let curseur = fenetres.single().ok().and_then(Window::cursor_position);
    let p = match (curseur, ed.sur_egui, globe.actif()) {
        (Some(c), false, false) => match sous(c, v, &globe, &terrain, &cameras) {
            Some(Sous::Sol(p)) => Some(p),
            _ => None,
        },
        _ => None,
    };
    ed.curseur = p;
    let rayon = (PIXELS_CLIC * v.echelle).max(RAYON_CLIC_MIN);
    ed.survol = match (&ed.outil, &ed.glisse, p) {
        (Outil::Choisir, None, Some(p)) => plus_proche(prises(&ed.doc, &types), p, rayon),
        (_, Some(g), _) => Some(g.id),
        _ => None,
    };
    if boutons.just_pressed(MouseButton::Right) && !ed.sur_egui {
        match ed.outil {
            Outil::Poser(_) => ed.outil = Outil::Choisir,
            Outil::Choisir => ed.selection = None,
        }
    }
    if boutons.just_pressed(MouseButton::Left) && !ed.sur_egui {
        ed.appui = curseur.map(|c| (c, false));
        if let (Outil::Choisir, Some(id), Some(p)) = (&ed.outil, ed.survol, p) {
            ed.selection = Some(id);
            if let Some(q) = ed.doc.objet(id).and_then(|o| pos_de(o.lieu)) {
                ed.glisse = Some(Glisse { id, decalage: p.vector_to(q) });
            }
        }
    }
    if let (Some((debut, bouge)), Some(c)) = (ed.appui.as_mut(), curseur) {
        *bouge |= debut.distance(c) > GLISSER;
    }
    // Glisser un objet : il suit le curseur ; un seul pas dans l'historique.
    if boutons.pressed(MouseButton::Left)
        && ed.appui.is_some_and(|(_, bouge)| bouge)
        && let (Some(g), Some(p)) = (&ed.glisse, p)
    {
        let (id, lieu) = (g.id, lieu_de(p.offset(g.decalage)));
        let cle = format!("glisser {id:?}");
        ed.appui = ed.appui.map(|(c, _)| (c, true));
        let t = temps.elapsed_secs_f64();
        ed.appliquer(Some(&cle), t, |d| d.deplacer(id, lieu));
    }
    if boutons.just_released(MouseButton::Left) {
        let clic = ed.appui.take().is_some_and(|(_, bouge)| !bouge);
        let glisse = ed.glisse.take();
        if clic && !ed.sur_egui {
            match (ed.outil.clone(), p) {
                (Outil::Poser(d), Some(p)) => {
                    let t = temps.elapsed_secs_f64();
                    if let Some(id) = ed.appliquer(None, t, |doc| doc.ajouter(lieu_de(p), &d)) {
                        ed.selection = Some(id);
                    }
                }
                (Outil::Choisir, _) if glisse.is_none() && ed.survol.is_none() => ed.selection = None,
                _ => {}
            }
        }
    }
}

/// Numéro d'un modèle posé : stable tant que l'objet, son rang et son modèle ne changent
/// pas ; bit de poids fort mis, loin des numéros du serveur.
fn numero(cle: impl Hash) -> u32 {
    let mut h = DefaultHasher::new();
    cle.hash(&mut h);
    (h.finish() as u32) | 0x8000_0000
}

/// Couleurs des traits.
struct Couleurs {
    objet: Color,
    choisi: Color,
    survol: Color,
    depot: Color,
    erreur: Color,
}

/// Objets du document, fantôme de l'outil et zones : modèles sur le relief, traits ailleurs.
#[allow(clippy::too_many_arguments)]
fn dessiner(
    ed: Res<Edition>,
    types: Res<Types>,
    vue: Res<VueRes>,
    globe: Res<GlobeRes>,
    terrain: Res<Terrain>,
    fenetres: Query<&Window>,
    vehicules: Res<VehiculesRes>,
    mut poses: ResMut<PosesVehicules>,
    mut gizmos: Gizmos,
) {
    let Some(v) = &vue.0 else { return };
    if globe.actif() {
        return;
    }
    let h = fenetres.single().map_or(720.0, |f| f.height());
    let relief = (v.distance(h) <= beta1_client::relief::VISIBLE).then_some(&*terrain);
    let c = Couleurs {
        objet: charte::AMI,
        choisi: charte::PAPIER,
        survol: charte::TOUCHE,
        depot: charte::CUIVRE,
        erreur: charte::KO,
    };
    for (r, couleur) in ed.doc.tiles_actives().iter().map(|r| (r, Color::srgba(0.53, 0.64, 0.79, 0.6))) {
        rectangle(v, relief, r, couleur, &mut gizmos);
    }
    for r in ed.doc.sans_zombie() {
        rectangle(v, relief, r, Color::srgba(0.45, 0.8, 0.5, 0.6), &mut gizmos);
    }
    let mut d = Dessin { v, relief, types: &types, vehicules: &vehicules, poses: &mut poses.0, gizmos: &mut gizmos };
    for o in ed.doc.objets() {
        let Some(p) = pos_de(o.lieu) else { continue };
        let couleur = if !types.inconnus(o).is_empty() {
            c.erreur
        } else if ed.selection == Some(o.id) {
            c.choisi
        } else if ed.survol == Some(o.id) {
            c.survol
        } else if o.id.genre == Genre::Depot {
            c.depot
        } else {
            c.objet
        };
        let choisi = ed.selection == Some(o.id);
        d.objet(&(o.id.genre as u8, o.id.rang), p, &o.detail, couleur, choisi);
    }
    if let (Outil::Poser(detail), Some(p)) = (&ed.outil, ed.curseur) {
        let couleur = c.choisi.with_alpha(0.7);
        d.objet(&"fantome", p, detail, couleur, false);
    }
}

/// Ce qu'il faut pour dessiner un objet.
struct Dessin<'a, 'g, 'w, 's> {
    v: &'a beta1_client::vue::Vue,
    relief: Option<&'a Terrain>,
    types: &'a Types,
    vehicules: &'a VehiculesRes,
    poses: &'a mut Vec<PoseVehicule>,
    gizmos: &'g mut Gizmos<'w, 's>,
}

impl Dessin<'_, '_, '_, '_> {
    fn sol(&self, p: Pos) -> Vec3 {
        sol(self.v, self.relief, p)
    }

    /// Un modèle prêt et visible (sur le relief) : son nom.
    fn modele(&self, m: Option<&String>) -> Option<String> {
        m.filter(|m| self.relief.is_some() && self.vehicules.a_modele(m)).cloned()
    }

    fn objet(&mut self, cle: &impl Hash, p: Pos, detail: &Detail, couleur: Color, choisi: bool) {
        let c = self.sol(p);
        // Taille minimale à l'écran : quelques pixels.
        let px = self.v.echelle;
        match detail {
            Detail::Groupe { membres, rayon_degage } => {
                let places = membres_places(self.types, p, membres);
                for (k, (m, q)) in membres.iter().zip(&places).enumerate() {
                    let pied = self.sol(*q);
                    let t = self.types.unites.get(m);
                    if let Some(modele) = self.modele(t.and_then(|t| t.modele.as_ref())) {
                        self.poses.push(PoseVehicule {
                            numero: numero((cle, k, &modele)),
                            modele,
                            centre: pied,
                            cap: 0.0,
                            echelle: 1.0,
                            vol: None,
                            tourelle: None,
                        });
                    } else if let Some(t) = t.filter(|t| t.vehicule) {
                        // Gabarit au sol, vers l'est (cap 0, comme au déploiement).
                        let [l, w] = t.gabarit.map(|x| x.max(4.0 * px) / 2.0);
                        let coins = [[l, w], [-l, w], [-l, -w], [l, -w], [l, w]];
                        self.gizmos.linestrip(coins.map(|[x, y]| pied + Vec3::new(x, y, 0.0)), couleur);
                        self.gizmos.line(pied, pied + Vec3::X * l * 1.4, couleur);
                    } else {
                        self.gizmos
                            .circle(Isometry3d::from_translation(pied), (3.0 * px).max(0.5), couleur)
                            .resolution(10);
                    }
                }
                // Centre du groupe : une croix ; choisi, l'enveloppe et le rayon dégagé.
                let r = (4.0 * px).max(1.0);
                self.gizmos.line(c - Vec3::X * r, c + Vec3::X * r, couleur);
                self.gizmos.line(c - Vec3::Y * r, c + Vec3::Y * r, couleur);
                if choisi {
                    let e = places.iter().map(|q| q.distance(p)).fold(0.0f32, f32::max) + 4.0;
                    self.gizmos.circle(Isometry3d::from_translation(c), e, couleur).resolution(32);
                    let degage = rayon_degage.unwrap_or(50.0) as f32;
                    self.gizmos
                        .circle(Isometry3d::from_translation(c), degage, couleur.with_alpha(0.35))
                        .resolution(64);
                }
            }
            Detail::Aeronef { genre, .. } => {
                let t = self.types.aeronefs.get(genre);
                if let Some(modele) = self.modele(t.and_then(|t| t.modele.as_ref())) {
                    self.poses.push(PoseVehicule {
                        numero: numero((cle, &modele)),
                        modele,
                        centre: c,
                        cap: 0.0,
                        echelle: 1.0,
                        vol: Some((PhaseVol::Pose, Mouvement::default())),
                        tourelle: None,
                    });
                } else {
                    let r = (6.0 * px).max(7.0);
                    self.gizmos.circle(Isometry3d::from_translation(c), r, couleur).resolution(24);
                    self.gizmos.line(c, c + Vec3::X * r * 1.6, couleur);
                }
                if choisi {
                    self.gizmos.circle(Isometry3d::from_translation(c), (8.0 * px).max(10.0), couleur).resolution(32);
                }
            }
            Detail::Depot { rayon, .. } => {
                let r = (5.0 * px).max(3.0);
                let coins = [[r, r], [-r, r], [-r, -r], [r, -r], [r, r]];
                self.gizmos.linestrip(coins.map(|[x, y]| c + Vec3::new(x, y, 0.0)), couleur);
                let alpha = if choisi { 0.8 } else { 0.35 };
                self.gizmos
                    .circle(Isometry3d::from_translation(c), *rayon as f32, couleur.with_alpha(alpha))
                    .resolution(64);
            }
        }
    }
}

/// Bord d'un rectangle de tiles, posé sur le sol tous les 100 m.
fn rectangle(v: &beta1_client::vue::Vue, relief: Option<&Terrain>, r: &Rectangle, couleur: Color, gizmos: &mut Gizmos) {
    if v.zone() != r.zone {
        return;
    }
    let (x0, x1) = (f64::from(r.x[0]) * 1000.0, f64::from(r.x[1] + 1) * 1000.0);
    let (y0, y1) = (f64::from(r.y[0]) * 1000.0, f64::from(r.y[1] + 1) * 1000.0);
    let coins = [(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)];
    let mut points = Vec::new();
    for w in coins.windows(2) {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let n = (((bx - ax).abs() + (by - ay).abs()) / 100.0).ceil().max(1.0) as usize;
        for k in 0..n {
            let f = k as f64 / n as f64;
            let l = Lieu { zone: r.zone, x: ax + (bx - ax) * f, y: ay + (by - ay) * f };
            if let Some(p) = pos_de(l) {
                points.push(sol(v, relief, p));
            }
        }
    }
    if let Some(&premier) = points.first() {
        points.push(premier);
    }
    gizmos.linestrip(points, couleur);
}

/// Ce que l'interface demande, appliqué après son dessin.
enum Action {
    Choisir(Id),
    Centrer(Lieu),
    Outil(Outil),
    Modifier(Id, Detail, String),
    Deplacer(Id, Lieu, String),
    Supprimer(Id),
    Dupliquer(Id),
    Enregistrer(bool),
    Recharger,
    Annuler,
    Retablir,
    FermerConflit,
}

/// Panneaux : barre du haut, palette à gauche, objets et propriétés à droite, aide en bas.
#[allow(clippy::too_many_arguments)]
fn interface(
    mut contexts: EguiContexts,
    mut ed: ResMut<Edition>,
    types: Res<Types>,
    state: Res<StateRes>,
    mut externe: ResMut<InterfaceExterne>,
    mut vue: ResMut<VueRes>,
    temps: Res<Time>,
    (terrain, fenetres, cameras): (Res<Terrain>, Query<&Window>, Query<(&Camera, &GlobalTransform)>),
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut actions = Vec::new();
    raccourcis(ctx, &ed, &mut actions);
    // Racine des panneaux : tout l'écran, sur la couche du fond.
    let racine = egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect());
    let mut ui = egui::Ui::new(ctx.clone(), "racine".into(), racine);
    let panneaux = [
        barre(&mut ui, &ed, &state, &mut actions),
        aide(&mut ui, &ed),
        palette(&mut ui, &mut ed, &types, &mut actions),
        objets(&mut ui, &ed, &types, &mut actions),
    ];
    // Zone du monde : l'écran moins les panneaux.
    let [haut, bas, gauche, droite] = panneaux;
    let monde = egui::Rect::from_min_max(egui::pos2(gauche.max.x, haut.max.y), egui::pos2(droite.min.x, bas.min.y));
    let h = fenetres.single().map_or(720.0, |f| f.height());
    if let (Some(v), Some((cam, gt))) = (&vue.0, cameras.iter().find(|(c, _)| c.order == 0)) {
        let relief = (v.distance(h) <= beta1_client::relief::VISIBLE).then_some(&*terrain);
        let ecran = |p: Pos| cam.world_to_viewport(gt, sol(v, relief, p) + Vec3::Z * 2.5).ok();
        noms(
            &ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, "noms".into())).with_clip_rect(monde),
            &ed,
            &types,
            v,
            ecran,
        );
    }
    if let Some(sur_disque) = &ed.conflit {
        conflit(ctx, sur_disque, &mut actions);
    }
    // Le curseur sur un panneau ou une fenêtre surgissante (liste déroulante, conflit), ou
    // egui qui suit un geste commencé chez lui : pas au monde.
    let sur = ctx.pointer_hover_pos().is_some_and(|p| {
        panneaux.iter().any(|r| r.contains(p)) || ctx.layer_id_at(p).is_some_and(|l| l.order != egui::Order::Background)
    });
    ed.sur_egui = sur || ctx.egui_is_using_pointer();
    // Le curseur sur un panneau, sur un objet à attraper, ou un objet qu'on glisse : pas à la caméra.
    let souris = ed.sur_egui || ed.survol.is_some() || ed.glisse.is_some();
    // Un champ de saisie, ou Ctrl enfoncé (Ctrl+S, Ctrl+D…) : les lettres ne bougent pas la caméra.
    let clavier = ctx.egui_wants_keyboard_input() || ctx.input(|i| i.modifiers.command);
    if externe.souris != souris || externe.clavier != clavier {
        *externe = InterfaceExterne { souris, clavier };
    }
    let t = temps.elapsed_secs_f64();
    for a in actions {
        match a {
            Action::Choisir(id) => ed.selection = Some(id),
            Action::Centrer(l) => {
                if let (Some(v), Some(p)) = (&mut vue.0, pos_de(l)) {
                    v.centre = p;
                    v.echelle = v.echelle.min(0.6);
                }
            }
            Action::Outil(o) => {
                ed.outil = o;
                ed.selection = None;
            }
            Action::Modifier(id, d, cle) => {
                ed.appliquer(Some(&cle), t, |doc| doc.modifier(id, &d));
            }
            Action::Deplacer(id, l, cle) => {
                ed.appliquer(Some(&cle), t, |doc| doc.deplacer(id, l));
            }
            Action::Supprimer(id) => {
                if ed.appliquer(None, t, |doc| doc.supprimer(id)).is_some() {
                    ed.selection = None;
                }
            }
            Action::Dupliquer(id) => {
                let Some(o) = ed.doc.objet(id).cloned() else { continue };
                let lieu = Lieu { x: o.lieu.x + f64::from(DECALAGE_DOUBLE), ..o.lieu };
                if let Some(n) = ed.appliquer(None, t, |doc| doc.ajouter(lieu, &o.detail)) {
                    ed.selection = Some(n);
                }
            }
            Action::Enregistrer(forcer) => ed.enregistrer(forcer),
            Action::Recharger => ed.recharger(),
            Action::Annuler => ed.annuler(),
            Action::Retablir => ed.retablir(),
            Action::FermerConflit => ed.conflit = None,
        }
    }
    Ok(())
}

fn raccourcis(ctx: &egui::Context, ed: &Edition, actions: &mut Vec<Action>) {
    use egui::{Key, KeyboardShortcut, Modifiers};
    let raccourci = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
    if raccourci(Modifiers::COMMAND, Key::S) {
        actions.push(Action::Enregistrer(false));
    }
    if raccourci(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || raccourci(Modifiers::COMMAND, Key::Y) {
        actions.push(Action::Retablir);
    } else if raccourci(Modifiers::COMMAND, Key::Z) {
        actions.push(Action::Annuler);
    }
    if let Some(id) = ed.selection
        && raccourci(Modifiers::COMMAND, Key::D)
    {
        actions.push(Action::Dupliquer(id));
    }
    // Hors d'un champ de saisie seulement : Suppr et Échap y servent au texte.
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    if let Some(id) = ed.selection
        && ctx.input(|i| i.key_pressed(Key::Delete))
    {
        actions.push(Action::Supprimer(id));
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        actions.push(Action::Outil(Outil::Choisir));
    }
}

fn barre(racine: &mut egui::Ui, ed: &Edition, state: &StateRes, actions: &mut Vec<Action>) -> egui::Rect {
    let r = egui::Panel::top("barre").show(racine, |ui| {
        ui.horizontal(|ui| {
            let nom = ed.chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ui.strong(nom).on_hover_text(ed.chemin.display().to_string());
            if ed.modifie() {
                ui.colored_label(egui::Color32::from_rgb(0xcf, 0x8a, 0x5b), "● modifié");
            } else {
                ui.weak("enregistré");
            }
            ui.separator();
            if ui.button("Enregistrer").on_hover_text("Ctrl+S").clicked() {
                actions.push(Action::Enregistrer(false));
            }
            if ui
                .add_enabled(ed.historique.peut_annuler(), egui::Button::new("Annuler"))
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                actions.push(Action::Annuler);
            }
            if ui
                .add_enabled(ed.historique.peut_retablir(), egui::Button::new("Rétablir"))
                .on_hover_text("Ctrl+Maj+Z")
                .clicked()
            {
                actions.push(Action::Retablir);
            }
            if ui.button("Relire le fichier").on_hover_text("Reprend le fichier tel qu'il est sur le disque").clicked()
            {
                actions.push(Action::Recharger);
            }
            ui.separator();
            let serveur = match &state.0.status {
                ConnectionStatus::Connecting => "Connexion au serveur…".to_owned(),
                ConnectionStatus::Connected => "Serveur connecté".to_owned(),
                _ => state.0.status_line(),
            };
            ui.weak(serveur);
        });
    });
    r.response.rect
}

fn palette(racine: &mut egui::Ui, ed: &mut Edition, types: &Types, actions: &mut Vec<Action>) -> egui::Rect {
    let r = egui::Panel::left("palette").default_size(250.0).show(racine, |ui| {
        ui.heading("Poser");
        if !types.pret {
            ui.weak("En attente du catalogue du serveur…");
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Filtre");
            ui.text_edit_singleline(&mut ed.filtre);
        });
        let filtre = ed.filtre.to_lowercase();
        let garde =
            |id: &str, nom: &str| filtre.is_empty() || id.contains(&filtre) || nom.to_lowercase().contains(&filtre);
        let courant = match &ed.outil {
            Outil::Poser(d) => Some(d.clone()),
            Outil::Choisir => None,
        };
        let mut item = |ui: &mut egui::Ui, d: Detail, nom: &str, id: &str| {
            let actif = courant.as_ref() == Some(&d);
            if ui.selectable_label(actif, nom).on_hover_text(id).clicked() {
                actions.push(Action::Outil(if actif { Outil::Choisir } else { Outil::Poser(d) }));
            }
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (titre, vehicule) in [("Véhicules", true), ("Soldats", false)] {
                egui::CollapsingHeader::new(titre).default_open(true).show(ui, |ui| {
                    for (id, t) in types.unites.iter().filter(|(id, t)| t.vehicule == vehicule && garde(id, &t.nom)) {
                        let d = Detail::Groupe { membres: vec![id.clone()], rayon_degage: None };
                        item(ui, d, &t.nom, id);
                    }
                });
            }
            egui::CollapsingHeader::new("Aéronefs").default_open(true).show(ui, |ui| {
                for (id, t) in types.aeronefs.iter().filter(|(id, t)| garde(id, &t.nom)) {
                    item(ui, Detail::Aeronef { genre: id.clone(), carburant: None }, &t.nom, id);
                }
            });
            egui::CollapsingHeader::new("Logistique").default_open(true).show(ui, |ui| {
                item(ui, Detail::Depot { rayon: RAYON_DEPOT, stocks: Vec::new() }, "Dépôt", "depot");
            });
        });
    });
    r.response.rect
}

fn objets(racine: &mut egui::Ui, ed: &Edition, types: &Types, actions: &mut Vec<Action>) -> egui::Rect {
    let r = egui::Panel::right("objets").default_size(320.0).show(racine, |ui| {
        ui.heading("Objets du scénario");
        egui::ScrollArea::vertical().id_salt("liste").max_height(ui.available_height() * 0.45).show(ui, |ui| {
            for genre in Genre::TOUS {
                let liste: Vec<&Objet> = ed.doc.objets().iter().filter(|o| o.id.genre == genre).collect();
                egui::CollapsingHeader::new(format!("{} ({})", genre.titre(), liste.len())).default_open(true).show(
                    ui,
                    |ui| {
                        for o in liste {
                            let mut nom = types.nom(o);
                            if !types.inconnus(o).is_empty() {
                                nom = format!("⚠ {nom}");
                            }
                            let r = ui.selectable_label(ed.selection == Some(o.id), nom);
                            if r.clicked() {
                                actions.push(Action::Choisir(o.id));
                                actions.push(Action::Centrer(o.lieu));
                            }
                        }
                    },
                );
            }
        });
        ui.separator();
        match ed.selection.and_then(|id| ed.doc.objet(id)) {
            Some(o) => proprietes(ui, o, types, actions),
            None => {
                ui.weak("Aucun objet choisi.");
            }
        }
    });
    r.response.rect
}

/// Propriétés de l'objet choisi, modifiables.
fn proprietes(ui: &mut egui::Ui, o: &Objet, types: &Types, actions: &mut Vec<Action>) {
    let id = o.id;
    ui.heading(types.nom(o));
    for i in types.inconnus(o) {
        ui.colored_label(egui::Color32::from_rgb(0xff, 0x9a, 0x85), format!("⚠ inconnu du catalogue du serveur : {i}"));
    }
    egui::Grid::new("position").num_columns(2).show(ui, |ui| {
        ui.label("Zone");
        ui.label(ZONES.get(usize::from(o.lieu.zone)).copied().unwrap_or("?"));
        ui.end_row();
        let mut l = o.lieu;
        ui.label("x (m, vers l'est)");
        let rx = ui.add(egui::DragValue::new(&mut l.x).speed(0.5).fixed_decimals(1));
        ui.end_row();
        ui.label("y (m, vers le nord)");
        let ry = ui.add(egui::DragValue::new(&mut l.y).speed(0.5).fixed_decimals(1));
        ui.end_row();
        if rx.changed() || ry.changed() {
            actions.push(Action::Deplacer(id, l, format!("position {id:?}")));
        }
    });
    ui.separator();
    let mut d = o.detail.clone();
    let mut change = false;
    match &mut d {
        Detail::Groupe { membres, rayon_degage } => {
            ui.label("Membres (le premier commande)");
            let mut retirer = None;
            let mut monter = None;
            for (k, m) in membres.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button("✕").on_hover_text("Retirer").clicked() {
                        retirer = Some(k);
                    }
                    if ui.add_enabled(k > 0, egui::Button::new("↑").small()).on_hover_text("Monter").clicked() {
                        monter = Some(k);
                    }
                    ui.label(types.nom_unite(m)).on_hover_text(m.as_str());
                });
            }
            if let Some(k) = retirer {
                membres.remove(k);
                change = true;
            }
            if let Some(k) = monter {
                membres.swap(k - 1, k);
                change = true;
            }
            egui::ComboBox::from_id_salt("ajouter-membre").selected_text("Ajouter un membre…").show_ui(ui, |ui| {
                for (uid, t) in &types.unites {
                    if ui.selectable_label(false, &t.nom).on_hover_text(uid.as_str()).clicked() {
                        membres.push(uid.clone());
                        change = true;
                    }
                }
            });
            let mut defini = rayon_degage.is_some();
            let mut r = rayon_degage.unwrap_or(50.0);
            ui.horizontal(|ui| {
                change |= ui.checkbox(&mut defini, "Rayon dégagé (m)").changed();
                change |= ui.add_enabled(defini, egui::DragValue::new(&mut r).range(0.0..=1000.0).speed(1.0)).changed();
            });
            *rayon_degage = defini.then_some(r);
        }
        Detail::Aeronef { genre, carburant } => {
            egui::ComboBox::from_label("Type")
                .selected_text(types.aeronefs.get(genre.as_str()).map_or(genre.as_str(), |t| t.nom.as_str()))
                .show_ui(ui, |ui| {
                    for (aid, t) in &types.aeronefs {
                        change |= ui.selectable_value(genre, aid.clone(), &t.nom).changed();
                    }
                });
            let mut plein = carburant.is_none();
            let mut c = carburant.unwrap_or(1.0);
            change |= ui.checkbox(&mut plein, "Réservoir plein").changed();
            if !plein {
                change |= ui.add(egui::Slider::new(&mut c, 0.0..=1.0).text("carburant")).changed();
            }
            *carburant = (!plein).then_some(c);
        }
        Detail::Depot { rayon, stocks } => {
            ui.horizontal(|ui| {
                ui.label("Rayon (m)");
                change |= ui.add(egui::DragValue::new(rayon).range(0.0..=5000.0).speed(1.0)).changed();
            });
            ui.label("Stocks");
            let mut retirer = None;
            egui::Grid::new("stocks").num_columns(3).show(ui, |ui| {
                for (k, (r, q)) in stocks.iter_mut().enumerate() {
                    if ui.small_button("✕").clicked() {
                        retirer = Some(k);
                    }
                    ui.label(types.nom_ressource(r)).on_hover_text(r.as_str());
                    change |= ui.add(egui::DragValue::new(q).range(0.0..=1.0e9).speed(1.0)).changed();
                    ui.end_row();
                }
            });
            if let Some(k) = retirer {
                stocks.remove(k);
                change = true;
            }
            let libres: Vec<&(String, String)> =
                types.ressources.iter().filter(|(r, _)| !stocks.iter().any(|(s, _)| s == r)).collect();
            egui::ComboBox::from_id_salt("ajouter-stock").selected_text("Ajouter une ressource…").show_ui(ui, |ui| {
                for (rid, nom) in libres {
                    if ui.selectable_label(false, nom).on_hover_text(rid.as_str()).clicked() {
                        stocks.push((rid.clone(), 0.0));
                        change = true;
                    }
                }
            });
        }
    }
    if change {
        actions.push(Action::Modifier(id, d, format!("détail {id:?}")));
    }
    ui.separator();
    ui.horizontal(|ui| {
        if ui.button("Centrer la vue").clicked() {
            actions.push(Action::Centrer(o.lieu));
        }
        if ui.button("Dupliquer").on_hover_text("Ctrl+D").clicked() {
            actions.push(Action::Dupliquer(id));
        }
        if ui.button("Supprimer").on_hover_text("Suppr").clicked() {
            actions.push(Action::Supprimer(id));
        }
    });
}

fn aide(racine: &mut egui::Ui, ed: &Edition) -> egui::Rect {
    let r = egui::Panel::bottom("aide").show(racine, |ui| {
        ui.horizontal_wrapped(|ui| {
            match &ed.message {
                Some((m, true)) => {
                    ui.colored_label(egui::Color32::from_rgb(0xff, 0x9a, 0x85), m);
                }
                Some((m, false)) => {
                    ui.label(m);
                }
                None => {}
            }
            ui.separator();
            let texte = match ed.outil {
                Outil::Poser(_) => "Clic : poser · Glisser : la carte · Échap ou clic droit : arrêter de poser",
                Outil::Choisir => {
                    "Clic : choisir · Glisser un objet : le déplacer · Glisser ailleurs : la carte · Suppr · Ctrl+D : dupliquer · Ctrl+Z, Ctrl+Maj+Z · Ctrl+S"
                }
            };
            ui.weak(texte);
            if let Some(p) = ed.curseur {
                let l = lieu_de(p);
                ui.separator();
                ui.weak(format!("{} x {:.1} y {:.1}", ZONES.get(usize::from(l.zone)).copied().unwrap_or("?"), l.x, l.y));
            }
        });
    });
    r.response.rect
}

/// Noms des objets à côté d'eux, de près ; toujours celui de l'objet choisi.
fn noms(
    painter: &egui::Painter,
    ed: &Edition,
    types: &Types,
    v: &beta1_client::vue::Vue,
    ecran: impl Fn(Pos) -> Option<Vec2>,
) {
    let police = egui::FontId::proportional(13.0);
    for o in ed.doc.objets() {
        let choisi = ed.selection == Some(o.id);
        if v.echelle > ECHELLE_NOMS && !choisi {
            continue;
        }
        let Some(e) = pos_de(o.lieu).and_then(&ecran) else { continue };
        let couleur =
            if choisi { egui::Color32::from_rgb(0xec, 0xe4, 0xd0) } else { egui::Color32::from_rgb(0x97, 0xa1, 0xaa) };
        let at = egui::pos2(e.x + 10.0, e.y - 10.0);
        let fond = egui::Color32::from_rgba_unmultiplied(15, 20, 26, 180);
        let galley = painter.layout_no_wrap(types.nom(o), police.clone(), couleur);
        let rect = egui::Rect::from_min_size(at, galley.size()).expand(2.0);
        painter.rect_filled(rect, 2.0, fond);
        painter.galley(at, galley, couleur);
    }
}

fn conflit(ctx: &egui::Context, sur_disque: &str, actions: &mut Vec<Action>) {
    egui::Window::new("Le fichier a changé sur le disque").collapsible(false).resizable(false).show(ctx, |ui| {
        ui.label("Le fichier a été modifié par un autre programme depuis sa lecture.");
        ui.weak(format!("{} lignes sur le disque.", sur_disque.lines().count()));
        ui.horizontal(|ui| {
            if ui.button("Relire (perdre mes modifications)").clicked() {
                actions.push(Action::Recharger);
            }
            if ui.button("Écraser").clicked() {
                actions.push(Action::Enregistrer(true));
            }
            if ui.button("Annuler").clicked() {
                actions.push(Action::FermerConflit);
            }
        });
    });
}
