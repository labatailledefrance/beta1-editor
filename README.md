# beta1-editor

Éditeur de scénario de **La Bataille de France** : on pose des soldats, des véhicules, des aéronefs, des constructions déjà bâties et des dépôts sur la carte en 3D, avec leur cap, et l'éditeur écrit le fichier TOML du scénario d'un mod (`mods/<mod>/scenarios/<nom>.toml` de [beta1-server](https://github.com/labatailledefrance/beta1-server)). Il se connecte au serveur du jeu, qui lui donne ce qu'on peut poser et les modèles 3D ; l'affichage est celui du [client](https://github.com/labatailledefrance/beta1-client), embarqué comme bibliothèque.

## Installer

Chaque version est publiée en release GitHub, signée (cosign) et attestée (provenance SLSA). Vérifier, puis lancer :

```
cosign verify-blob labatailledefrance-editeur-<version>-linux-x86_64.tar.gz \
  --bundle labatailledefrance-editeur-<version>-linux-x86_64.tar.gz.sigstore.json \
  --certificate-identity-regexp '^https://github\.com/labatailledefrance/\.github/\.github/workflows/binaire\.yml@.+$' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
gh attestation verify labatailledefrance-editeur-<version>-linux-x86_64.tar.gz --owner labatailledefrance
tar xzf labatailledefrance-editeur-<version>-linux-x86_64.tar.gz
./labatailledefrance-editeur/labatailledefrance-editeur mon-scenario.toml
```

Il faut un pilote Vulkan, une session Wayland ou X11 et ALSA (`libasound.so.2`). L'éditeur doit être de la même version que le serveur auquel il se connecte.

## Utilisation

```
labatailledefrance-editeur <scenario.toml>
```

Un fichier qui n'existe pas encore part d'un scénario vide, écrit au premier enregistrement. Le fichier est réécrit sans perte : commentaires, ordre et mise en forme sont gardés.

Une construction s'accroche à ses voisines comme au jeu (bout à bout, flanc contre flanc, ou dessus si elle s'empile). Elle passe en vermillon quand le serveur la refuserait au démarrage : sur l'eau ou un bâtiment, sans l'élément du dessous, ou sur une autre construction.

| Variable | Rôle |
|---|---|
| `LBDF_SERVEUR` | serveur de données (défaut `https://srv.labatailledefrance.fr`) |
| `LBDF_WS` | WebSocket du serveur de jeu (défaut : `/ws` sur le même hôte) |
| `LBDF_DEPART`, `LBDF_ASSETS`, `LBDF_CAPTURE`, `LBDF_PIXEL` | comme pour le client |

Sans réglage, la palette est celle de la partie officielle. Pour un mod qui ajoute des types, lancer un serveur local sur ce mod (`--mods`, `--scenario`) et pointer `LBDF_SERVEUR` et `LBDF_WS` dessus.

| Geste | Effet |
|---|---|
| Clic sur un type de la palette, puis sur le sol | le poser (Échap ou clic droit pour arrêter) |
| Glisser en posant une construction | poser à la chaîne : bout à bout le long de l'élément, ou flanc contre flanc en travers (les éléments refusés, en vermillon, ne sont pas posés) |
| Clic sur un objet / glisser un objet | le choisir / déplacer la sélection |
| Maj+clic, Maj+glisser, Ctrl+A | ajouter ou retirer un objet de la sélection, choisir ceux d'un rectangle, tout choisir |
| R, Maj+R | tourner l'objet choisi (plusieurs : le bloc, autour de son centre), ou celui qu'on pose, d'un seizième de tour |
| Alt en posant une construction | la poser sans l'accrocher à ses voisines |
| Glisser ailleurs, molette, bouton du milieu, ZQSD | la caméra |
| Suppr, Ctrl+D | supprimer, dupliquer la sélection |
| Ctrl+C, Ctrl+X, Ctrl+V | copier, couper la sélection ; la coller sous le curseur, disposition gardée |
| Ctrl+Z, Ctrl+Maj+Z, Ctrl+S | annuler, rétablir, enregistrer |
| Curseur « Heure » de la barre du haut | éclairer la scène à l'heure voulue (heure légale du territoire ; l'éclairage seulement) ; « Heure du serveur » reprend l'heure de la partie |

## Structure

```
src/
  main.rs         ligne de commande, ouverture du fichier
  app.rs          plugin Bevy : interface (egui), souris, dessin, enregistrement
  document.rs     fichier du scénario, lu et réécrit sans perte (toml_edit)
  historique.rs   annuler, rétablir
  placement.rs    places des membres d'un groupe, objet sous le curseur
```

## Compiler

```
cargo build --release
```

La chaîne Rust est fixée par `rust-toolchain.toml` ; il faut les en-têtes d'ALSA (`libasound2-dev`). Le client est épinglé par le tag de sa release, `beta1-common` sur le même tag que lui ; Bevy vient du même fork que pour le client (`[patch.crates-io]`).

Contribution : [CONTRIBUTING.md](https://github.com/labatailledefrance/.github/blob/main/CONTRIBUTING.md). Licence : AGPL-3.0-or-later ; les polices intégrées d'egui gardent les leurs (OFL-1.1, Ubuntu Font Licence, MIT).
