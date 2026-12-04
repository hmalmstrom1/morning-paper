// Morning Paper — GNOME Shell extension.
// Thin frontend over the `morning-paper-status` CLI (which must be on PATH;
// installed by `just install`). Panel indicator shows the unread count and
// a menu with the latest unread headlines.

import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const CMD = 'morning-paper-status';
const POLL_SECONDS = 60;
const MAX_HEADLINES = 10;
const TITLE_MAX_CHARS = 60;

/** Run `morning-paper-status <args>`; resolves stdout, never throws. */
function spawnStatus(args) {
    return new Promise(resolve => {
        let proc;
        try {
            proc = Gio.Subprocess.new(
                [CMD, ...args],
                Gio.SubprocessFlags.STDOUT_PIPE |
                    Gio.SubprocessFlags.STDERR_SILENCE,
            );
        } catch (e) {
            console.error(`morning-paper: spawn failed: ${e.message}`);
            resolve(null);
            return;
        }
        proc.communicate_utf8_async(null, null, (p, res) => {
            try {
                const [, stdout] = p.communicate_utf8_finish(res);
                resolve(p.get_successful() ? stdout : null);
            } catch (e) {
                resolve(null);
            }
        });
    });
}

function truncate(text, max) {
    return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

export default class MorningPaperExtension extends Extension {
    enable() {
        this._indicator = new PanelMenu.Button(0.0, 'Morning Paper', false);

        const box = new St.BoxLayout({style_class: 'panel-status-menu-box'});
        this._icon = new St.Icon({
            icon_name: 'application-rss+xml-symbolic',
            style_class: 'system-status-icon',
        });
        this._label = new St.Label({text: '', y_align: Clutter.ActorAlign.CENTER});
        box.add_child(this._icon);
        box.add_child(this._label);
        this._indicator.add_child(box);

        this._headlines = new PopupMenu.PopupMenuSection();
        this._indicator.menu.addMenuItem(this._headlines);
        this._indicator.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        const refresh = new PopupMenu.PopupMenuItem('Refresh');
        refresh.connect('activate', () => {
            this._runAction('refresh');
        });
        this._indicator.menu.addMenuItem(refresh);

        const markAll = new PopupMenu.PopupMenuItem('Mark all read');
        markAll.connect('activate', () => {
            this._runAction('mark-all-read');
        });
        this._indicator.menu.addMenuItem(markAll);

        const openApp = new PopupMenu.PopupMenuItem('Open Morning Paper');
        openApp.connect('activate', () => {
            void spawnStatus(['open-app']);
        });
        this._indicator.menu.addMenuItem(openApp);

        Main.panel.addToStatusArea('morning-paper', this._indicator);

        this._timer = GLib.timeout_add_seconds(
            GLib.PRIORITY_DEFAULT,
            POLL_SECONDS,
            () => {
                void this._poll();
                return GLib.SOURCE_CONTINUE;
            },
        );
        // Refresh on menu open too, so the list is never stale.
        this._openId = this._indicator.menu.connect(
            'open-state-changed',
            (_menu, open) => {
                if (open)
                    void this._poll();
            },
        );
        void this._poll();
    }

    disable() {
        if (this._timer) {
            GLib.source_remove(this._timer);
            this._timer = null;
        }
        this._indicator?.destroy();
        this._indicator = null;
        this._headlines = null;
        this._label = null;
        this._icon = null;
        this._openId = null;
    }

    /** Action commands change state — re-poll once they finish. */
    _runAction(cmd) {
        void spawnStatus([cmd]).then(() => this._poll());
    }

    async _poll() {
        const out = await spawnStatus(['json']);
        if (!out)
            return; // helper missing or errored; keep last state
        let data;
        try {
            data = JSON.parse(out);
        } catch (e) {
            console.error(`morning-paper: bad status json: ${e.message}`);
            return;
        }

        const unread = data.unread ?? 0;
        if (this._label)
            this._label.text = unread > 0 ? ` ${unread}` : '';

        if (!this._headlines)
            return;
        this._headlines.removeAll();
        const latest = (data.latest ?? []).slice(0, MAX_HEADLINES);
        if (latest.length === 0) {
            this._headlines.addMenuItem(
                new PopupMenu.PopupMenuItem('All caught up', {reactive: false}),
            );
        }
        for (const a of latest) {
            const item = new PopupMenu.PopupMenuItem(
                truncate(`${a.feed_title} — ${a.title}`, TITLE_MAX_CHARS),
            );
            item.connect('activate', () => {
                this._runAction(`open ${a.id}`);
                this._indicator.menu.close();
            });
            this._headlines.addMenuItem(item);
        }
    }
}
