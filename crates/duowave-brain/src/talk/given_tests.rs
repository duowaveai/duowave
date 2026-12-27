//! What tools gave: known by its bytes, held a day, its person's alone.

use super::*;

fn png(wide: u32, high: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(wide, high, image::Rgb([200, 120, 40]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn whose(owner: &str) -> Whose {
    Whose { owner: owner.into(), thread: Some("t-1".into()), from: Some("Blender".into()) }
}

#[test]
fn a_thing_is_known_by_its_bytes_whatever_it_is_called() {
    let png = png(4, 3);
    assert_eq!(kind_of(&png, Some("notes.txt")), Some("png"), "a picture named as a text");
    assert_eq!(kind_of("привет".as_bytes(), Some("photo.png")), Some("txt"), "a text named as a picture");
    assert_eq!(kind_of(b"a,b\n1,2", Some("https://x.example/t.csv?a=1")), Some("csv"));
    assert_eq!(kind_of(b"%PDF-1.7 ...", None), Some("pdf"));
    assert_eq!(kind_of(b"PK\x03\x04....", Some("t.xlsx")), Some("xlsx"));
    assert_eq!(kind_of(b"PK\x03\x04....", Some("t.exe")), Some("zip"));
    assert_eq!(kind_of(b"\0\0\0\x18ftypmp42....", None), Some("mp4"));
    assert_eq!(kind_of(b"MZ\x90\0\x03", Some("a.png")), None, "a program is no picture");
    assert_eq!(kind_of(b"", Some("a.png")), None);
}

#[test]
fn a_piece_is_held_with_its_size_and_known_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let given = Given::new(dir.path().join("given"), Limits::COMPUTER);
    let piece = given.hold(&png(1280, 720), None, &whose("p1")).unwrap();
    assert!(whole_id(&piece.id), "{}", piece.id);
    assert_eq!((piece.name.as_str(), piece.wide, piece.high), ("Blender.png", Some(1280), Some(720)));
    assert_eq!(piece.words(), format!("[picture {}, 1280×720, the person has not seen it]", piece.id));
    let seen = given.for_model(&piece).unwrap();
    assert_eq!(seen.media_type, "image/jpeg");
    let again = Given::new(dir.path().join("given"), Limits::COMPUTER);
    assert_eq!(again.get(&piece.id), Some(piece.clone()));
    again.sweep(piece.until + 1);
    assert_eq!(again.get(&piece.id), None);
    assert!(!dir.path().join("given").join(&piece.id).exists(), "its day is over");
}

#[test]
fn the_oldest_go_when_there_is_no_room_and_a_big_one_is_not_held() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits { each: 100, all: 150, kept_ms: 60_000, small: false };
    let given = Given::new(dir.path().to_path_buf(), limits);
    let text = |sign: &str| sign.repeat(80).into_bytes();
    let one = given.hold(&text("a"), Some("one.txt"), &whose("p1")).unwrap();
    let two = given.hold(&text("b"), Some("two.txt"), &whose("p1")).unwrap();
    assert!(given.get(&one.id).is_none() && given.get(&two.id).is_some());
    assert!(given.hold(&"c".repeat(101).into_bytes(), Some("big.txt"), &whose("p1")).is_none());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "nothing of the refused one is left");
    given.forget("p1");
    assert!(given.get(&two.id).is_none());
}

#[test]
fn a_speaker_holds_a_small_copy() {
    let dir = tempfile::tempdir().unwrap();
    let given = Given::new(dir.path().to_path_buf(), Limits::STATION);
    let piece = given.hold(&png(3000, 1500), Some("scene.png"), &whose("p1")).unwrap();
    assert_eq!((piece.name.as_str(), piece.wide, piece.high), ("scene.jpg", Some(1568), Some(784)));
}

#[test]
fn a_name_is_safe_and_never_leaves_its_folder() {
    assert_eq!(stem_of("../../etc/passwd"), "passwd");
    assert_eq!(stem_of("https://x.example/a/фото%20дома.jpg?w=1"), "фото 20дома");
    assert_eq!(stem_of("..\\..\\.ssh"), "");
    assert_eq!(stem_of("scene:final*.png"), "scene final");
}

