use std::sync::Arc;

use super::*;
use crate::config::Env;
use crate::core::events::EventBus;
use crate::core::helpers::Away;
use crate::core::identity::home::{DeviceKind, Identity, HOME_KEY};
use crate::settings::definitions::{AWAY, GATEWAY_SELF, HELPER_CLIENTS, HUB_EPOCH, TALK_KEY};
use crate::settings::SettingsService;

/// A gateway on disk: its database, settings, secrets (its own key file) and identity.
struct Gateway {
    root: tempfile::TempDir,
    db: Arc<Db>,
    settings: Arc<SettingsService>,
    secrets: Arc<SecretsService>,
    identity: Arc<Identity>,
}

impl Gateway {
    fn new() -> Gateway {
        let root = tempfile::tempdir().unwrap();
        let (db, settings, secrets, identity) = open(root.path());
        identity.ensure().unwrap();
        Gateway { root, db, settings, secrets, identity }
    }

    fn state(&self) -> PathBuf {
        self.root.path().join("state")
    }

    fn config(&self) -> Config {
        let state = self.state();
        let data = self.root.path().join("data");
        Config::for_tests(&Env::from_pairs([
            ("STATE_DIR", state.to_str().unwrap()),
            ("DATA_DIR", data.to_str().unwrap()),
        ]))
    }

    fn own_id(&self) -> Option<String> {
        self.db
            .with(|c| {
                c.query_row("SELECT items FROM state WHERE kind = 'gateway-self' AND device = ''", [], |row| {
                    row.get::<_, String>(0)
                })
            })
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
    }

    fn folders(&self) -> Vec<String> {
        self.db
            .with(|c| {
                let mut statement = c.prepare("SELECT address FROM folders ORDER BY address")?;
                let rows = statement.query_map([], |row| row.get(0))?;
                rows.collect()
            })
            .unwrap()
    }
}

fn open(root: &Path) -> (Arc<Db>, Arc<SettingsService>, Arc<SecretsService>, Arc<Identity>) {
    let state = root.join("state");
    let db = Arc::new(Db::open(Some(&state)).unwrap());
    let events = EventBus::new();
    let settings = Arc::new(SettingsService::new(db.clone(), events.clone()));
    let secrets = Arc::new(SecretsService::new(db.clone(), Some(&state)).unwrap());
    let identity = Arc::new(Identity::new(settings.clone(), secrets.clone(), db.clone(), DeviceKind::Computer, events));
    (db, settings, secrets, identity)
}

fn add_folder(gateway: &Gateway, address: &str) {
    gateway
        .db
        .with(|c| {
            c.execute(
                "INSERT INTO folders (address, added_at) VALUES (?1, ?2)",
                params![address, "2026-12-13T10:00:00Z"],
            )
        })
        .unwrap();
}

/// The old hub: a home with its own key, a model's key, a skill, a package and enough content for two pieces.
fn hub() -> Gateway {
    let hub = Gateway::new();
    hub.settings.set(&AWAY, &Away::Mine, None).unwrap();
    hub.settings.set(&TALK_KEY, &"the-hubs-own-ear".to_string(), None).unwrap();
    hub.secrets.set("llm:duowave:key", Some("dw-home-0123456789")).unwrap();
    hub.secrets.set("helping:link", Some("dwk-the-hubs-own-link")).unwrap();
    add_folder(&hub, "files/home/Фото хаба");
    let config = hub.config();
    let skills = folder_path(&config, "skills").unwrap();
    std::fs::create_dir_all(&skills).unwrap();
    std::fs::write(skills.join("morning.md"), "# Утро").unwrap();
    let package = folder_path(&config, "packages").unwrap().join("p-0123456789ab/1.0.0");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::write(package.join("manifest.json"), "{}").unwrap();
    let content = folder_path(&config, "content").unwrap();
    std::fs::create_dir_all(&content).unwrap();
    std::fs::write(content.join("big.bin"), vec![7u8; PIECE + 1000]).unwrap();
    // A work's card's picture: on disk only, its card in the database.
    let work = folder_path(&config, "works").unwrap().join("w0123456789ab");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("chart.png"), b"png").unwrap();
    hub
}

