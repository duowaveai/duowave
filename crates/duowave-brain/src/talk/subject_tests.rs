use super::*;
use crate::talk::attach::Kind;

fn thing(name: &str) -> Thing {
    let title = name.rsplit('/').next().unwrap_or(name).to_string();
    Thing { name: name.into(), file: PathBuf::from(format!("/home/{name}")), title, open: true }
}

fn chat() -> TalkOf {
    TalkOf::Person("anna".into())
}

fn names(taken: Option<(Vec<Thing>, Option<String>, bool)>) -> Option<(Vec<String>, bool)> {
    taken.map(|(things, _, seen)| (things.into_iter().map(|thing| thing.name).collect(), seen))
}

#[test]
fn the_first_three_phrases_see_it_and_a_phrase_asked_twice_is_one() {
    let subjects = Subjects::default();
    subjects.set(&chat(), vec![thing("files/home/Chat/cat.png")], None, 1_000);
    for (phrase, seen) in [("a", true), ("a", true), ("b", true), ("c", true), ("d", false), ("c", true), ("e", false)]
    {
        let taken = names(subjects.take(&chat(), Some(phrase), 2_000));
        assert_eq!(taken, Some((vec!["files/home/Chat/cat.png".to_string()], seen)), "{phrase}");
    }
    assert_eq!(subjects.take(&TalkOf::Person("ivan".into()), Some("a"), 2_000), None, "another talk");
}

#[test]
fn it_is_seen_for_half_an_hour_named_for_two_and_then_over() {
    let subjects = Subjects::default();
    subjects.set(&chat(), vec![thing("files/a.png")], None, 0);
    assert!(subjects.take(&chat(), None, windows::SIGHT - 1).unwrap().2);
    assert!(!subjects.take(&chat(), None, windows::SIGHT).unwrap().2);
    assert!(subjects.take(&chat(), None, windows::SUBJECT).is_none());
}

#[test]
fn the_last_thing_wins_and_the_open_one_starts_once() {
    let subjects = Subjects::default();
    subjects.set(&chat(), vec![thing("files/a.png")], Some("m-1".into()), 0);
    subjects.point(&chat(), thing("results:r-1"), 10);
    for phrase in ["a", "b", "c", "d"] {
        subjects.point(&chat(), thing("results:r-1"), 20);
        let (things, marks, seen) = subjects.take(&chat(), Some(phrase), 20).unwrap();
        assert_eq!((things[0].name.as_str(), marks), ("results:r-1", None));
        assert_eq!(seen, phrase != "d", "an open window does not begin the count again");
    }
    // What was spoken of just now stays beside what a run brought; what was long ago does not.
    subjects.join(&chat(), vec![thing("results:r-2")], 30);
    assert_eq!(names(subjects.take(&chat(), Some("e"), 30)).unwrap().0, ["results:r-2", "results:r-1"]);
    subjects.join(&chat(), vec![thing("results:r-3")], 30 + windows::SIGHT);
    assert_eq!(names(subjects.take(&chat(), Some("f"), 30 + windows::SIGHT)).unwrap().0, ["results:r-3"]);
}

#[test]
fn a_file_the_person_sent_stays_open_when_it_is_shown_by_its_name() {
    let subjects = Subjects::default();
    subjects.set(&chat(), vec![thing("files/a.png")], None, 0);
    subjects.set(&chat(), vec![Thing { open: false, ..thing("files/a.png") }], None, 1);
    assert!(subjects.take(&chat(), None, 2).unwrap().0[0].open);
    subjects.set(&chat(), vec![Thing { open: false, ..thing("files/b.png") }], None, 3);
    assert!(!subjects.take(&chat(), None, 4).unwrap().0[0].open);
}

fn shot(name: &str, what: What) -> Shot {
    Shot { of: name.into(), name: name.into(), what, picture: LlmPicture::jpeg(vec![1]) }
}

#[test]
fn the_words_say_which_picture_is_which() {
    assert_eq!(order(&[]), None);
    assert_eq!(order(&[shot("cat.png", What::Whole)]), None, "one picture needs no list");
    let long = Some(8_000);
    let shots = [
        shot("cat.png", What::Whole),
        shot("film.mp4", What::Frame { at: 500, long }),
        shot("film.mp4", What::Frame { at: 1_550, long }),
        shot("", What::Mark(1)),
        shot("", What::Mark(3)),
    ];
    let said = order(&shots).unwrap();
    assert!(
        said.starts_with(
            "The pictures, in order: 1 is «cat.png»; 2–3 are of the film «film.mp4», 1:20 long, at 0:05, 0:15.5; 4–5 \
             are the place of the person's mark 1, 3."
        ),
        "{said}"
    );
    assert!(said.ends_with("for what is said in it call `look_at` with `hear`: true."));
    assert_eq!((clock(0), clock(372_700)), ("0:00".to_string(), "1:02:07".to_string()));
}

