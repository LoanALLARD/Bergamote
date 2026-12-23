#!/usr/bin/env bash
# Test de bout en bout de l'app Linux sous un serveur X virtuel : démarrage, geste (glisser puis
# Maj), affichage du camembert, dépôt sur une part, fichier produit ; puis l'écran « Redimensionner »
# (cadre tiré à la souris, largeur tapée). À lancer dans le conteneur
# de développement ou sur un runner Ubuntu :
#
#   linux/scripts/docker.sh scripts/smoke-test.sh
#
# Les captures d'écran et les journaux vont dans linux/dist/smoke/.
set -uo pipefail
cd "$(dirname "$0")/.."
OUT="$PWD/dist/${BERGAMOTE_TEST_OUT:-smoke}"
WORK="$(mktemp -d)"
rm -rf "$OUT" && mkdir -p "$OUT"

cargo build --quiet --bin bergamote --example drag_source || exit 1
BIN="${CARGO_TARGET_DIR:-target}/debug"

export DISPLAY=:99 XDG_CONFIG_HOME="$WORK/config" XDG_CACHE_HOME="$WORK/cache" LANG="${BERGAMOTE_TEST_LANG:-fr_FR.UTF-8}" BERGAMOTE_DEBUG=1 GDK_BACKEND=x11
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
sleep 1
openbox >/dev/null 2>&1 &
# Un compositeur : sans lui, pas de fenêtre transparente. BERGAMOTE_TEST_NO_COMPOSITOR=1 teste le
# repli (fenêtre découpée en disque, parts courantes en attendant les fichiers).
[ -n "${BERGAMOTE_TEST_NO_COMPOSITOR:-}" ] || picom --backend xrender >/dev/null 2>&1 &
sleep 1

convert -size 400x300 gradient:blue-yellow "$WORK/photo.png"
mkdir -p "$WORK/files"
convert -size 300x200 gradient:red-white "$WORK/files/scan.png"
mkdir -p "$WORK/films" && cp ../tests/media/portrait.mov "$WORK/films/clip.mov"

# Mises à jour : un GitHub de remplacement, sur cette machine, annonce une version 9.9.9 ; un
# navigateur de remplacement note l'adresse qu'on lui demande d'ouvrir.
mkdir -p "$WORK/github" "$WORK/data/applications" "$XDG_CONFIG_HOME"
releases="https://github.com/LoanALLARD/Bergamote/releases"
archive="bergamote-9.9.9-linux-$(uname -m).tar.gz"
echo "{\"tag_name\":\"v9.9.9\",\"assets\":[{\"name\":\"$archive\",\"browser_download_url\":\"$releases/download/v9.9.9/$archive\"}]}" > "$WORK/github/latest.json"
python3 -m http.server 8099 --bind 127.0.0.1 --directory "$WORK/github" >/dev/null 2> "$OUT/github.log" &
github=$!
for attempt in $(seq 1 50); do (: > /dev/tcp/127.0.0.1/8099) 2>/dev/null && break; sleep 0.1; done
export BERGAMOTE_UPDATE_URL=http://127.0.0.1:8099/latest.json XDG_DATA_HOME="$WORK/data"
printf '#!/bin/sh\necho "$1" > "%s"\n' "$OUT/opened-url.txt" > "$WORK/browser" && chmod +x "$WORK/browser"
printf '[Desktop Entry]\nType=Application\nName=Browser\nExec=%s %%u\nMimeType=x-scheme-handler/https;\n' "$WORK/browser" > "$XDG_DATA_HOME/applications/browser.desktop"
printf '[Default Applications]\nx-scheme-handler/https=browser.desktop\n' > "$XDG_CONFIG_HOME/mimeapps.list"

dbus-run-session -- bash -s <<INNER
# Attendre ce dont on a besoin, plutôt qu'une durée fixe : le test tient aussi sur une machine lente.
# find_window --name|--class <motif> : la fenêtre, dès qu'elle est à l'écran.
find_window() { for attempt in \$(seq 1 100); do found=\$(xdotool search --onlyvisible "\$1" "\$2" 2>/dev/null | tail -n 1); [ -n "\$found" ] && { echo "\$found"; return; }; sleep 0.2; done; }
# logged <texte> : jusqu'à ce que l'app l'ait écrit dans son journal.
logged() { for attempt in \$(seq 1 100); do grep -qe "\$1" "$OUT/bergamote.log" && return; sleep 0.2; done; }
"$BIN/bergamote" --background 2> "$OUT/bergamote.log" &
"$BIN/examples/drag_source" "$WORK/photo.png" 2> "$OUT/drag_source.log" &
logged "démarrée"
window=\$(find_window --name "Source de glisser")
xdotool windowmove "\$window" 60 60
sleep 0.5

