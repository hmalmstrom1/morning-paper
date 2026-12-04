fn main() -> cosmic::iced::Result {
    // On non-COSMIC sessions there is no cosmic-config DBus daemon, so its
    // watcher retries spam errors forever; silence that module by default
    // (RUST_LOG still overrides everything).
    env_logger::Builder::from_env(
        env_logger::Env::default()
            .default_filter_or("warn,cosmic_config::dbus=off"),
    )
    .init();

    // `--article <id>` — opened by the panel applet when "open links in
    // app" is enabled. Forwarded to a running instance over DBus.
    let mut flags = morning_paper::app::Flags::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--article"
            && let Some(id) = args.next().and_then(|s| s.parse::<i64>().ok())
        {
            flags.article_id = Some(id);
            flags.article_arg = Some(id.to_string());
        }
    }

    cosmic::app::run_single_instance::<morning_paper::app::App>(
        cosmic::app::Settings::default(),
        flags,
    )
}