/// The Турбо that takes it: a home of its own, its own ear, link and folders.
fn turbo() -> Gateway {
    let turbo = Gateway::new();
    turbo.settings.set(&TALK_KEY, &"the-turbos-own-ear".to_string(), None).unwrap();
    turbo.secrets.set("helping:link", Some("dwk-the-turbos-own-link")).unwrap();
    turbo.secrets.set("llm:own:key", Some("sk-the-turbos-own-0123")).unwrap();
    add_folder(&turbo, "files/home/Подключено/Флешка");
    turbo
}

fn join() -> Join {
    Join { urls: vec!["https://192.0.2.10:7781".into()], key: "dwk-not-a-real-key".into(), name: "Мак".into() }
}

/// The pieces of a packed snapshot taken in at the Турбо, every one checked, then committed.
fn take(hub: &Gateway, turbo: &Gateway, packed: &Packed, id: &str, epoch: u64) {
    let home = hub.identity.home().unwrap().id;
    let told = Incoming {
        id: id.into(),
        home,
        epoch,
        from: hub.identity.as_helper().id,
        from_name: "Мак".into(),
        sums: Vec::new(),
        bytes: 0,
    };
    begin(&turbo.state(), &told).unwrap();
    for index in 0..packed.count() {
        let bytes = packed.piece(index).unwrap();
        store_piece(&turbo.state(), id, index, &packed.sums[index as usize], &bytes).unwrap();
    }
    assert_eq!(held(&turbo.state(), id), (0..packed.count()).collect::<Vec<_>>());
    ready(&turbo.state(), id, &packed.sums, packed.bytes).unwrap();
    commit(&turbo.state(), &turbo.secrets, id, &packed.key, join(), 1234).unwrap();
    assert!(held(&turbo.state(), id).is_empty(), "each piece removed once opened into the home");
}

/// The pieces taken in and ready, not committed yet.
fn taken(hub: &Gateway, turbo: &Gateway, packed: &Packed, id: &str) {
    let told = Incoming {
        id: id.into(),
        home: hub.identity.home().unwrap().id,
        epoch: 1,
        from: hub.identity.as_helper().id,
        from_name: "Мак".into(),
        sums: Vec::new(),
        bytes: 0,
    };
    begin(&turbo.state(), &told).unwrap();
    for index in 0..packed.count() {
        store_piece(&turbo.state(), id, index, &packed.sums[index as usize], &packed.piece(index).unwrap()).unwrap();
    }
    ready(&turbo.state(), id, &packed.sums, packed.bytes).unwrap();
}

#[test]
fn pieces_open_only_for_their_move_their_place_and_their_count() {
    let key = new_key();
    let sealed = seal_piece(&key, "m-0123456789ab", 1, 3, b"a piece of the home");
    assert_eq!(open_piece(&key, "m-0123456789ab", 1, 3, &sealed).as_deref(), Some(&b"a piece of the home"[..]));
    assert_eq!(open_piece(&key, "m-0123456789ab", 2, 3, &sealed), None, "another place");
    assert_eq!(open_piece(&key, "m-0123456789ab", 1, 2, &sealed), None, "a shorter snapshot");
    assert_eq!(open_piece(&key, "m-ba9876543210", 1, 3, &sealed), None, "another move");
    assert_eq!(open_piece(&new_key(), "m-0123456789ab", 1, 3, &sealed), None, "another key");
    assert!(valid_move(&new_move()) && !valid_move("m-../../etc") && !valid_move("m-0123456789AB"));
}