# Appui dans la source, puis glisser pas à pas vers le milieu de l'écran.
xdotool mousemove 200 180 mousedown 1
for step in \$(seq 1 20); do xdotool mousemove \$((200 + step * 22)) \$((180 + step * 11)); sleep 0.03; done
sleep 0.4
import -window root "$OUT/1-dragging.png"

# Taper Maj : le camembert de conversion s'ouvre sous le curseur (640, 400).
xdotool keydown shift; sleep 0.15; xdotool keyup shift
sleep 0.3
xdotool mousemove 642 401; sleep 0.2; xdotool mousemove 640 400
sleep 0.8
import -window root "$OUT/2-wheel.png"

# Vers la première part (en haut), puis lâcher.
for step in \$(seq 1 11); do xdotool mousemove 640 \$((400 - step * 10)); sleep 0.03; done
sleep 0.4
import -window root "$OUT/3-slice.png"
xdotool mouseup 1
sleep 0.6
import -window root "$OUT/4-result.png"
sleep 2
xdotool mousemove 900 600 # le camembert est refermé
sleep 0.3
import -window root "$OUT/5-after.png"

# Relancer l'app pendant qu'elle tourne ouvre ses réglages.
"$BIN/bergamote" 2>> "$OUT/bergamote.log"
find_window --name "Réglages de Bergamote" > "$OUT/settings-window.txt"
sleep 0.8
import -window root "$OUT/6-settings.png"
# Les clics sont repérés par rapport à la fenêtre des réglages : le gestionnaire de fenêtres la
# place où il veut.
settings=\$(head -n 1 "$OUT/settings-window.txt")

# Cocher « Lancer Bergamote à l'ouverture de session » : l'entrée de démarrage est créée.
xdotool mousemove --window "\$settings" 34 199 click 1
sleep 0.5
cp "$XDG_CONFIG_HOME/autostart/bergamote.desktop" "$OUT/autostart.desktop" 2>/dev/null || true

# Passer la langue à « English » : la fenêtre se reconstruit en anglais.
xdotool mousemove --window "\$settings" 359 239 click 1
sleep 0.6
xdotool key Down Down Return
find_window --name "Bergamote Settings" > "$OUT/settings-english.txt"
sleep 0.8
import -window root "$OUT/7-settings-english.png"

# « Update to 9.9.9 » ouvre le téléchargement dans le navigateur.
settings=\$(head -n 1 "$OUT/settings-english.txt")
xdotool mousemove --window "\$settings" 380 310 click 1
sleep 1

# Second glisser, depuis un vrai gestionnaire de fichiers (PCManFM, une autre bibliothèque
# d'interface que la nôtre), avec Ctrl : le camembert d'outils, puis la part « Resize » (à droite,
# un peu vers le haut). L'app est maintenant en anglais.
xdotool key alt+F4 # referme les réglages
sleep 0.5
pkill -f drag_source
pcmanfm --no-desktop "$WORK/files" >/dev/null 2>&1 &
manager=\$(find_window --class pcmanfm)
sleep 1.5
xdotool windowsize "\$manager" 520 420
xdotool windowmove "\$manager" 40 40
sleep 1
xdotool mousemove 243 157 mousedown 1
for step in \$(seq 1 20); do xdotool mousemove \$((243 + step * 20)) \$((157 + step * 12)); sleep 0.03; done
sleep 0.4
xdotool keydown ctrl; sleep 0.15; xdotool keyup ctrl
sleep 0.3
xdotool mousemove 645 398; sleep 0.2; xdotool mousemove 643 397
sleep 0.8
import -window root "$OUT/5b-tools-wheel.png"
for step in \$(seq 1 11); do xdotool mousemove \$((643 + step * 10)) \$((397 - step * 3)); sleep 0.03; done
sleep 0.4
import -window root "$OUT/5c-tools-slice.png"
xdotool mouseup 1
logged "éditeur : resize"
sleep 1
pkill pcmanfm
sleep 0.5

