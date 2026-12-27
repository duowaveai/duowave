use super::super::agent_pages::tests::{bench, Bench};
use super::*;
use crate::capabilities::said::tests::{recording, Lengths};
use crate::config::{Config, Env};
use crate::speech::SpeechService;

/// The home's hearing: at home, or in a cloud.
fn speech(cloud: bool) -> Arc<SpeechService> {
    let url = if cloud { "https://api.openai.com/v1" } else { "http://127.0.0.1:8090/v1" };
    let config = Config::load(&Env::from_pairs([("VAD_ENGINE", "energy"), ("ASR_BASE_URL", url)])).unwrap().speech;
    Arc::new(SpeechService::with_recognizer(config, Some(Arc::new(Lengths::default()))))
}

/// The bench with a recording of two phrases in Documents and in the agent's own folder.
fn with_recordings() -> Bench {
    let bench = bench();
    for folder in ["Documents", "Agent/Chat"] {
        let folder = bench.dir.path().join("DuoWave").join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        recording(&folder, 6.0, &[(1.0, 2.0), (4.0, 5.0)]);
    }
    bench.line.set_files(bench.files.clone());
    bench
}

fn lines(said: &str) -> usize {
    said.lines().filter(|line| line.starts_with('[')).count()
}

#[tokio::test]
async fn an_agent_elsewhere_hears_a_file_of_the_home_by_the_names_it_knows() {
    let bench = with_recordings();
    assert!(!bench.line.tools(&bench.agent).iter().any(|tool| tool["name"] == HEAR), "no hearing, no tool");
    let ears = speech(false);
    bench.line.set_speech(&ears);
    let work = bench.task("t1", None).await;
    let tools = bench.line.tools(&bench.agent);
    let tool = tools.iter().find(|tool| tool["name"] == HEAR).unwrap();
    assert!(tool["description"].as_str().unwrap().contains("the sound goes nowhere"));
    assert!(tool["inputSchema"]["properties"]["send"].is_object());

    let path = bench.dir.path().join("DuoWave/Documents/запись.wav").to_string_lossy().to_string();
    for file in ["files/home/Documents/запись.wav", path.as_str()] {
        let said = bench.call(HEAR, json!({ "task": "t1", "file": file })).await.unwrap();
        assert!(said.starts_with("What is said in «запись.wav», 0:06.0 long") && lines(&said) == 2, "{said}");
    }
    let part = bench.call(HEAR, json!({ "task": "t1", "file": path, "from": 3, "to": 6 })).await.unwrap();
    assert_eq!(lines(&part), 1, "{part}");
    let backwards = bench.call(HEAR, json!({ "task": "t1", "file": path, "from": 3, "to": 2 })).await;
    assert!(backwards.unwrap_err().contains("not after"));

    // Without its task a file of the home's is nobody's, and nothing else of the disk is one.
    assert!(bench.call(HEAR, json!({ "file": path })).await.unwrap_err().contains("name the task"));
    let outside = bench.dir.path().join("чужое.wav");
    std::fs::copy(&path, &outside).unwrap();
    for file in [outside.to_str().unwrap(), "/etc/hosts", "files/home/../../чужое.wav", "files/home/Documents/нет.wav"]
    {
        assert!(bench.call(HEAR, json!({ "task": "t1", "file": file })).await.is_err(), "{file}");
    }
    assert!(bench.call(HEAR, json!({ "task": "t1", "file": "results:r-000000000000" })).await.is_err());
    // What its own work made it hears, another's it does not.
    for (whose, heard) in [(work.id.as_str(), true), ("w-other", false)] {
        let address = format!("files/work/{whose}/голос.wav");
        let spot = bench.files.places().spot(&Address::parse(&address).unwrap()).unwrap();
        std::fs::create_dir_all(&spot.root).unwrap();
        std::fs::copy(&path, spot.path()).unwrap();
        let said = bench.call(HEAR, json!({ "task": "t1", "file": address })).await;
        assert_eq!(said.is_ok(), heard, "{said:?}");
    }
}

#[tokio::test]
async fn the_agent_of_the_homes_machine_hears_what_lies_in_its_folders() {
    let bench = with_recordings();
    let ears = speech(false);
    bench.line.set_speech(&ears);
    bench.line.line_for(&bench.agent.id, "").set_own(true);
    bench.line.set_shared_home("~/DuoWave".into());
    let tools = bench.line.tools(&bench.agent);
    let tool = tools.iter().find(|tool| tool["name"] == HEAR).unwrap();
    assert!(tool["inputSchema"]["properties"]["send"].is_null(), "it has the folders");
    let said = bench.call(HEAR, json!({ "file": "/opt/data/DuoWave/Agent/Chat/запись.wav" })).await.unwrap();
    assert_eq!(lines(&said), 2, "{said}");
    let elsewhere = bench.call(HEAR, json!({ "file": "/tmp/a.wav" })).await.unwrap_err();
    assert!(elsewhere.contains("copy the file there"), "{elsewhere}");
    assert!(bench.call(HEAR, json!({ "send": true, "file": "a.wav" })).await.is_err());
}

