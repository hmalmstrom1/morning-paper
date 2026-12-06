# morning-paper

COSMIC desktop RSS reader: a libcosmic app (`morning-paper`) plus a panel
applet (`morning-paper-applet`) sharing one library crate and one SQLite
database.

## Layout

- `src/lib.rs` — library root (`#![allow(clippy::missing_errors_doc)]`)
- `src/main.rs` — reader app entry point (`cosmic::app::run`)
- `src/bin/morning-paper-applet.rs` — applet entry (`cosmic::applet::run`)
- `src/models.rs` — `CatalogFeed`, `Subscription`, `Article`, `ReadingMode`,
  `ReadingThemeName` (serde-derived for cosmic-config)
- `src/normalize.rs` — URL normalization used for dedupe (`UNIQUE normalized_url`)
- `src/db.rs` — rusqlite layer (WAL, migrations via `meta.schema_version`)
- `src/catalog/` — crawlers: `awesome_rss` (GitHub tree API + OPML),
  `infobubble` (YAML catalog), `all_about_rss` (best-effort markdown scrape)
- `src/fetch.rs` — conditional GET (ETag/If-Modified-Since) + feed-rs parsing;
  `discover_feed_url` scans page HTML for `<link>` feed advertisements
- `src/refresh.rs` — background refresh loop over enabled subscriptions;
  `add_feed` is the manual subscribe path (fetch → link-discovery fallback →
  upsert a `manual`-source catalog row → subscribe → insert articles)
- `src/config.rs` — `Settings` persisted via `CosmicConfigEntry` derive
- `src/themes.rs` — reader-pane palettes (Light/Dark/Sepia/Newspaper/Book/
  Slate/System/Custom); `unreadable_literal` allowed for `0xRRGGBB` constants
- `src/app/` — app pages: `discover`, `feeds`, `reader`, `settings`
- `src/applet/` — COSMIC panel applet: badge, popup (`app_popup` surface
  action), refresh tick — UI only; backend lives in `src/status.rs`
- `src/status.rs` — shared applet backend (`StatusData`, `load_status`,
  `mark_all_read`, `refresh`, `open_article` honoring
  `open_applet_links_in_app`, `notify_new`) used by the COSMIC applet and
  the `morning-paper-status` CLI
- `src/bin/morning-paper-status.rs` — CLI backend for DE-native frontends
  (JSON status out, actions in); consumed by:
- `resources/kde/` — Plasma 6 plasmoid (QML + `plasma5support` executable
  DataSource); install via `just install-kde-applet` (kpackagetool6)
- `resources/gnome/` — GNOME Shell extension (GJS, shell 45+); install via
  `just install-gnome-extension`

## Commands

- Build: `cargo build` (debug) / `cargo build --release`
- Run app: `cargo run --bin morning-paper`
- Run applet: `cargo run --bin morning-paper-applet` (only integrates under
  a COSMIC session; on other desktops it just makes a layer-shell surface)
- Test: `cargo test` — unit tests for normalize, db, catalog parsers, fetch
- Live network tests (ignored by default):
  `cargo test --test live_catalog -- --ignored`
- Lint: `cargo clippy --all-targets -- -W clippy::pedantic` (must stay clean)
- Install (requires `just`): `cargo build --release && just install`
  installs binaries + desktop entries + icon + metainfo under `/usr`;
  override with `just rootdir=~/.local prefix= install`

## Notes

- libcosmic is pinned to git master (`pop-os/libcosmic`) — this fork's iced
  requires `widget::column::with_capacity(n)`/`row::with_capacity(n)` instead
  of `column()`/`row()`, and text coloring uses `.class(color)` not `.color()`.
- `cosmic::widget::markdown` needs the `markdown` cargo feature.
- Config watching uses `cosmic_config::config_subscription`; the
  `CosmicConfigEntry` trait must be imported to call `Settings::VERSION`.
- Applet panel view: icon must be built via `widget::icon(handle)` +
  `.width/.height` (suggested_size) + `theme::Svg::custom` tint, and the
  whole view wrapped in `core.applet.autosize_window` or the panel
  allocates a too-wide surface. The unread badge overlays the *button*
  (`stack![button, chip]`) — an `Svg` as a `stack!` base layer inside the
  button does not render.
- `just install` goes to `/usr` but `~/.local/bin` may shadow it on PATH —
  the panel respawns `Exec=morning-paper-applet`, so a stale `~/.local`
  install wins. Keep installs in one place.
- App DB: `~/.local/share/morning-paper/morning-paper.db` (shared with applet).
- Outside COSMIC, `cosmic_config::dbus` watcher errors are expected noise.
- infobubble catalog (~108k feeds) dominates the catalog; all-about-rss
  yields few entries (its README is a tools directory — heuristic scrape).
