fn main() -> cosmic::iced::Result {
    env_logger::init();
    cosmic::applet::run::<morning_paper::applet::Applet>(())
}
