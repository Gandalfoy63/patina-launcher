//! A library source and metadata provider in one component, for tests.
//! The body of its first request picks what it does, so tests can drive it
//! through their stand-in fetcher.

mod library {
    wit_bindgen::generate!({
        path: "../../../wit",
        world: "library-source-plugin",
    });
}

mod metadata {
    wit_bindgen::generate!({
        path: "../../../wit",
        world: "metadata-provider-plugin",
    });
}

use library::exports::patina::plugin::library_source::Guest as LibrarySource;
use library::patina::plugin::host as library_host;
use library::patina::plugin::types::Game;
use metadata::exports::patina::plugin::metadata_provider::Guest as MetadataProvider;
use metadata::patina::plugin::host as metadata_host;
use metadata::patina::plugin::types::Metadata;

struct Sample;

fn get(url: &str) -> Result<String, String> {
    let response = library_host::fetch(&library_host::Request {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: Vec::new(),
        body: None,
    })?;
    String::from_utf8(response.body).map_err(|error| error.to_string())
}

fn game(id: &str, title: &str) -> Game {
    Game {
        id: id.to_owned(),
        title: title.to_owned(),
        platform: "pc".to_owned(),
        launch_uri: None,
        is_installed: true,
        playtime_minutes: 0,
        cover_url: None,
    }
}

fn outcome(is_allowed: bool) -> &'static str {
    if is_allowed { "allowed" } else { "denied" }
}

impl LibrarySource for Sample {
    fn list_games() -> Result<Vec<Game>, String> {
        let body = get("https://games.example.com/list")?;
        match body.as_str() {
            "spin" => {
                let mut count: u64 = 0;
                loop {
                    count = std::hint::black_box(count.wrapping_add(1));
                }
            }
            "sandbox" => {
                library_host::log("probing the sandbox");
                let file = std::fs::read_to_string("/etc/hostname").is_ok()
                    || std::fs::read_dir("/").is_ok();
                let environment = std::env::vars().next().is_some();
                let socket = std::net::TcpStream::connect("1.1.1.1:443").is_ok();
                Ok(vec![
                    game("file", outcome(file)),
                    game("environment", outcome(environment)),
                    game("socket", outcome(socket)),
                ])
            }
            "elsewhere" => get("https://elsewhere.example.net/").map(|_| Vec::new()),
            _ => Ok(vec![
                Game {
                    launch_uri: Some("steam://run/620".to_owned()),
                    cover_url: Some("https://games.example.com/620.jpg".to_owned()),
                    playtime_minutes: 90,
                    ..game("620", "Portal 2")
                },
                Game {
                    launch_uri: Some("file:///C:/Windows/System32/calc.exe".to_owned()),
                    cover_url: Some("https://elsewhere.example.net/cover.jpg".to_owned()),
                    is_installed: false,
                    ..game("calc", "Not a game")
                },
            ]),
        }
    }
}

impl MetadataProvider for Sample {
    fn lookup(title: String, platform: String) -> Result<Option<Metadata>, String> {
        let response = metadata_host::fetch(&metadata_host::Request {
            method: "GET".to_owned(),
            url: format!("https://games.example.com/details?platform={platform}"),
            headers: vec![metadata_host::Header {
                name: "accept".to_owned(),
                value: "text/plain".to_owned(),
            }],
            body: None,
        })?;
        let description = String::from_utf8(response.body).map_err(|error| error.to_string())?;
        if description.is_empty() {
            return Ok(None);
        }
        Ok(Some(Metadata {
            description: Some(format!("{title}: {description}")),
            developer: Some("Valve".to_owned()),
            publisher: None,
            release_year: Some(2011),
            genres: vec!["Puzzle".to_owned()],
            cover_url: None,
            hero_url: Some("https://games.example.com/hero.jpg".to_owned()),
        }))
    }
}

library::export!(Sample with_types_in library);
metadata::export!(Sample with_types_in metadata);
