//! `morning-paper-status` — machine-facing CLI backend for DE-native
//! frontends (KDE plasmoid, GNOME Shell extension, shell scripts).
//!
//! Subcommands:
//!   json              `{"unread":N,"latest":[{id,title,feed_title,url},...]}`
//!   unread            bare unread count
//!   interval          refresh interval in seconds (0 = disabled)
//!   refresh           fetch all feeds now; prints a JSON outcome
//!   mark-all-read     mark every article read
//!   open <id>         open article in the app or browser (per settings)
//!   open-app          launch the reader app

use morning_paper::status;

const LIMIT: i64 = 20;

fn main() {
    let mut args = std::env::args().skip(1);
    let code = match args.next().as_deref() {
        Some("json") => print_json(),
        Some("unread") => print_unread(),
        Some("interval") => {
            println!("{}", status::refresh_interval_secs());
            0
        }
        Some("refresh") => run_refresh(),
        Some("mark-all-read") => mark_all_read(),
        Some("open") => args
            .next()
            .and_then(|s| s.parse::<i64>().ok())
            .map_or_else(
                || usage("open requires an article id"),
                |id| {
                    status::open_article_by_id(id).map_or_else(
                        |e| err(&e.to_string()),
                        |()| 0,
                    )
                },
            ),
        Some("open-app") => {
            status::open_app();
            0
        }
        Some("help" | "--help" | "-h") | None => usage(
            "subcommands: json, unread, interval, refresh, \
             mark-all-read, open <id>, open-app",
        ),
        Some(other) => usage(&format!("unknown subcommand: {other}")),
    };
    std::process::exit(code);
}

fn print_json() -> i32 {
    let d = status::load_status(LIMIT);
    let articles: Vec<serde_json::Value> = d
        .latest
        .iter()
        .map(|a| {
            serde_json::json!({
                "id": a.id,
                "title": a.title,
                "feed_title": a.feed_title,
                "url": a.url,
            })
        })
        .collect();
    println!(
        "{}",
        serde_json::json!({"unread": d.unread, "latest": articles})
    );
    0
}

fn print_unread() -> i32 {
    println!("{}", status::load_status(0).unread);
    0
}

fn run_refresh() -> i32 {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build();
    let outcome = rt
        .map_err(|e| e.to_string())
        .and_then(|r| r.block_on(status::refresh()).map_err(|e| e.to_string()));
    match outcome {
        Ok(outcome) => {
            status::notify_new(&outcome);
            println!(
                "{}",
                serde_json::json!({
                    "new_articles": outcome.new_articles,
                    "feeds_updated": outcome.feeds_updated,
                    "errors": outcome.errors,
                })
            );
            0
        }
        Err(e) => err(&e),
    }
}

fn mark_all_read() -> i32 {
    status::mark_all_read().map_or_else(|e| err(&e.to_string()), |()| 0)
}

fn err(msg: &str) -> i32 {
    eprintln!("morning-paper-status: {msg}");
    1
}

fn usage(msg: &str) -> i32 {
    eprintln!("morning-paper-status: {msg}");
    2
}