/// 2.3: the home packed on the hub — its secrets under the move's key, never the hub's own — goes in checked pieces;
/// at the Турбо's next start it is in place, the secrets sealed with the Турбо's own key, and the Турбо keeps its own:
/// its gateway id, its local settings, its link, its folders.
#[test]
fn a_home_packed_on_the_hub_is_put_in_place_on_the_turbo_which_keeps_its_own() {
    let hub = hub();
    let turbo = turbo();
    let turbo_id = turbo.own_id().unwrap();
    // The hub's list of its Турбо names the one that takes the home, with its pin and key, beside another.
    let entry = |id: &str, helper: &str| serde_json::json!({ "id": id, "name": id, "url": "https://192.0.2.7:7781", "kind": "home", "enabled": true, "helperId": helper });
    let set = |key: &str, value: serde_json::Value| {
        hub.db
            .with(|c| {
                c.execute(
                    "INSERT INTO settings (key, value, is_default, updated_at) VALUES (?1, ?2, 0, '2026-12-15T17:00:00Z') \
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    params![key, value.to_string()],
                )
            })
            .unwrap();
    };
    set("helpers", serde_json::json!([entry("home-taker", &turbo_id), entry("home-other", "gateway-other")]));
    set("helper_pins", serde_json::json!({ "home-taker": "pin-1", "home-other": "pin-2" }));
    hub.secrets.set("helper:home-taker:key", Some("dwk-taker")).unwrap();
    hub.secrets.set("helper:home-other:key", Some("dwk-other")).unwrap();
    // An event still in the log's queue as the move begins goes with the home.
    hub.db.course().write(
        crate::course::Event::new(
            crate::course::NONE,
            crate::course::kinds::HUB_COPIES_REMOVED,
            crate::course::DUOWAVE,
            crate::course::How::Seen,
        )
        .data(serde_json::json!({ "count": 7, "bytes": 1 })),
    );
    assert_eq!(hub.db.course().waiting(), 1);
    let size = home_size(&hub.config(), hub.db.file().unwrap());
    let packed = pack(&hub.config(), &hub.db, &hub.secrets, "m-0123456789ab").unwrap();
    assert_eq!(hub.db.course().waiting(), 0, "the queue is written before the snapshot");
    assert_eq!(packed.count(), 2, "more than 8 MB: two pieces");
    assert!(size > PIECE as u64 && packed.bytes <= size + SPARE, "the size counted before packing covers the archive");
    let hub_key = std::fs::read_to_string(hub.state().join("secrets.key")).unwrap();
    for index in 0..packed.count() {
        let piece = packed.piece(index).unwrap();
        assert_eq!(sha256_hex(&piece), packed.sums[index as usize]);
        assert!(!piece.windows(10).any(|window| window == b"dw-home-01"), "nothing travels in the clear");
        assert!(!String::from_utf8_lossy(&piece).contains(hub_key.trim()), "the hub's own key never leaves it");
    }

    let home = hub.identity.home().unwrap().id;
    assert_ne!(turbo.identity.home().unwrap().id, home);
    take(&hub, &turbo, &packed, "m-0123456789ab", 1);
    assert_eq!(outcome(&turbo.state(), "m-0123456789ab"), Some(("committed", None)));
    assert_eq!(
        turbo.settings.get(&TALK_KEY, None).as_deref(),
        Some("the-turbos-own-ear"),
        "nothing changes before the start"
    );

    let config = turbo.config();
    let turbo = {
        let root = turbo.root;
        drop((turbo.db, turbo.settings, turbo.secrets, turbo.identity));
        let installed = install_at_start(&root.path().join("state"), &config).unwrap().expect("installed");
        assert_eq!((installed.epoch, installed.bytes > PIECE as u64, installed.told), (1, true, false));
        assert_eq!(installed.folders, ["skills", "packages", "content", "works"], "the folders it put in place");
        let (db, settings, secrets, identity) = open(root.path());
        Gateway { root, db, settings, secrets, identity }
    };
    assert_eq!(turbo.identity.home().unwrap().id, home, "the home is the hub's");
    assert_eq!(turbo.secrets.get(HOME_KEY), hub.secrets.get(HOME_KEY), "with its key");
    assert_eq!(turbo.secrets.get("llm:duowave:key").as_deref(), Some("dw-home-0123456789"), "sealed again here");
    assert_eq!(turbo.secrets.get("llm:own:key"), None, "the Турбо's own model key stays in its own database");
    assert_eq!(turbo.secrets.get("helping:link").as_deref(), Some("dwk-the-turbos-own-link"), "its link is its own");
    assert_eq!(turbo.settings.get(&AWAY, None), Some(Away::Mine), "the home's regulator");
    assert_eq!(turbo.settings.get(&TALK_KEY, None).as_deref(), Some("the-turbos-own-ear"), "a local setting kept");
    assert_eq!(turbo.settings.get(&HUB_EPOCH, None), Some(1), "the move's epoch");
    assert_eq!(turbo.own_id().as_deref(), Some(turbo_id.as_str()), "its gateway id kept");
    assert_eq!(turbo.settings.get(&GATEWAY_SELF, None).map(|me| me.id).as_deref(), Some(turbo_id.as_str()));
    assert_eq!(turbo.folders(), vec!["files/home/Подключено/Флешка"], "its folders kept, not the hub's");
    // A hub is no Турбо of itself: its own entry went, with its pin and key; the other Турбо stays.
    let helpers = turbo.settings.raw("helpers").unwrap();
    let ids: Vec<&str> = helpers.as_array().unwrap().iter().map(|entry| entry["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["home-other"]);
    assert_eq!(turbo.settings.raw("helper_pins"), Some(serde_json::json!({ "home-other": "pin-2" })));
    assert_eq!(turbo.secrets.get("helper:home-taker:key"), None);
    assert_eq!(turbo.secrets.get("helper:home-other:key").as_deref(), Some("dwk-other"));
    let came: i64 = turbo
        .db
        .with(|c| {
            c.query_row("SELECT COUNT(*) FROM course_events WHERE kind = 'hub.copies.removed'", [], |row| row.get(0))
        })
        .unwrap();
    assert_eq!(came, 1, "the event queued at the hub came with the home");
    let config = turbo.config();
    assert!(folder_path(&config, "skills").unwrap().join("morning.md").is_file(), "the skills came");
    assert!(folder_path(&config, "packages").unwrap().join("p-0123456789ab/1.0.0/manifest.json").is_file());
    let work = folder_path(&config, "works").unwrap().join("w0123456789ab/chart.png");
    assert_eq!(std::fs::read(work).unwrap(), b"png", "the works' files came with their cards (hand check 15.12)");
    assert_eq!(
        std::fs::metadata(folder_path(&config, "content").unwrap().join("big.bin")).unwrap().len(),
        PIECE as u64 + 1000
    );
    assert_eq!(outcome(&turbo.state(), "m-0123456789ab"), Some(("installed", None)));
    assert_eq!(join_waiting(&turbo.state()), Some(join()), "the old hub to pair with");
    let aside = std::fs::read_dir(turbo.state())
        .unwrap()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("hub-before-"))
        .expect("its own database set aside");
    assert!(aside.path().join(DB_FILE).is_file());
    assert!(installed_untold(&turbo.state()).is_some());
}

/// A commit opens the pieces straight into the home: a key that does not open them, or a piece spoiled on the disk
/// since it was checked, is refused and says so, nothing put in place.
#[test]
fn a_commit_with_another_key_or_a_spoiled_piece_is_refused() {
    let hub = hub();
    let packed = pack(&hub.config(), &hub.db, &hub.secrets, "m-00000000000d").unwrap();
    let turbo = turbo();
    taken(&hub, &turbo, &packed, "m-00000000000d");
    let why = commit(&turbo.state(), &turbo.secrets, "m-00000000000d", &new_key(), join(), 1).unwrap_err();
    assert!(why.contains("ключом"), "{why}");
    assert_eq!(held(&turbo.state(), "m-00000000000d"), vec![0, 1], "a piece that did not open stays");
    std::fs::write(incoming_dir(&turbo.state(), "m-00000000000d").join("piece-1"), b"spoiled").unwrap();
    let why = commit(&turbo.state(), &turbo.secrets, "m-00000000000d", &packed.key, join(), 1).unwrap_err();
    assert!(why.contains("Кусок 1"), "{why}");
    assert_eq!(outcome(&turbo.state(), "m-00000000000d"), None, "nothing committed");
}

/// What moves left on a device is found by its names (the old hub's home database, a new hub's own database and
/// folders from before) and removed on an admin's word; nothing else goes.
#[test]
fn the_copies_moves_left_are_found_by_their_names_and_removed_alone() {
    let turbo = turbo();
    let (state, config) = (turbo.state(), turbo.config());
    let write = |path: PathBuf, bytes: usize| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![7u8; bytes]).unwrap();
    };
    write(state.join("hub-moved-2026-12-14T10-00-00-000Z").join(DB_FILE), 1000);
    write(state.join("hub-before-2026-12-14T11-00-00-000Z").join(DB_FILE), 300);
    let content = folder_path(&config, "content").unwrap();
    write(PathBuf::from(format!("{}.before-hub-2026-12-14T11-00-00-000Z", content.display())).join("a/b.bin"), 50);
    write(content.join("today.bin"), 20);
    write(move_dir(&state, "m-0000000000aa").join("piece-0"), 10);
    let found = kept(&state, &config);
    assert_eq!((found.len(), found.iter().map(|kept| kept.bytes).sum::<u64>()), (3, 1350), "{found:?}");
    assert_eq!(remove_kept(&state, &config), (3, 1350));
    assert!(kept(&state, &config).is_empty());
    assert!(content.join("today.bin").is_file(), "the home's own content stays");
    assert!(move_dir(&state, "m-0000000000aa").join("piece-0").is_file(), "a move's pieces are no copy");
    assert!(state.join(DB_FILE).is_file(), "its database stays");
}

