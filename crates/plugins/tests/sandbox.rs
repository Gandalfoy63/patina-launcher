//! Runs the sample plugin (`tests/fixtures/sample-plugin`, rebuilt with
//! `scripts/build-plugin-fixture.sh`) through the real runtime.

use std::sync::{Arc, Mutex};

use patina_plugins::{
    API_VERSION, Fetcher, HttpRequest, HttpResponse, Limits, Manifest, Permissions, Plugin,
    PluginError, PluginKind, Runtime,
};

const SAMPLE: &[u8] = include_bytes!("fixtures/sample-plugin.wasm");

/// Answers every request with `body` and remembers the addresses asked for.
struct Canned {
    body: &'static str,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Fetcher for Canned {
    fn fetch(&mut self, request: HttpRequest, _max_bytes: usize) -> Result<HttpResponse, String> {
        self.asked.lock().unwrap().push(request.url.to_string());
        Ok(HttpResponse {
            status: 200,
            body: self.body.as_bytes().to_vec(),
        })
    }
}

fn canned(body: &'static str) -> (Box<dyn Fetcher>, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    (
        Box::new(Canned {
            body,
            asked: Arc::clone(&asked),
        }),
        asked,
    )
}

fn manifest(kind: PluginKind) -> Manifest {
    Manifest {
        id: "sample".to_owned(),
        name: "Sample".to_owned(),
        version: "0.1.0".to_owned(),
        api: API_VERSION.to_owned(),
        kind,
        description: String::new(),
        permissions: Permissions::default(),
    }
}

fn approved() -> Permissions {
    Permissions {
        hosts: vec!["games.example.com".to_owned()],
        launch_schemes: vec!["steam".to_owned()],
    }
}

fn compile(runtime: &Runtime, kind: PluginKind) -> Plugin {
    runtime
        .compile(manifest(kind), SAMPLE)
        .expect("the sample plugin compiles")
}

#[test]
fn lists_games_and_drops_what_was_not_approved() {
    let runtime = Runtime::new().unwrap();
    let plugin = compile(&runtime, PluginKind::LibrarySource);
    let (fetcher, asked) = canned("games");
    let games = runtime
        .list_games(&plugin, &approved(), fetcher, Limits::default())
        .unwrap();
    assert_eq!(
        asked.lock().unwrap().as_slice(),
        ["https://games.example.com/list"]
    );
    assert_eq!(games.len(), 2);
    assert_eq!(games[0].title, "Portal 2");
    assert_eq!(games[0].launch_uri.as_deref(), Some("steam://run/620"));
    assert_eq!(
        games[0].cover_url.as_deref(),
        Some("https://games.example.com/620.jpg")
    );
    assert_eq!(games[0].playtime_minutes, 90);
    assert_eq!(games[1].launch_uri, None, "file: is never a launch target");
    assert_eq!(
        games[1].cover_url, None,
        "pictures follow the approved hosts"
    );
}

#[test]
fn hosts_not_approved_are_refused_before_any_request() {
    let runtime = Runtime::new().unwrap();
    let plugin = compile(&runtime, PluginKind::LibrarySource);
    let (fetcher, asked) = canned("games");
    let result = runtime.list_games(&plugin, &Permissions::default(), fetcher, Limits::default());
    assert!(matches!(result, Err(PluginError::Failed(message)) if message.contains("not a host")));
    assert!(asked.lock().unwrap().is_empty());

    let (fetcher, asked) = canned("elsewhere");
    let result = runtime.list_games(&plugin, &approved(), fetcher, Limits::default());
    assert!(matches!(result, Err(PluginError::Failed(_))));
    assert_eq!(
        asked.lock().unwrap().len(),
        1,
        "only the approved host was asked"
    );
}

#[test]
fn the_sandbox_has_no_files_environment_or_sockets() {
    let runtime = Runtime::new().unwrap();
    let plugin = compile(&runtime, PluginKind::LibrarySource);
    let (fetcher, _) = canned("sandbox");
    let games = runtime
        .list_games(&plugin, &approved(), fetcher, Limits::default())
        .unwrap();
    for game in games {
        assert_eq!(game.title, "denied", "{} must be denied", game.id);
    }
}

#[test]
fn a_plugin_that_never_ends_runs_out_of_fuel() {
    let runtime = Runtime::new().unwrap();
    let plugin = compile(&runtime, PluginKind::LibrarySource);
    let (fetcher, _) = canned("spin");
    let limits = Limits {
        fuel: 50_000_000,
        ..Limits::default()
    };
    let result = runtime.list_games(&plugin, &approved(), fetcher, limits);
    assert!(matches!(result, Err(PluginError::TooSlow)), "{result:?}");
}

#[test]
fn requests_per_call_are_capped() {
    let runtime = Runtime::new().unwrap();
    let plugin = compile(&runtime, PluginKind::LibrarySource);
    let (fetcher, asked) = canned("games");
    let limits = Limits {
        max_fetches: 0,
        ..Limits::default()
    };
    let result = runtime.list_games(&plugin, &approved(), fetcher, limits);
    assert!(matches!(result, Err(PluginError::Failed(message)) if message.contains("too many")));
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn metadata_providers_answer_lookups() {
    let runtime = Runtime::new().unwrap();
    let plugin = compile(&runtime, PluginKind::MetadataProvider);
    let (fetcher, asked) = canned("a test of portals");
    let found = runtime
        .lookup(
            &plugin,
            &approved(),
            fetcher,
            Limits::default(),
            "Portal 2",
            "pc",
        )
        .unwrap()
        .expect("details found");
    assert_eq!(
        asked.lock().unwrap().as_slice(),
        ["https://games.example.com/details?platform=pc"]
    );
    assert_eq!(
        found.description.as_deref(),
        Some("Portal 2: a test of portals")
    );
    assert_eq!(found.release_year, Some(2011));
    assert_eq!(
        found.hero_url.as_deref(),
        Some("https://games.example.com/hero.jpg")
    );

    let (fetcher, _) = canned("");
    let none = runtime
        .lookup(
            &plugin,
            &approved(),
            fetcher,
            Limits::default(),
            "Unknown",
            "pc",
        )
        .unwrap();
    assert_eq!(none, None);
}

#[test]
fn bytes_that_are_not_a_component_are_refused() {
    let runtime = Runtime::new().unwrap();
    let result = runtime.compile(manifest(PluginKind::LibrarySource), b"\0asm not really");
    assert!(matches!(result, Err(PluginError::NotAPlugin(_))));
}
