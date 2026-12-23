#!/bin/sh
# Installe executer dans ~/.local/bin et lui donne Meta+R. Spectacle gardait Meta+R en plus de
# Meta+Maj+R pour « enregistrer une zone » : il ne garde que Meta+Maj+R.
# sh tools/installer.sh            sh tools/installer.sh --retirer
set -e
dir=$(cd "$(dirname "$0")/.." && pwd)
bin="$HOME/.local/bin/executer"
desktop="$HOME/.local/share/applications/org.glime.executer.desktop"
kga="busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel"
META_R=268435538
META_MAJ_R=301989970
id='4 org.glime.executer.desktop _launch Exécuter Exécuter'

if [ "$1" = "--retirer" ]; then
    $kga setShortcutKeys 'asa(ai)u' $id 0 6 >/dev/null || true
    $kga unregister ss org.glime.executer.desktop _launch >/dev/null || true
    $kga setForeignShortcutKeys 'asa(ai)' 4 org.kde.spectacle.desktop RecordRegion Spectacle \
        "Démarrer / Arrêter l'enregistrement d'une zone" 2 1 $META_MAJ_R 1 $META_R
    rm -f "$bin" "$desktop"
    echo "executer retiré, Meta+R rendu à Spectacle"
    exit 0
fi

cd "$dir"
nice -n 19 cargo build --release --locked
mkdir -p "$(dirname "$bin")" "$(dirname "$desktop")"
install -m 755 target/release/executer "$bin.nouveau"
mv "$bin.nouveau" "$bin"
cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Exécuter
GenericName=Ouvrir un chemin, un lien ou une commande
Comment=Petite barre en bas à gauche : un dossier s'ouvre dans Dolphin, un fichier avec son appli
Exec=$bin
Icon=system-run
Categories=Utility;
Keywords=exécuter;executer;run;ouvrir;chemin;commande;
StartupNotify=false
X-KDE-Shortcuts=Meta+R
EOF
# the words are yours to edit: never overwritten
mots="${XDG_CONFIG_HOME:-$HOME/.config}/executer/mots"
if [ ! -e "$mots" ]; then
    mkdir -p "$(dirname "$mots")"
    cp tools/mots "$mots"
fi

$kga setForeignShortcutKeys 'asa(ai)' 4 org.kde.spectacle.desktop RecordRegion Spectacle \
    "Démarrer / Arrêter l'enregistrement d'une zone" 1 1 $META_MAJ_R
$kga doRegister as 4 org.glime.executer.desktop _launch Exécuter Exécuter
$kga setShortcutKeys 'asa(ai)u' 4 org.glime.executer.desktop _launch Exécuter Exécuter 1 1 $META_R 6 >/dev/null
echo "installé : $bin, Meta+R"