/// Room on a disk is said in people's words, and a disk that has it is not held up.
#[test]
fn room_is_counted_and_said_in_people_words() {
    const MB: u64 = 1024 * 1024;
    assert_eq!((size_words(0), size_words(1)), ("0 МБ".to_string(), "1 МБ".to_string()));
    assert_eq!(size_words(850 * MB), "850 МБ");
    assert_eq!(size_words(1024 * MB), "1 ГБ");
    assert_eq!(size_words(1434 * MB), "1,5 ГБ");
    assert_eq!(size_words(12 * 1024 * MB + 1), "13 ГБ");
    assert_eq!((room_to_pack(100 * MB), room_to_take(100 * MB)), (200 * MB + SPARE, 108 * MB + SPARE));
    let disk = tempfile::tempdir().unwrap();
    assert_eq!(room(disk.path(), 1), Ok(()));
    let (need, free) = room(disk.path(), u64::MAX).unwrap_err();
    assert!(need.ends_with("ГБ") && !free.is_empty(), "{need} {free}");
}

/// A snapshot that does not install leaves the Турбо as it was, its own database back, and says why.
#[test]
fn an_install_that_fails_puts_the_turbos_own_database_back() {
    let hub = hub();
    let packed = pack(&hub.config(), &hub.db, &hub.secrets, "m-00000000000a").unwrap();
    let turbo = turbo();
    take(&hub, &turbo, &packed, "m-00000000000a", 1);
    // The snapshot's database spoiled after the commit: the install cannot open it.
    let unpacked = incoming_dir(&turbo.state(), "m-00000000000a").join("unpacked").join(DB_FILE);
    std::fs::write(&unpacked, b"not a database at all").unwrap();
    let config = turbo.config();
    let root = turbo.root;
    drop((turbo.db, turbo.settings, turbo.secrets, turbo.identity));
    let state = root.path().join("state");
    assert!(install_at_start(&state, &config).is_err());
    let (_, settings, secrets, _) = open(root.path());
    assert_eq!(settings.get(&TALK_KEY, None).as_deref(), Some("the-turbos-own-ear"));
    assert_eq!(secrets.get("llm:own:key").as_deref(), Some("sk-the-turbos-own-0123"));
    assert_eq!(settings.get(&HUB_EPOCH, None), None);
    assert!(matches!(outcome(&state, "m-00000000000a"), Some(("failed", Some(_)))));
    assert_eq!(join_waiting(&state), None);
}

