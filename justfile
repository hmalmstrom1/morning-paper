name := 'morning-paper'
applet_name := 'morning-paper-applet'
appid := 'com.github.heathm.MorningPaper'
appletid := 'com.github.heathm.MorningPaperApplet'

rootdir := ''
prefix := '/usr'

appdata := appid + '.metainfo.xml'
desktop := appid + '.desktop'
applet_desktop := appletid + '.desktop'

base-dir := absolute_path(clean(rootdir / prefix))
cargo-target-dir := env('CARGO_TARGET_DIR', 'target')
appdata-dst := base-dir / 'share' / 'appdata' / appdata
bin-dst := base-dir / 'bin' / name
applet-bin-dst := base-dir / 'bin' / applet_name
status-bin-dst := base-dir / 'bin' / 'morning-paper-status'
desktop-dst := base-dir / 'share' / 'applications' / desktop
applet-desktop-dst := base-dir / 'share' / 'applications' / applet_desktop
icon-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '.svg'
symbolic-icon-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '-symbolic.svg'

# Default recipe: release build
default: build-release

# Runs `cargo clean`
clean:
    cargo clean

# Removes vendored dependencies
clean-vendor:
    rm -rf .cargo vendor vendor.tar

# `cargo clean` and removes vendored dependencies
clean-dist: clean clean-vendor

# Compiles with debug profile
build-debug *args:
    cargo build {{args}}

# Compiles with release profile
build-release *args: (build-debug '--release' args)

# Compiles release profile with vendored dependencies
build-vendored *args: vendor-extract (build-release '--frozen --offline' args)

# Runs a clippy check
check *args:
    cargo clippy --all-features {{args}} -- -W clippy::pedantic

# Runs a clippy check with JSON message format
check-json: (check '--message-format=json')

# Run the application for testing purposes
run *args:
    env RUST_BACKTRACE=full cargo run --release --bin morning-paper {{args}}

# Run the applet standalone for testing
run-applet *args:
    env RUST_BACKTRACE=full cargo run --release --bin morning-paper-applet {{args}}

# Installs files
install:
    install -Dm0755 {{ cargo-target-dir / 'release' / name }} {{bin-dst}}
    install -Dm0755 {{ cargo-target-dir / 'release' / applet_name }} {{applet-bin-dst}}
    install -Dm0755 {{ cargo-target-dir / 'release' / 'morning-paper-status' }} {{status-bin-dst}}
    install -Dm0644 resources/{{desktop}} {{desktop-dst}}
    install -Dm0644 resources/{{applet_desktop}} {{applet-desktop-dst}}
    install -Dm0644 resources/{{appdata}} {{appdata-dst}}
    install -Dm0644 resources/icon.svg {{icon-dst}}
    install -Dm0644 resources/icon-symbolic.svg {{symbolic-icon-dst}}

# Uninstalls installed files
uninstall:
    rm {{bin-dst}} {{applet-bin-dst}} {{status-bin-dst}} {{desktop-dst}} {{applet-desktop-dst}} {{appdata-dst}} {{icon-dst}} {{symbolic-icon-dst}}

# Installs the KDE Plasma 6 widget (user-local; requires `morning-paper-status` on PATH)
install-kde-applet:
    kpackagetool6 --type Plasma/Applet --install resources/kde/com.github.heathm.MorningPaper || \
        kpackagetool6 --type Plasma/Applet --upgrade resources/kde/com.github.heathm.MorningPaper
    @echo "Add via right-click desktop/panel → Add or Manage Widgets → 'Morning Paper'"
    @echo "If the widget was already added, restart the shell to reload it: systemctl --user restart plasma-plasmashell"

# Installs the GNOME Shell extension (user-local)
install-gnome-extension:
    mkdir -p ~/.local/share/gnome-shell/extensions
    rm -rf ~/.local/share/gnome-shell/extensions/morning-paper@heathm.github
    cp -r resources/gnome/morning-paper@heathm.github ~/.local/share/gnome-shell/extensions/
    @echo "Restart the shell (log out/in), then: gnome-extensions enable morning-paper@heathm.github"

# Vendor dependencies locally
vendor:
    mkdir -p .cargo
    cargo vendor --sync Cargo.toml | head -n -1 > .cargo/config.toml
    echo 'directory = "vendor"' >> .cargo/config.toml
    tar -cf vendor.tar vendor
    rm -rf vendor

# Extracts vendored dependencies
vendor-extract:
    rm -rf vendor
    tar -xf vendor.tar
