# executer-kde

La boîte « Exécuter » de Windows pour KDE Plasma. [English version](README.md)

<p align="center"><img src="docs/chemin.png" width="500" alt="La barre avec un chemin de fichier"><br><img src="docs/suite.png" width="500" alt="La barre complète une commande en gris"><br><img src="docs/introuvable.png" width="500" alt="Cadre rouge quand le chemin n'existe pas"></p>

Meta+R, coller, Entrée.

- Un dossier s'ouvre dans Dolphin, un fichier dans son appli, un lien dans le navigateur.
- Une commande part en fond. Ctrl+Entrée la lance dans Konsole, Maj+Entrée avec sudo.
- Un chemin ou un lien déjà dans le presse-papiers est mis et sélectionné.
- → accepte la suite en gris, ↑ et ↓ remontent l'historique.
- Introuvable : le cadre devient rouge et tremble.
- Elle nettoie ce qu'on colle : guillemets, puce, point final, `! ` devant une commande.

Écrite en Rust, elle se dessine elle-même sur une surface Wayland (layer-shell). Rien ne reste en fond : une ouverture coûte 15 à 25 ms de processeur et 6 Mo sur mon portable.

## Installer

**Télécharger :** [dernière version](https://github.com/glime32/executer-kde/releases/latest), déjà compilé pour Linux x86-64.

```sh
git clone https://github.com/glime32/executer-kde
cd executer-kde
sh tools/installer.sh
```

Il faut Rust, Plasma 6 sous Wayland et Konsole. Spectacle se sert de Meta+R pour filmer une zone : le script lui prend cette touche et lui laisse Meta+Maj+R. `sh tools/installer.sh --retirer` remet tout comme avant.

## Calculs

`executer --calculs oui` les allume, ils sont éteints au départ. Taper `2^16`, `150 + 20%`, `3h25 en min` ou `12 km/h en m/s` : le résultat s'affiche à la suite, Entrée le copie. Un fichier ou un programme du même nom passe avant.

## Ses propres mots

`~/.config/executer/mots` contient des raccourcis, un par ligne : `notes = kate ~/Documents/notes.txt`. Une commande qui commence par `!` s'ouvre dans Konsole.

`executer --quoi LIGNE` dit ce qu'il ferait d'une ligne, sans rien lancer. `cargo test` lance les 31 essais. Le cadre prend la couleur de sélection du thème de KDE.