# Pas de taille toute faite : l'écran « Resize » s'ouvre, avec l'image (300 × 200) et son cadre.
# (Son titre contient des guillemets typographiques, que xdotool ne sait pas chercher : c'est la
# seule fenêtre visible de l'app.)
xdotool search --onlyvisible --class bergamote > "$OUT/editor-window.txt" || true
editor=\$(head -n 1 "$OUT/editor-window.txt")
import -window root "$OUT/5d-editor.png"
eval "\$(xdotool getwindowgeometry --shell "\$editor")"
# Tirer la poignée du bord droit jusqu'au milieu de l'image : le cadre garde la moitié gauche.
# L'aperçu (560 × 360) est centré dans la fenêtre ; l'image y occupe 504 × 336.
xdotool mousemove --window "\$editor" \$((WIDTH / 2 + 252)) 200
sleep 0.2
xdotool mousedown 1
for step in \$(seq 1 12); do xdotool mousemove --window "\$editor" \$((WIDTH / 2 + 252 - step * 21)) 200; sleep 0.03; done
sleep 0.2
xdotool mouseup 1
sleep 0.4
import -window root "$OUT/5e-editor-frame.png"
# Taper la largeur voulue (le champ a le clavier dès l'ouverture), puis valider.
xdotool type 75
sleep 0.5
import -window root "$OUT/5f-editor-size.png"
xdotool key Return
sleep 1
import -window root "$OUT/5g-editor-done.png"
sleep 2
xdotool search --onlyvisible --class bergamote > "$OUT/editor-after.txt" || true
import -window root "$OUT/8-after.png"

# Une vidéo, avec Ctrl : « Compress » est seule sur la roue ; la fenêtre d'avancement prend le
# relais, sans prendre le clavier à la fenêtre où l'on travaille.
"$BIN/examples/drag_source" "$WORK/films/clip.mov" 2>> "$OUT/drag_source.log" &
window=\$(find_window --name "Source de glisser")
xdotool windowmove "\$window" 60 60
sleep 0.5
xdotool mousemove 200 180 mousedown 1
for step in \$(seq 1 20); do xdotool mousemove \$((200 + step * 22)) \$((180 + step * 11)); sleep 0.03; done
sleep 0.4
xdotool keydown ctrl; sleep 0.15; xdotool keyup ctrl
sleep 0.3
xdotool mousemove 642 401; sleep 0.2; xdotool mousemove 640 400
sleep 0.8
for step in \$(seq 1 11); do xdotool mousemove 640 \$((400 - step * 10)); sleep 0.03; done
sleep 0.4
import -window root "$OUT/9-video-wheel.png"
xdotool getactivewindow > "$OUT/focus-before.txt"
xdotool mouseup 1
sleep 0.8
import -window root "$OUT/9b-video-progress.png"
xdotool search --onlyvisible --class bergamote > "$OUT/progress-window.txt" || true
xdotool getactivewindow > "$OUT/focus-during.txt"
for attempt in \$(seq 1 40); do grep -q "→" "$OUT/bergamote.log" && break; sleep 0.25; done
sleep 0.5
import -window root "$OUT/9c-video-done.png"
sleep 6
xdotool search --onlyvisible --class bergamote > "$OUT/progress-after.txt" || true
INNER