/// «Остаться хабом здесь»: a commit the Турбо has not put in place goes with its snapshot, and its next start installs
/// nothing; another move's word drops nothing.
#[test]
fn a_commit_dropped_before_its_install_leaves_the_turbo_as_it_was() {
    let hub = hub();
    let packed = pack(&hub.config(), &hub.db, &hub.secrets, "m-00000000000b").unwrap();
    let turbo = turbo();
    take(&hub, &turbo, &packed, "m-00000000000b", 1);
    let state = turbo.state();
    drop_commit(&state, "m-0000000000ff");
    assert!(matches!(outcome(&state, "m-00000000000b"), Some(("committed", None))), "another move's word");
    drop_commit(&state, "m-00000000000b");
    assert_eq!(outcome(&state, "m-00000000000b"), None);
    assert!(!incoming_dir(&state, "m-00000000000b").exists());
    let config = turbo.config();
    let root = turbo.root;
    drop((turbo.db, turbo.settings, turbo.secrets, turbo.identity));
    assert_eq!(install_at_start(&root.path().join("state"), &config), Ok(None));
    let (_, settings, secrets, _) = open(root.path());
    assert_eq!(settings.get(&TALK_KEY, None).as_deref(), Some("the-turbos-own-ear"));
    assert_eq!(secrets.get("llm:own:key").as_deref(), Some("sk-the-turbos-own-0123"));
    assert_eq!(settings.get(&HUB_EPOCH, None), None);
}

