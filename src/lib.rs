//! La Bataille de France, beta 1 : éditeur de scénario. Il embarque le client
//! (`beta1_client::hote`) pour le monde et la connexion au serveur, et écrit le fichier
//! TOML du scénario d'un mod.
//!
//! - [`document`] : le fichier du scénario, lu et réécrit sans perte (logique pure) ;
//! - [`historique`] : annuler et rétablir (logique pure) ;
//! - [`placement`] : places des membres d'un groupe, objet sous le curseur (logique pure) ;
//! - [`ensemble`] : plusieurs objets à la fois, copier-coller, pose à la chaîne (logique pure) ;
//! - [`app`] : l'éditeur dans Bevy (interface egui, souris, dessin, enregistrement).

pub mod app;
pub mod document;
pub mod ensemble;
pub mod historique;
pub mod placement;
