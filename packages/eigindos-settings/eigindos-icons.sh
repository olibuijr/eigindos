# EigindOS: COSMIC's icon lookup (freedesktop-icons THEMES LazyLock) caches the icon theme
# directories at first use, and ignores directories that do not exist yet. Seed the user and
# Flatpak hicolor directories before cosmic-session starts so apps installed later from Eigind
# Launcher or COSMIC Store show their icons without logging out and back in.
if [ -n "${HOME:-}" ] && [ -d "$HOME" ]; then
  index=/usr/share/icons/hicolor/index.theme
  for dir in \
    "$HOME/.local/share/icons/hicolor" \
    "$HOME/.local/share/flatpak/exports/share/icons/hicolor" \
    "$HOME/.local/share/applications" \
    "$HOME/.local/share/flatpak/exports/share/applications"
  do
    mkdir -p "$dir" 2>/dev/null || true
  done
  for dir in \
    "$HOME/.local/share/icons/hicolor" \
    "$HOME/.local/share/flatpak/exports/share/icons/hicolor"
  do
    if [ -d "$dir" ] && [ ! -e "$dir/index.theme" ] && [ -r "$index" ]; then
      cp "$index" "$dir/index.theme" 2>/dev/null || true
    fi
  done
fi