/// A piece is kept only with the sum it came with; `ready` wants every piece.
#[test]
fn a_piece_that_does_not_fit_its_sum_is_refused_and_ready_wants_them_all() {
    let turbo = turbo();
    let told = Incoming {
        id: "m-00000000000b".into(),
        home: "home-1".into(),
        epoch: 1,
        from: "gw".into(),
        from_name: "Мак".into(),
        sums: Vec::new(),
        bytes: 0,
    };
    assert!(store_piece(&turbo.state(), "m-00000000000b", 0, &sha256_hex(b"x"), b"x").is_err(), "no move begun");
    begin(&turbo.state(), &told).unwrap();
    assert!(store_piece(&turbo.state(), "m-00000000000b", 0, &sha256_hex(b"y"), b"x").is_err());
    store_piece(&turbo.state(), "m-00000000000b", 0, &sha256_hex(b"x"), b"x").unwrap();
    assert_eq!(held(&turbo.state(), "m-00000000000b"), vec![0]);
    let sums = vec![sha256_hex(b"x"), sha256_hex(b"z")];
    assert!(ready(&turbo.state(), "m-00000000000b", &sums, 2).unwrap_err().contains('1'));
    // Another move begun: one move at a time, the first one's pieces gone.
    begin(&turbo.state(), &Incoming { id: "m-00000000000c".into(), ..told }).unwrap();
    assert!(held(&turbo.state(), "m-00000000000b").is_empty());
    abort(&turbo.state(), "m-00000000000c");
    assert_eq!(incoming(&turbo.state()), None);
}

