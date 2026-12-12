# Themes

Themes are standalone JSON files in `src/krb_downloader/themes/`. The schema contains `name`, `appearance` (dark/light/system) and a `colors` object with background, surface, text, muted, accent, accent_hover and border values in #RRGGBB format.

The loader validates the schema and rejects path traversal. Dark and Light themes are included. Theme switching is available from the desktop toolbar without restarting.
