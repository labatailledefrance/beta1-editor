//! Éditeur de scénario de La Bataille de France.
//!
//!     labatailledefrance-editeur <scenario.toml>
//!
//! Serveur : comme le client, `LBDF_SERVEUR` (données, défaut
//! `https://srv.labatailledefrance.fr`) et `LBDF_WS` (WebSocket) ; de préférence un serveur
//! local lancé sur le mod du fichier (`ws://127.0.0.1:7425`, données sur le port 8000).

use std::path::PathBuf;
use std::process::ExitCode;

use beta1_editor::app::{EditeurPlugin, Edition};
use beta1_editor::document::Document;

fn main() -> ExitCode {
    let Some(chemin) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage : labatailledefrance-editeur <scenario.toml>");
        return ExitCode::from(2);
    };
    let texte = match std::fs::read_to_string(&chemin) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{} : {e}", chemin.display());
            return ExitCode::from(1);
        }
    };
    let doc = match Document::lire(&texte) {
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