/// 2.3: the old hub steps down: its home's database is set aside, and it starts again holding its own only — its id,
/// its local settings and own secrets, the home's name and key, the people who sign in at it, its folders, the stations
/// it let in — and knows where the hub went and which stations answer as the usual Alice.
#[test]
fn an_old_hub_steps_down_to_its_own_parts_its_home_kept_aside() {
    let hub = hub();
    hub.db
        .with(|connection| {
            connection.execute(
                "INSERT INTO stations (device, name, status, first_seen, last_seen) VALUES \
                 ('kitchen', 'Кухня', 'approved', '2026-12-01T10:00:00Z', '2026-12-13T09:00:00Z')",
                [],
            )
        })
        .unwrap();
    let own = hub.own_id().unwrap();
    let home = hub.identity.home().unwrap().id;
    let clients = hub.settings.raw("helper_clients");
    let moved = Moved {
        home: home.clone(),
        epoch: 2,
        to: "gateway-new".into(),
        to_name: "Сервер".into(),
        urls: vec!["https://100.64.0.5:7781".into()],
        at: "2026-12-13T10:00:00Z".into(),
        kept: String::new(),
        bytes: 10,
        ms: 20,
        told: false,
        alice: vec!["kitchen".into()],
        folders: Vec::new(),
    };
    step_down_later(&hub.state(), &moved).unwrap();
    let home_key = hub.secrets.get(HOME_KEY);
    let config = hub.config();
    let root = hub.root;
    drop((hub.db, hub.settings, hub.secrets, hub.identity));
    let state = root.path().join("state");
    let done = step_down_at_start(&state, &config).unwrap().expect("stepped down");
    let aside = PathBuf::from(&done.kept);
    assert!(aside.join(DB_FILE).is_file(), "the home's database kept aside");
    // The home's folders go aside with it: in place, a database that no longer knows the home would sweep them.
    assert_eq!(done.folders, ["skills", "packages", "content", "works"]);
    for name in &done.folders {
        assert!(!folder_path(&config, name).unwrap().exists(), "{name} is no longer in place");
    }
    assert_eq!(std::fs::read(aside.join("folders/works/w0123456789ab/chart.png")).unwrap(), b"png");
    assert!(aside.join("folders/skills/morning.md").is_file());
    let found = kept(&state, &config);
    assert_eq!(found.iter().map(|kept| kept.path.as_path()).collect::<Vec<_>>(), [aside.as_path()], "one copy");
    assert!(found[0].bytes > PIECE as u64, "the folders count in its size");
    let (db, settings, secrets, identity) = open(root.path());
    let device = Gateway { root, db, settings, secrets, identity };
    assert_eq!(device.own_id().as_deref(), Some(own.as_str()));
    assert_eq!(device.identity.home().map(|home| home.id).as_deref(), Some(home.as_str()), "a device of the same home");
    assert_eq!(device.secrets.get(HOME_KEY), home_key);
    assert_eq!(device.secrets.get("helping:link").as_deref(), Some("dwk-the-hubs-own-link"));
    assert_eq!(device.secrets.get("llm:duowave:key"), None, "the home's keys went with the hub");
    assert_eq!(device.settings.get(&AWAY, None), None, "the home's settings too");
    assert_eq!(device.settings.get(&TALK_KEY, None).as_deref(), Some("the-hubs-own-ear"));
    assert_eq!(device.settings.raw("helper_clients"), clients);
    assert_eq!(device.settings.get(&HELPER_CLIENTS, None).unwrap_or_default().len(), 0);
    assert_eq!(device.settings.get(&HUB_EPOCH, None), Some(2));
    assert_eq!(device.settings.get(&HUB_MOVED, None).map(|moved| moved.to), Some("gateway-new".into()));
    assert_eq!(device.settings.get(&HUB_MOVED, None).map(|moved| moved.alice), Some(vec!["kitchen".to_string()]));
    let station: Option<(String, String)> = device
        .db
        .with(|connection| {
            use rusqlite::OptionalExtension;
            connection
                .query_row("SELECT name, status FROM stations WHERE device = 'kitchen'", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .optional()
        })
        .unwrap();
    assert_eq!(station, Some(("Кухня".into(), "approved".into())), "the station it let in stays let in");
    assert_eq!(device.folders(), vec!["files/home/Фото хаба"]);
    assert!(stepped_down_untold(&device.state()).is_some());
    assert_eq!(stored(&device.state().join(DB_FILE), "hub_epoch"), Some(serde_json::json!(2)));
    // «Старые копии дома» removes the folders with the database.
    assert_eq!(remove_kept(&device.state(), &config).0, 1);
    assert!(!aside.exists());
}
