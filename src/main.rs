fn main() -> cosmic::iced::Result {
    env_logger::init();
    cosmic::app::run::<morning_paper::app::App>(cosmic::app::Settings::default(), ())
}