/// A folder closed to clouds, and a home that hears in one: the person is asked once for the task, and a voice opens no
/// closed folder in a new home (docs/plans/dangerous-yes.md, `access`).
#[tokio::test]
async fn a_closed_folder_is_asked_for_before_its_sound_leaves_the_home() {
    let bench = with_recordings();
    let ears = speech(true);
    bench.line.set_speech(&ears);
    let work = bench.task("t1", None).await;
    let tools = bench.line.tools(&bench.agent);
    let tool = tools.iter().find(|tool| tool["name"] == HEAR).unwrap();
    assert!(tool["description"].as_str().unwrap().contains("the sound leaves the home"));
    let given = json!({ "task": "t1", "file": "files/home/Documents/запись.wav" });
    let (line, agent) = (bench.line.clone(), bench.agent.clone());
    let whole = given.as_object().cloned().unwrap();
    let asked = tokio::spawn(async move { line.call(&agent, HEAR, &whole).await });
    for _ in 0..300 {
        if bench.layer.works.get(&work.id).is_some_and(|work| work.question.is_some()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let question = bench.layer.works.get(&work.id).unwrap().question.unwrap();
    assert!(question.dangerous && question.text.contains("Documents"), "{question:?}");
    use crate::core::danger::{Danger, Place};
    assert_eq!(question.danger, Some(Danger::Access));
    let mut admin = work.origin.clone();
    admin.role = Some(Role::Admin);
    let voice = admin.clone().from_place(Place::COMPUTER_VOICE);
    bench.layer.reply_work(voice, &work.id, crate::talk::system::Reply::Yes).await;
    assert!(bench.layer.works.get(&work.id).unwrap().question.is_some(), "it waits for a yes that counts");
    // The admin's tap in the app's window.
    let mut tap = admin.from_place(Place::Window);
    tap.via = crate::talk::origin::Via::Text;
    bench.layer.reply_work(tap, &work.id, crate::talk::system::Reply::Yes).await;
    let said = asked.await.unwrap().unwrap();
    assert!(lines(&said) == 2 && said.ends_with("the sound left the home."), "{said}");
    assert!(bench.call(HEAR, given).await.is_ok(), "once for a task");
}

#[tokio::test]
async fn a_file_of_another_computer_is_sent_once_to_its_own_address() {
    let bench = with_recordings();
    let ears = speech(false);
    bench.line.set_speech(&ears);
    let send = json!({ "send": true, "file": "C:\\Записи\\Встреча.wav" });
    assert!(bench.call(HEAR, send.clone()).await.is_err(), "the address is not known yet");
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("host", "192.168.0.5:7780".parse().unwrap());
    bench.line.note_reached(&bench.agent, &headers);
    let said = bench.call(HEAR, send).await.unwrap();
    let token = said.split("http://192.168.0.5:7780/mcp/sound/").nth(1).unwrap().lines().next().unwrap();
    let name = said.split("with file: ").nth(1).unwrap().trim_end_matches('.').to_string();
    assert!(token.len() == 48 && name.starts_with(SENT), "{said}");
    let early = bench.call(HEAR, json!({ "file": name })).await.unwrap_err();
    assert!(early.contains("not here"), "{early}");

    let sounds = &bench.line.sounds;
    assert_eq!(sounds.take("нет", axum::body::Body::empty()).await.unwrap_err().0, 404);
    // Nothing came: the address stands for another try.
    assert_eq!(sounds.take(token, axum::body::Body::empty()).await.unwrap_err().0, 400);
    let bytes = std::fs::read(bench.dir.path().join("DuoWave/Documents/запись.wav")).unwrap();
    assert!(sounds.take(token, bytes.clone().into()).await.unwrap().contains(&name));
    assert_eq!(sounds.take(token, bytes.into()).await.unwrap_err().0, 404, "once");
    let said = bench.call(HEAR, json!({ "file": name })).await.unwrap();
    assert!(said.starts_with("What is said in «Встреча.wav»") && lines(&said) == 2, "{said}");
    // Another agent's key knows nothing of it.
    let other = Principal { id: "ffffffffffff".into(), ..bench.agent.clone() };
    let args = json!({ "file": name });
    assert!(bench.line.call(&other, HEAR, args.as_object().unwrap()).await.is_err());
}

/// One key has a few files here at most, the oldest goes, and all go with time.
#[test]
fn the_files_sent_do_not_pile_up() {
    let dir = tempfile::tempdir().unwrap();
    let sounds = Sounds::default();
    assert!(sounds.wait_for("a", None).is_err(), "no place for them");
    *locked(&sounds.dir) = Some(dir.path().into());
    let mut files = Vec::new();
    for n in 0..SENT_AT_ONCE + 2 {
        let (name, token) = sounds.wait_for("a", Some(&format!("{n}.m4a"))).unwrap();
        let file = sounds.begin(&token).unwrap();
        assert!(sounds.begin(&token).is_none(), "one at a time");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(sounds.over(&token, true).as_deref(), Some(name.as_str()));
        files.push((name, file));
    }
    assert!(sounds.of("a", &files[0].0).is_none() && !files[0].1.exists());
    let last = sounds.of("a", &files.last().unwrap().0).unwrap();
    assert!(last.title == "6.m4a" && last.file.extension().unwrap() == "m4a" && last.file.exists());
    let Some(long_ago) = Instant::now().checked_sub(KEPT + Duration::from_secs(1)) else { return };
    locked(&sounds.kept).iter_mut().for_each(|sent| sent.at = long_ago);
    sounds.sweep(None);
    assert!(locked(&sounds.kept).is_empty() && !last.file.exists());
}