status=0
check() { if grep -q "$1" "$OUT/bergamote.log"; then echo "ok    $2"; else echo "ÉCHEC $2"; status=1; fi; }
check "démarrée" "l'app démarre"
check "geste : Conversion" "le geste est détecté"
check "parts : convert_images:jpeg" "le camembert reçoit le fichier glissé"
check "action : convert_images:jpeg" "le dépôt lance la conversion"
check "résultat : 1 fichier créé" "la conversion aboutit"
if [ -s "$OUT/settings-window.txt" ]; then echo "ok    relancer l'app ouvre les réglages"; else echo "ÉCHEC pas de fenêtre de réglages"; status=1; fi
if grep -q -- "--background" "$OUT/autostart.desktop" 2>/dev/null; then echo "ok    le réglage crée l'entrée de démarrage automatique"; else echo "ÉCHEC pas d'entrée de démarrage automatique"; status=1; fi
if [ -s "$OUT/settings-english.txt" ]; then echo "ok    changer de langue s'applique tout de suite"; else echo "ÉCHEC la fenêtre n'est pas passée en anglais"; status=1; fi
check "mise à jour : UpToDate ; proposée : 9.9.9" "la version annoncée par GitHub est détectée"
if [ "$(cat "$OUT/opened-url.txt" 2>/dev/null)" = "$releases/download/v9.9.9/$archive" ]; then echo "ok    « Update to 9.9.9 » ouvre le téléchargement dans le navigateur"; else echo "ÉCHEC le bouton de mise à jour n'ouvre pas le téléchargement"; status=1; fi
if [ "$(grep -c "GET" "$OUT/github.log")" = 1 ]; then echo "ok    une seule requête est partie"; else echo "ÉCHEC nombre de requêtes inattendu"; cat "$OUT/github.log"; status=1; fi
check "geste : Tools" "depuis un gestionnaire de fichiers, Ctrl ouvre le camembert d'outils"
check "parts : compress, resize, strip_metadata" "le camembert d'outils propose de redimensionner"
check "éditeur : resize pour 1 fichier" "le dépôt sur « Resize » ouvre l'écran de redimensionnement au lieu de convertir"
if [ -s "$OUT/editor-window.txt" ]; then echo "ok    l'écran de redimensionnement est à l'écran"; else echo "ÉCHEC pas d'écran de redimensionnement"; status=1; fi
check "action : resize \[75x100\]" "le cadre tiré à la souris et la largeur tapée donnent la taille attendue"
check "résultat : 1 file created" "le résultat est annoncé en anglais"
if [ "$(identify -format '%wx%h' "$WORK/files/scan (75x100).png" 2>/dev/null)" = "75x100" ]; then echo "ok    scan (75x100).png est créé à côté de l'original, recadré puis réduit"; else echo "ÉCHEC scan (75x100).png absent ou à la mauvaise taille"; ls "$WORK/files"; status=1; fi
if [ ! -s "$OUT/editor-after.txt" ]; then echo "ok    l'écran se referme une fois le fichier créé"; else echo "ÉCHEC l'écran de redimensionnement est resté ouvert"; status=1; fi
check "parts : compress$" "une vidéo n'a que « Compress » sur sa roue"
check "action : compress \[medium\]" "le dépôt lance la compression au niveau par défaut"
if [ -s "$OUT/progress-window.txt" ]; then echo "ok    une fenêtre montre l'avancement"; else echo "ÉCHEC pas de fenêtre d'avancement"; status=1; fi
if cmp -s "$OUT/focus-before.txt" "$OUT/focus-during.txt"; then echo "ok    elle ne prend pas le clavier"; else echo "ÉCHEC la fenêtre d'avancement a pris le clavier"; status=1; fi
check "résultat : 1 file created next to the original · .* → " "le résultat dit ce qui a été gagné"
if [ "$(ffprobe -v error -select_streams v -show_entries stream=codec_name,width,height -of csv=p=0 "$WORK/films/clip (compressed).mp4" 2>/dev/null)" = "h264,720,1280" ]; then echo "ok    clip (compressed).mp4 est créé à côté de l'original, à l'endroit"; else echo "ÉCHEC vidéo compressée absente ou inattendue"; ls -la "$WORK/films"; status=1; fi
if [ ! -s "$OUT/progress-after.txt" ]; then echo "ok    la fenêtre se referme toute seule"; else echo "ÉCHEC la fenêtre d'avancement est restée ouverte"; status=1; fi
if [ -s "$WORK/photo.jpeg" ]; then echo "ok    photo.jpeg est créé à côté de l'original"; else echo "ÉCHEC photo.jpeg absent"; status=1; fi
[ "$status" -eq 0 ] || { echo "--- journal ---"; cat "$OUT/bergamote.log" "$OUT/drag_source.log"; }
pkill -f "$BIN/bergamote" 2>/dev/null; pkill Xvfb 2>/dev/null; kill "$github" 2>/dev/null
exit "$status"
