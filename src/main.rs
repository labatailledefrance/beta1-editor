//! Éditeur de scénario de La Bataille de France.
//!
//!     labatailledefrance-editeur [scenario.toml]
//!
//! Un fichier qui n'existe pas encore part d'un scénario vide ([`SCENARIO_VIDE`]), écrit au
//! premier enregistrement. Sans argument (lancé depuis le Finder, l'Explorateur ou le menu du
//! bureau), le sélecteur de fichier du système demande un scénario à ouvrir, puis, si l'on
//! annule, le fichier d'un nouveau scénario.
//! Serveur : comme le client, `LBDF_SERVEUR` (données, défaut
//! `https://srv.labatailledefrance.fr`) et `LBDF_WS` (WebSocket) ; de préférence un serveur
//! local lancé sur le mod du fichier (`ws://127.0.0.1:7425`, données sur le port 8000).

use std::path::PathBuf;
use std::process::ExitCode;

use beta1_editor::app::{EditeurPlugin, Edition};
use beta1_editor::document::{Document, SCENARIO_VIDE};

fn main() -> ExitCode {
    let Some(chemin) = std::env::args_os().nth(1).map(PathBuf::from).or_else(choisir) else {
        eprintln!("usage : labatailledefrance-editeur [scenario.toml]");
        return ExitCode::from(2);
    };
    // Texte sur le disque (vide pour un nouveau fichier) et texte de départ.
    let (texte, depart) = match std::fs::read_to_string(&chemin) {
        Ok(t) => (t.clone(), t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("{} : nouveau scénario, écrit au premier enregistrement", chemin.display());
            (String::new(), SCENARIO_VIDE.to_owned())
        }
        Err(e) => {
            eprintln!("{} : {e}", chemin.display());
            return ExitCode::from(1);
        }
    };
    let doc = match Document::lire(&depart) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{} : {e}", chemin.display());
            return ExitCode::from(1);
        }
    };
    let mut app = beta1_client::hote::application(beta1_client::hote::Mode::Editeur);
    app.insert_resource(Edition::ouvrir(chemin, texte, doc)).add_plugins(EditeurPlugin);
    app.run();
    ExitCode::SUCCESS
}

/// Fichier du scénario choisi dans le sélecteur du système : un scénario existant, sinon
/// (Annuler) le fichier d'un nouveau ; `None` si les deux sont annulés. Appelé avant que
/// Bevy ouvre sa fenêtre (winit accepte l'application macOS déjà créée par le sélecteur).
fn choisir() -> Option<PathBuf> {
    let dialogue = || rfd::FileDialog::new().add_filter("Scénario (TOML)", &["toml"]);
    dialogue()
        .set_title("Ouvrir un scénario (Annuler : en commencer un nouveau)")
        .pick_file()
        .or_else(|| dialogue().set_title("Nouveau scénario").set_file_name("scenario.toml").save_file())
}