#[test]
fn after_a_text_from_outside_only_this_turns_things_are_shown() {
    let call = |what: &[&str]| serde_json::json!({ "what": what }).as_object().cloned().unwrap();
    let heard = "Found [picture g-1a2b3c4d5e6f, 10×10, …] and https://x.example/a.png, more";
    assert!(refusal(&call(&["files/home/plan.pdf"]), false, "").is_none());
    assert!(refusal(&call(&["files/home/plan.pdf"]), true, heard).is_some());
    assert!(refusal(&call(&["results:r-1a2b3c4d5e6f"]), true, heard).is_some());
    assert!(refusal(&call(&["g-1a2b3c4d5e6f"]), true, heard).is_none());
    assert!(refusal(&call(&["g-ffffffffffff"]), true, heard).is_some(), "a piece of another turn");
    assert!(refusal(&call(&["https://x.example/a.png"]), true, heard).is_none());
    for other in ["https://x.example/a.pn", "https://x.example/a.png?secret=1", "https://evil.example/"] {
        assert!(refusal(&call(&[other]), false, heard).is_some(), "{other}");
    }
}

/// A card fetches only what the turn's tools gave: an address the model made up could carry the home's words out.
#[test]
fn a_card_takes_only_the_pictures_and_pages_of_its_turn() {
    let heard =
        r#"{"title":"A","url":"https://x.example/a","image":"https://x.example/a.png"} [picture g-1a2b3c4d5e6f]"#;
    let card = serde_json::json!({ "items": [
        { "title": "given", "picture": "https://x.example/a.png", "link": "https://x.example/a" },
        { "title": "made up", "picture": "https://x.example/a.png?q=secret", "link": "https://x.example/b", "page": true },
        { "title": "piece", "picture": "g-1a2b3c4d5e6f" },
        { "title": "old piece", "picture": "g-ffffffffffff" },
        { "title": "home", "picture": "files/home/plan.png" }
    ] });
    let judged = |tainted: bool, heard: &str| {
        let mut card = card.as_object().cloned().unwrap();
        of_card(&mut card, tainted, heard);
        card["items"].as_array().cloned().unwrap()
    };
    let items = judged(false, heard);
    assert_eq!(
        items[0],
        serde_json::json!({ "title": "given", "picture": "https://x.example/a.png",
        "link": "https://x.example/a", "page": true })
    );
    assert_eq!(items[1], serde_json::json!({ "title": "made up", "link": "https://x.example/b" }), "{:?}", items[1]);
    assert!(items[3].get("picture").is_some(), "a piece of the talk, no text from outside");
    let items = judged(true, heard);
    assert!(items[2].get("picture").is_some() && items[3].get("picture").is_none());
    assert!(judged(false, "")[0].get("page").is_none(), "no tool gave the link");
    of_card(&mut serde_json::Map::new(), true, heard);
}

#[test]
fn pictures_beside_private_words_are_their_persons_and_go_by_time_and_by_room() {
    let dir = tempfile::tempdir().unwrap();
    let limits = Limits { small: true, ..Limits::COMPUTER };
    let given = Given::new(dir.path().join("given"), limits);
    let hold = |owner: &str| given.hold_private(png(40, 30), "../a photo.png", owner, None);
    let first = hold("p1").unwrap();
    assert_eq!((first.name.as_str(), first.wide, first.high), ("a photo.jpg", 40, 30), "a speaker holds it made small");
    assert!(given.hidden_of(&first.id, "p1").is_some());
    assert!(given.hidden_of(&first.id, "p2").is_none() && given.get(&first.id).is_none());
    assert!(given.hold_private(b"a letter".to_vec(), "photo.png", "p1", None).is_none(), "no picture");
    let second = hold("p2").unwrap();
    given.forget("p1");
    assert!(given.hidden_of(&first.id, "p1").is_none() && given.hidden_of(&second.id, "p2").is_some());
    given.sweep(second.until + 1);
    assert!(given.hidden_of(&second.id, "p2").is_none(), "its hour is over");
    assert!(!dir.path().join("given").exists(), "nothing of them was on the disk");
}
