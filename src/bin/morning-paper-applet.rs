fn main() -> cosmic::iced::Result {
    // See main.rs: silence cosmic-config DBus watcher spam off-COSMIC.
    env_logger::Builder::from_env(
        env_logger::Env::default()
            .default_filter_or("warn,cosmic_config::dbus=off"),
    )
    .init();
    cosmic::applet::run::<morning_paper::applet::Applet>(())
}
