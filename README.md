# Morning Paper

An RSS reader and feed discovery tool for the [COSMIC](https://system76.com/cosmic/)
desktop, built on [libcosmic](https://github.com/pop-os/libcosmic). One Cargo
package produces two binaries — a reader application and a panel applet — that
share a library crate and a single SQLite database.

## Features

- **Feed discovery**: browsable catalog of ~109k feeds aggregated from
  [awesome-rss-feeds](https://github.com/plenaryapp/awesome-rss-feeds),
  [infobubble-support](https://github.com/wokenlex/infobubble-support), and
  [All About RSS](https://github.com/AboutRSS/ALL-about-RSS), normalized and
  deduplicated, filterable by region and topic
- **Reader**: Rich, Text, Raw, and Web reading modes. Web mode fetches the
  article URL and extracts readable content via
  [readabilityrs](https://github.com/nicoburns/readabilityrs) (a Mozilla
  Readability port), rendered as themed markdown
- **Unread tracking**: article lists hide read articles by default; pinning
  saves articles to a dedicated Pins section with local full-text search
- **Keyboard-driven**: fully navigable without a mouse — `Ctrl+1..3`/`,` for
  top-level nav, `j`/`k` for list and reader navigation, `Alt+Left`/`Right`
  for pane traversal, `Space`/`Shift+Space` to scroll, `Enter` to open, `q`
  to close. All bindings are rebindable in Settings
- **Panel applet**: unread-count badge and a popup with the latest headlines,
  refresh, and mark-all-read — installable in `cosmic-panel`
- **Configurable**: refresh interval, notifications, reading theme (8 presets
  plus custom colors), and an option to open applet headlines in the app
  itself rather than a browser

## Components

| Piece | Path | Role |
|---|---|---|
| App | `src/main.rs`, `src/app/` | Reader application (`morning-paper`): Discover, My Feeds, Pins, and Settings pages, plus the article reader |
| Applet | `src/bin/morning-paper-applet.rs`, `src/applet/` | Panel applet (`morning-paper-applet`): badge, popup, periodic refresh, notifications |
| Library | `src/lib.rs` and core modules | Shared by both binaries: `db` (rusqlite, WAL, migrations), `catalog` (crawlers), `fetch` (conditional GET + feed-rs), `refresh`, `config`, `models`, `normalize`, `themes`, `keybinds` |

Both binaries read the same database at
`~/.local/share/morning-paper/morning-paper.db` and the same cosmic-config
entries under `com.github.heathm.MorningPaper`.

## Build dependencies

- Rust toolchain (stable, edition 2024)
- `just` (for the install recipe — optional if you run `install` commands yourself)
- C toolchain and `pkgconf`/`pkg-config`
- `libexpat1-dev`, `libfontconfig1-dev`, `libfreetype6-dev`,
  `libxkbcommon-dev`, `libwayland-dev` (libcosmic's Wayland backend)
- `cmake` (some transitive crates use it)

No OpenSSL or sqlite3 development packages are needed — TLS is rustls and
SQLite is bundled.

## Runtime dependencies

- **App**: any Wayland session. It runs standalone on KDE/GNOME/etc., but
  matches the COSMIC theme best under a real COSMIC session. A D-Bus session
  is used for single-instance activation (`morning-paper --article <id>`
  forwards to a running window) and config watching. `xdg-open` is used to
  open links in a browser.
- **Applet**: requires a COSMIC session — it is a `cosmic-panel` applet
  (layer-shell surface anchored by the panel). Notifications go over the
  standard freedesktop notification bus via `notify-rust`.

## Install from source

```bash
cargo build --release

# System-wide (needs sudo):
sudo just install

# Or install into ~/.local (no sudo) — pick up by your session's app
# launcher and panel applet list:
just rootdir=~/.local prefix= install
```

This installs both binaries, the app/applet `.desktop` files, AppStream
metadata, and the icon. Uninstall with the matching `just uninstall`
invocation.

### Enabling the applet

Under COSMIC: Settings → Panel → Applets → enable "Morning Paper".

(The applet `.desktop` file declares `X-CosmicApplet=true`; the panel
discovers it from `share/applications`.)

### Running without installing

```bash
just run          # release app
just run-applet   # applet standalone (limited without a COSMIC panel)
cargo run --bin morning-paper
```

## Development

- `cargo clippy --all-targets -- -W clippy::pedantic` — kept at zero warnings
- `cargo test` — unit tests, plus two `#[ignore]`d live-network tests in
  `tests/live_catalog.rs` (run with `cargo test -- --ignored`)
- `just check` — the project's clippy recipe
- `just vendor` / `just build-vendored` — offline builds

See `AGENTS.md` for the module layout and libcosmic API notes.

## License

MPL-2.0
