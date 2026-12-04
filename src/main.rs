fn main() -> cosmic::iced::Result {
    env_logger::init();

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
