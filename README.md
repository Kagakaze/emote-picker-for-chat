# Emote picker for chat (`react-picker`)

Un petit sélecteur de réactions ultra-léger façon menu d'emojis Discord, pensé en priorité pour **Linux / Hyprland** (et compatible **Windows**).

- **0 Mo en arrière-plan** : s'ouvre, filtre instantanément, copie/colle et se ferme.
- **Recherche floue ultra-rapide** (`nucleo-matcher`) dans `~/Images/React` (ou `~/Pictures/React` / `%USERPROFILE%\Pictures\React`), y compris dans les sous-dossiers.
- **Images, GIFs et vidéos** : copie le fichier en `text/uri-list` (Linux) ou `CF_HDROP` (Windows) pour préserver les animations GIF et permettre d'envoyer des vidéos dans Discord, etc.
- **Collage automatique** : `Entrée` copie + envoie `Ctrl+V` dans le chat précédent ; `Shift+Entrée` copie seulement ; `Échap` ferme.

## Compilation sur Linux (Hyprland)

```bash
cargo build --release
cp target/release/react-picker ~/.local/bin/
```

Dépendances runtime recommandées :
- **`wl-clipboard`** (requis sur Wayland pour `wl-copy` persistant)
- **`hyprctl`** (déjà inclus avec Hyprland pour `Ctrl+V` automatique) ou **`wtype`** en fallback sur d'autres compositeurs wlroots
- **`ffmpegthumbnailer`** ou **`ffmpeg`** (optionnel, pour générer et mettre en cache les miniatures vidéo dans `~/.cache/react-picker/thumbs/`)
- *(Fallback X11 : `xclip` + `xdotool`)*

## Intégration `hyprland.conf`

```ini
# Raccourci pour ouvrir le sélecteur (adapte selon tes goûts)
bind = SUPER, E, exec, ~/.local/bin/react-picker

# Fenêtre flottante centrée et épinglée (syntaxe windowrulev2)
windowrulev2 = float, class:^(react-picker)$
windowrulev2 = center, class:^(react-picker)$
windowrulev2 = pin, class:^(react-picker)$
windowrulev2 = size 464 420, class:^(react-picker)$
windowrulev2 = stayfocused, class:^(react-picker)$
```

> Si tu utilises une version récente d'Hyprland qui utilise la nouvelle syntaxe `windowrule`, adapte simplement `class:^(react-picker)$` vers la syntaxe de ta config.

## Thème dynamique Noctalia

`react-picker` charge automatiquement ses couleurs à chaque lancement dans cet ordre :
1. `--theme <FICHIER.json>` (si fourni en CLI)
2. `~/.config/react-picker/theme.json` (généré par un template utilisateur Noctalia)
3. `~/.config/noctalia/colors.json` (format 1 `mPrimary`/`mSurface` **ou** format 2 `dark`/`light` snake_case)
4. `~/.cache/noctalia/colors.json` (cache généré par Noctalia v5+)
5. `~/.cache/matugen/colors.json` (sortie JSON imbriquée de Matugen)
6. Palette sombre façon Discord par défaut si aucun fichier n'est trouvé

Pour synchroniser automatiquement avec Noctalia à chaque changement de thème / fond d'écran :
1. Copie [contrib/noctalia/react-picker.json.template](contrib/noctalia/react-picker.json.template) vers `~/.config/noctalia/templates/react-picker.json.template`.
2. Ajoute dans `~/.config/noctalia/user-templates.toml` :

```toml
[templates.react_picker]
input_path = "~/.config/noctalia/templates/react-picker.json.template"
output_path = "~/.config/react-picker/theme.json"
```

*(Ou selon ta version de Noctalia, `[theme.templates.user.react_picker]` avec `output_path = ["$XDG_CONFIG_HOME/react-picker/theme.json"]`.)*

## Options CLI

```text
react-picker [--dir <DOSSIER>] [--theme <JSON>] [--no-paste]
```

- `--dir <DOSSIER>` : utilise un autre dossier que `<Images>/React` (créé automatiquement au premier lancement s'il n'existe pas).
- `--theme <JSON>` : charge un fichier JSON Noctalia spécifique.
- `--no-paste` : copie uniquement dans le presse-papier sans envoyer `Ctrl+V`.

## Compilation sur Windows (secondaire)

```powershell
cargo build --release
```

Le binaire sera dans `target\release\react-picker.exe`.
