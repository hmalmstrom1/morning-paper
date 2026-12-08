# Morning Paper — User Guide

Morning Paper is an RSS/Atom feed reader for the COSMIC desktop. It lets you
discover feeds from large public catalogs, subscribe with one click, read
articles in a clean reader with adjustable themes, and keep an eye on your
unread count from the panel applet.

This guide covers the main app, the panel applet, and all configurable
options.

## Getting around

The left sidebar has four pages:

- **Discover** — find and subscribe to feeds.
- **My Feeds** — your subscriptions and the article stream.
- **Pins** — articles you pinned for later.
- **Settings** — refresh, notifications, reading theme, catalog, and
  keyboard shortcuts.

## Discover

![Discover page](screenshot-catalog.png)

The Discover page browses a synced catalog of ~100k+ public feeds (from the
awesome-rss, infobubble, and all-about-rss catalogs).

- **Search field** — filter catalog feeds by title or URL.
- **Country / category dropdowns** — narrow the catalog by region and topic.
- **Re-sync catalog** — fetch the latest catalog data (also available in
  Settings).
- **Subscribe / Subscribed** — click **Subscribe** on a card to add the
  feed. A subscribed feed shows **Subscribed**; click it again to
  unsubscribe.
- **Manual feed** — paste a feed URL (or a plain website URL — the app
  scans the page's HTML for feed links) into the field at the top and click
  **Add feed**.

The catalog syncs automatically on first run; afterwards the last sync time
and feed count are shown in Settings, where you can re-sync.

## My Feeds

![My Feeds page](screenshot-articles-list.png)

Two panes: subscriptions on the left, articles on the right.

- **Feed list** — "All articles" shows the combined stream; selecting a feed
  filters to it. Unread counts appear as badges next to feeds that have
  unread items.
- **Unread only** toggle — show only unread articles in the list.
- **Refresh** — fetch new articles from all enabled feeds immediately.
- **Mark all read** — mark every article in the current view as read.
- **Trash icon** — shown when a feed is selected; asks for confirmation,
  then unsubscribes and removes the feed's articles.
- The status text next to Refresh reports how many new articles the last
  fetch found.
- Click an article to open it in the reader. The **star** on a row pins the
  article; read articles are dimmed.

## Reading an article

![Article reader](screenshot-article.png)

The reader toolbar (top right):

- **Back** — return to the article list.
- **Reading mode** dropdown — how article content is rendered:
  - **Rich** — feed content rendered as formatted markdown (headings,
    links, images, lists).
  - **Text** — plain text only.
  - **Raw** — the raw feed content, unprocessed.
  - **Web** — fetches the linked webpage and extracts the readable body.
- **Theme** dropdown — switch the reader palette on the fly (System, Light,
  Dark, Sepia, Newspaper, Book, Slate, Custom).
- **Star** — pin/unpin the article.
- **Mark read / Mark unread** — toggle the read state.
- **Open in browser** — open the article URL in your default browser
  (`o` key, or **Web view** with `v` for a one-time readability view).

Keyboard navigation works throughout: `j`/`k` move between articles,
`Space`/`Shift+Space` scroll the article, `q` closes the reader.

## Pins

![Pins page](screenshot-pinned.png)

Every pinned article lives here until you unpin it — handy as a read-later
queue. Use the search field to filter pinned articles by title, feed, or
content, and click the star to unpin.

## Settings

![Settings page](screenshot-settings.png)

**General**

- **Refresh interval (minutes)** — how often feeds are fetched in the
  background (default 30).
- **Desktop notifications for new articles** — notify when a refresh finds
  new items.
- **Applet links open in app (not browser)** — when on, clicking a headline
  in the panel applet opens it in the Morning Paper reader instead of your
  browser.
- **Default reading mode** — the mode used when opening an article (Rich,
  Text, Raw, Web).

**Reading theme**

- **Theme** — palette used by the reader pane. **Custom** reveals three
  fields for your own background, text, and accent colors (hex, e.g.
  `#faf6ee`).

**Feed catalog**

- Shows the catalog status (feed count and last sync time) and a
  **Sync now** button.

**Keyboard shortcuts**

Every shortcut is rebindable: click a binding, press the new key chord, and
it's saved (Esc cancels). **Reset shortcuts** restores the defaults below.

### Default shortcuts

| Action | Key |
|---|---|
| Go to Discover | `Ctrl+1` |
| Go to My Feeds | `Ctrl+2` |
| Go to Pins | `Ctrl+3` |
| Go to Settings | `Ctrl+,` |
| Refresh feeds | `F5` |
| Back | `Alt+Left` |
| Forward / open article | `Alt+Right` |
| Next article / move down | `J` |
| Previous article / move up | `K` |
| Pin / unpin article | `P` |
| Toggle read / unread | `U` |
| Open article in browser | `O` |
| Web view (one-time, readability) | `V` |
| Close article / back to list | `Q` |
| Open selected article | `Enter` |
| Scroll down / up in article | `Space` / `Shift+Space` |
| Jump to search | `Ctrl+F` |

## Panel applet

The `morning-paper-applet` shows an icon in the COSMIC panel with the unread
count as a corner badge. Click it for a popup listing the latest unread
headlines, plus buttons to **Refresh**, **Mark all read**, and **Open
Morning Paper**. When desktop notifications are enabled, new articles found
by background refreshes trigger a notification.

Equivalent frontends exist for other desktops: a KDE Plasma 6 plasmoid
(`just install-kde-applet`) and a GNOME Shell extension
(`just install-gnome-extension`), both driven by the `morning-paper-status`
CLI.

## Data files

- Articles, subscriptions, and catalog: `~/.local/share/morning-paper/morning-paper.db`
- Settings and keybinds: COSMIC config under `~/.config/cosmic/com.github.heathm.MorningPaper/`
