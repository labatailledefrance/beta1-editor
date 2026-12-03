# beta1-editor

Éditeur de scénario de la beta 1 de **La Bataille de France** : on pose à l'écran, sur le vrai relief, les objets du catalogue (soldats, véhicules, aéronefs, dépôts), et l'éditeur écrit le fichier TOML du scénario d'un mod (`mods/<mod>/scenarios/<nom>.toml` de [beta1-server](https://github.com/labatailledefrance/beta1-server)).

Il embarque le client ([beta1-client](https://github.com/labatailledefrance/beta1-client)) comme bibliothèque, en mode éditeur : relief, bâtiments, arbres, carte, globe, caméra et modèles 3D sont ceux du jeu, sans l'interface du jeu ni ce que le serveur simule (zombies, unités). Il se connecte au serveur de jeu comme le client : le handshake lui donne le **catalogue** (les objets qu'on peut poser, leurs noms) et l'**affichage** (leurs modèles) ; les tiles et les assets viennent du serveur de données.

## Installer

Chaque version est publiée en release GitHub (`labatailledefrance-editeur-<version>-linux-x86_64.tar.gz`, qui se décompresse dans `labatailledefrance-editeur/`), signée par cosign (bundle Sigstore) et attestée (provenance SLSA), comme le client. Vérifier avant de lancer :

```
cosign verify-blob labatailledefrance-editeur-<version>-linux-x86_64.tar.gz \
  --bundle labatailledefrance-editeur-<version>-linux-x86_64.tar.gz.sigstore.json \
  --certificate-identity-regexp '^https://github\.com/labatailledefrance/\.github/\.github/workflows/binaire\.yml@.+$' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
gh attestation verify labatailledefrance-editeur-<version>-linux-x86_64.tar.gz --owner labatailledefrance
tar xzf labatailledefrance-editeur-<version>-linux-x86_64.tar.gz
./labatailledefrance-editeur/labatailledefrance-editeur mon-scenario.toml
```

Sans autre réglage, l'éditeur se connecte à la partie officielle (srv) : sa palette est le catalogue du mod `base`. Un fichier qui n'existe pas encore part d'un scénario vide, écrit au premier enregistrement ; pour modifier un scénario existant, ouvrir son fichier (`mods/<mod>/scenarios/<nom>.toml` de [beta1-server](https://github.com/labatailledefrance/beta1-server)). Comme le client, l'éditeur doit être de la même version du protocole que le serveur : après une mise à jour du jeu, prendre la nouvelle version de l'éditeur. Il faut un pilote Vulkan, une session Wayland ou X11 et ALSA (`libasound.so.2`).

## Lancer

Pour un mod qui ajoute des types (unités, aéronefs…), il faut un serveur de jeu qui l'a chargé : un serveur local, lancé sur le mod du fichier. Dans l'espace de travail du projet, `./editer.sh [scenario.toml]` (hors dépôt, à côté de `jouer.sh`) compile l'éditeur, lance un serveur de jeu local sur le mod du fichier et le serveur de données local, puis ouvre l'éditeur ; `--srv` prend le catalogue de srv, sans serveur local.

À la main :

```sh
LBDF_SERVEUR=http://127.0.0.1:8000 LBDF_WS=ws://127.0.0.1:7425 \
  cargo run --release -- ../beta1-server/mods/base/scenarios/officiel.toml
```

`LBDF_SERVEUR` (données) et `LBDF_WS` (WebSocket) sont ceux du client ; sans eux, srv. Le serveur doit avoir chargé **le même mod** que le fichier : un type ajouté au mod n'est connu que d'un serveur qui l'a lu. Les variables d'essai du client marchent aussi (`LBDF_DEPART`, `LBDF_ASSETS`, `LBDF_CAPTURE`, `LBDF_PIXEL=0`).

Boucle de travail : poser, enregistrer (Ctrl+S), relancer le serveur local, regarder avec le client (`./jouer.sh --local`) où la simulation pose réellement les objets.

## Commandes

| Geste | Effet |
|---|---|
| Clic sur un type de la palette | le poser à chaque clic sur le sol ; Échap ou clic droit pour arrêter |
| Clic sur un objet | le choisir (ses propriétés à droite) |
| Glisser un objet | le déplacer |
| Glisser ailleurs, molette, bouton du milieu, ZQSD | la caméra, comme au jeu |
| Suppr / Ctrl+D | supprimer / dupliquer l'objet choisi |
| Ctrl+Z / Ctrl+Maj+Z | annuler / rétablir |
| Ctrl+S | enregistrer |

Le panneau de droite liste les objets du fichier (un clic y centre la vue) et les propriétés de l'objet choisi : position, membres d'un groupe (le premier commande), rayon dégagé, type et carburant d'un aéronef, rayon et stocks d'un dépôt. Un identifiant inconnu du catalogue du serveur est marqué ⚠.

## Le fichier

- **Source de vérité** : le fichier TOML, relu et réécrit par `toml_edit`, qui garde les commentaires, l'ordre et la mise en forme. L'éditeur ne touche que les entrées `[[scenario.groupes]]`, `[[scenario.aeronefs]]` et `[[scenario.depots]]` qu'on modifie ; un objet ajouté se place après le dernier de son genre ; supprimer un objet supprime aussi le commentaire qui le précède. Le reste (graine, zombies, stocks des lieux) passe tel quel ; les zones `tiles_actives` (bleu) et `sans_zombie` (vert) sont affichées.
- Un fichier absent part d'un scénario vide (graine, zombies comme la partie officielle, aucune tile active), écrit au premier enregistrement.
- Coordonnées écrites au décimètre, dans la projection de la zone (Lambert-93 en métropole), comme le serveur les lit.
- Enregistrement d'un seul coup (fichier voisin puis renommage). Si le fichier a changé sur le disque depuis sa lecture, l'éditeur demande : relire, écraser ou annuler.
- La validation reste celle du serveur (`beta1-server --check`).

## Limites

- **Aperçu des groupes** : le serveur pose chaque membre sur une case de 2 m praticable à pied, hors de l'eau, en anneaux autour du point, à l'écart des véhicules ; l'éditeur suit le même ordre sans connaître le terrain praticable. Sur un sol dégagé, l'aperçu est exact ; près de l'eau ou d'un bâtiment, le serveur décale les membres.
- Pas encore de cap (orientation) ni de constructions bâties au départ : ils demandent une évolution du format du scénario (`beta1-common`, serveur), prévue.
- Pas de monuments : ce sont des surcharges des tiles (B-02), pas encore codées.
- Fermer la fenêtre ne demande pas d'enregistrer : la barre du haut indique « modifié ».

## Code

| Module | Rôle |
|---|---|
| `document` | fichier du scénario : lecture, objets, ajout, déplacement, modification, suppression sans perte (logique pure, testée) |
| `historique` | annuler et rétablir par instantanés du texte ; un glisser compte une fois (logique pure, testée) |
| `placement` | places des membres d'un groupe dans l'ordre du serveur, objet sous le curseur (logique pure, testée) |
| `app` | plugin Bevy : interface egui, souris, dessin (modèles du client, traits), enregistrement |

Le client fournit l'application (`beta1_client::hote::application(Mode::Editeur)`) et son API (`beta1_client::hote`). Il est épinglé par le SHA d'un commit de son `main` (par son tag quand une release du client le publie) ; `beta1-common` est épinglé sur **le même tag** que celui du client, dont le fingerprint doit être celui du serveur. Un changement de protocole se suit donc ici aussi, sans release de l'éditeur.

## Publication

Sur un tag `v*`, la CI construit le binaire, l'archive avec la licence et ce README, la signe (cosign sans clé), atteste sa provenance et la publie en release (workflow `binaire` de [.github](https://github.com/labatailledefrance/.github)) ; le site la propose au téléchargement. Une nouvelle version du protocole (fingerprint de `beta1-common`) demande une nouvelle version de l'éditeur, publiée avec celle du client.

Règles : [CONTRIBUTING.md](https://github.com/labatailledefrance/.github/blob/main/CONTRIBUTING.md). Licence : AGPL-3.0-or-later ; les polices intégrées d'egui gardent les leurs (OFL-1.1, Ubuntu Font Licence, MIT).