#[test]
fn a_file_is_looked_at_by_its_kind() {
    for (name, sight) in [
        ("cat.PNG", Sight::Picture),
        ("photo.heic", Sight::Picture),
        ("film.mp4", Sight::Film),
        ("film.MOV", Sight::Film),
        ("film.mkv", Sight::Film),
        ("table.csv", Sight::None),
        ("no kind", Sight::None),
    ] {
        assert_eq!(sight_of(name), sight, "{name}");
    }
    assert!(sound_of("Запись.M4A") && sound_of("a.flac") && !sound_of("film.mp4") && !sound_of("m4a"));
}

/// A picture goes made small; one that does not open and one of a closed folder stay names.
#[test]
fn a_picture_goes_made_small_and_a_withheld_one_never() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(3000, 1000, image::Rgb([20, 120, 200]))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .unwrap();
    std::fs::write(dir.path().join("cat.png"), bytes.into_inner()).unwrap();
    let file = |name: &str, content: Content| AttachedFile {
        id: format!("a-{name}"),
        name: name.into(),
        place: format!("Chat/{name}"),
        address: format!("files/home/Chat/{name}"),
        path: dir.path().join(name),
        size: 1,
        kind: Kind::Picture,
        content,
    };
    let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
    let sent = [file("cat.png", Content::Picture), file("broken.png", Content::Picture)];
    let things: Vec<Thing> = sent.iter().map(Thing::of_file).collect();
    let shots = layer.shots_of(&things, &[], FRAMES);
    assert_eq!(shots.len(), 1, "a picture that does not open stays a name");
    assert_eq!((shots[0].name.as_str(), &shots[0].what), ("files/home/Chat/cat.png", &What::Whole));
    let small = image::load_from_memory(&shots[0].picture.bytes).unwrap();
    assert_eq!((small.width(), small.height()), (1568, 523));

    let key = TalkKey::new(chat());
    let origin = Origin::computer(crate::talk::Activator::Text);
    layer.spoken_of(&key, &sent[..1], &origin);
    let before = layer.before(&key, None, true).unwrap();
    assert_eq!(before.pictures.len(), 1);
    assert!(before.words.contains("the picture «cat.png» (files/home/Chat/cat.png). You see it with this message."));
    let blind = layer.before(&key, None, false).unwrap();
    assert!(blind.pictures.is_empty() && blind.words.contains("You do not see pictures"));
    assert_eq!(layer.before(&key, None, true).unwrap().pictures.len(), 1);
    let later = layer.before(&key, None, true).unwrap();
    assert!(later.pictures.is_empty() && later.words.contains("call `look_at`"), "{}", later.words);

    layer.subject_over(&key);
    layer.spoken_of(&key, &[file("cat.png", Content::Withheld)], &origin);
    let closed = layer.before(&key, None, true).unwrap();
    assert!(closed.pictures.is_empty() && closed.words.contains("closed to a model in the cloud"));
}

/// The owner's check of 25.12: a film sent for one question went to «Найди фильмы на вечер» and to the cinema's
/// programme. A file goes with the phrase it came with, or with the one whose task names it.
#[test]
fn a_file_goes_to_a_task_with_its_own_phrase_or_by_its_name() {
    let layer = TalkLayer::new(None, crate::core::events::EventBus::new());
    let film = AttachedFile {
        id: "a-1".into(),
        name: "clip.mp4".into(),
        place: "Chat/clip.mp4".into(),
        address: "files/home/Chat/clip.mp4".into(),
        path: PathBuf::from("/home/Chat/clip.mp4"),
        size: 1,
        kind: Kind::Other,
        content: Content::Film,
    };
    let said = |turn: &str| {
        let origin = Origin { turn: Some(turn.into()), ..Origin::computer(crate::talk::Activator::Text) };
        layer.works().phrase_said(&origin, turn);
        std::thread::sleep(std::time::Duration::from_millis(2));
        origin
    };
    let paths =
        |origin: &Origin| -> Vec<PathBuf> { layer.files_with(origin).into_iter().map(|file| file.path).collect() };
    let with_film = said("what is this film?");
    layer.attached(&with_film, std::slice::from_ref(&film));
    let about_else = said("find films for tonight");
    assert_eq!(paths(&with_film), std::slice::from_ref(&film.path), "its own phrase, though another was said after it");
    assert!(paths(&about_else).is_empty(), "a task about something else gets no file");

    let gif = said("make a GIF of it");
    assert!(layer.named_with(&gif, &["clip.mp4".into()]).is_empty());
    assert_eq!(paths(&gif), std::slice::from_ref(&film.path));
    assert_eq!(layer.named_with(&gif, &["other.mp4".into()]), ["other.mp4"], "no such file here");

    // «Чутьё» gives the phrase away and says the task is done with what the talk is about.
    layer.subjects.set(&layer.talk_of(&gif), vec![Thing::of_file(&film)], None, now_ms());
    let sound = said("take the sound out of it");
    assert!(paths(&sound).is_empty());
    layer.about_goes_with(&sound);
    assert_eq!(paths(&sound), std::slice::from_ref(&film.path));
}
