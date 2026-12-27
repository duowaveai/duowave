//! Pictures and files an app's answer shows (docs/plugins/AUTHORING.md, `show`; docs/plans/show-in-chat.md, section 6a):
//! `show: ["files/app/<id>/a.jpg"]`, or a path inside the app's own folder, beside `say`.
//!
//! - **Only the app's own files,** and of a person's part of its folder (`people/<id>`, person.rs) only for that person.
//! - **An answer that is not private** gives pieces, as a connection's tool does (`talk/given.rs`): a model shows them
//!   with `show_in_chat`, a phrase's answer shows them itself.
//! - **Beside private words** a picture is held in memory for the screen that asked (`Given::hold_private`). A model
//!   sees it only where the app lets it read the words, and with `home` never one in the cloud. Whatever is no picture
//!   is opened in the app: it is left out.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use serde_json::Value;

use super::controller::PluginHost;
use super::person::whose_file;
use crate::core::identity::{Principal, PrincipalKind};
use crate::core::private::{model_may_read, Private, Thing};
use crate::dialog::llm::LlmPicture;
use crate::talk::chat::{owner_of, Chat};
use crate::talk::given::{Given, Piece, Whose, A_CALL};
use crate::talk::threads::HOUSEHOLD;
use crate::utils::preview;

/// Where the apps' files lie, and the chat they are shown in.
pub struct ShowLinks {
    root: PathBuf,
    chat: Weak<Chat>,
}

/// What an answer showed.
#[derive(Debug, Default)]
pub struct Shows {
    /// Held as what a tool gave; empty beside private words.
    pub pieces: Vec<Piece>,
    /// Pictures made small, for a model that may see them.
    pub pictures: Vec<LlmPicture>,
    /// Held in memory beside private words.
    pub things: Vec<Thing>,
}

impl Shows {
    /// The pieces named for a model, under the app's own answer.
    pub fn named(&self, text: String) -> String {
        self.pieces.iter().fold(text, |text, piece| format!("{text}\n{}", piece.words()))
    }
}

/// How the files of an answer are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct How {
    private: bool,
    /// A screen shows the private words: without one their pictures are for nobody.
    on_screen: bool,
    model_sees: bool,
}

impl PluginHost {
    pub fn set_show(&self, root: PathBuf, chat: &Arc<Chat>) {
        let _ = self.show.set(ShowLinks { root, chat: Arc::downgrade(chat) });
    }

    /// Takes `show` out of an app's answer and holds the files it names for `who`. `on_screen`: the answer is read, not
    /// only heard.
    pub(super) async fn shows(
        &self,
        plugin: &str,
        answer: &mut Value,
        who: Option<&Principal>,
        on_screen: bool,
    ) -> Shows {
        let mark = answer.get("private").cloned();
        let private = Private::of(mark.as_ref(), String::new);
        let cloud = self.model_in_cloud();
        let model_sees = match &private {
            Some(private) => model_may_read(mark.as_ref()) && !(private.home && cloud),
            None => true,
        };
        let named = match answer.as_object_mut().and_then(|answer| answer.remove("show")) {
            Some(Value::Array(named)) => named,
            Some(other) => {
                // A field of the app's own by this name stays in its answer.
                answer["show"] = other;
                return Shows::default();
            }
            None => return Shows::default(),
        };
        let given = self.show.get().and_then(|links| Some((links, links.chat.upgrade()?.given()?.clone())));
        let Some((links, given)) = given else { return Shows::default() };
        let person = who.filter(|who| who.kind == PrincipalKind::User).map(|who| who.id.clone());
        let named = named.iter().filter_map(Value::as_str).take(A_CALL);
        let files: Vec<PathBuf> =
            named.filter_map(|name| file_of(&links.root, plugin, name, person.as_deref())).collect();
        let whose = Whose {
            owner: who.map_or_else(|| HOUSEHOLD.to_string(), owner_of),
            thread: None,
            from: self.installed(plugin).map(|package| package.manifest.title.clone()),
        };
        let how = How { private: private.is_some(), on_screen, model_sees };
        tokio::task::spawn_blocking(move || held(&given, &files, &whose, how)).await.unwrap_or_default()
    }

    /// What a phrase's answer shows stands under it in the chat.
    pub(super) fn show_under(&self, origin: &crate::core::origin::Origin, pieces: &[Piece]) {
        let Some(chat) = self.show.get().and_then(|links| links.chat.upgrade()).filter(|_| !pieces.is_empty()) else {
            return;
        };
        let thing = |piece: &Piece| crate::talk::shown::Thing::Piece { id: piece.id.clone(), title: None };
        chat.note_shown(origin, pieces.iter().map(thing).collect());
    }
}

/// The file an app names, when it is the app's own and this person may have it. A link out of the folder leads nowhere.
fn file_of(root: &Path, plugin: &str, named: &str, person: Option<&str>) -> Option<PathBuf> {
    let own = format!("files/app/{plugin}/");
    let inside = match named.strip_prefix(&own) {
        Some(inside) => inside,
        None if named.starts_with("files/") => return None,
        None => named,
    };
    let parts: Vec<&str> = inside.split('/').filter(|part| !part.is_empty()).collect();
    let plain = |part: &&str| !part.starts_with('.') && !part.contains(['\\', ':']);
    if parts.is_empty() || !parts.iter().all(plain) || whose_file(inside).is_some_and(|whose| Some(whose) != person) {
        return None;
    }
    let folder = root.join(plugin).canonicalize().ok()?;
    let file = parts.iter().fold(folder.clone(), |path, part| path.join(part)).canonicalize().ok()?;
    // A link into another person's part is refused by where it leads.
    let leads = file.strip_prefix(&folder).ok()?.to_string_lossy().into_owned();
    let theirs = whose_file(&leads).is_some_and(|whose| Some(whose) != person);
    let small = std::fs::metadata(&file).is_ok_and(|meta| meta.is_file() && meta.len() <= preview::SOURCE_MOST);
    (!theirs && small).then_some(file)
}

fn held(given: &Given, files: &[PathBuf], whose: &Whose, how: How) -> Shows {
    let mut shows = Shows::default();
    for file in files {
        let Ok(bytes) = std::fs::read(file) else { continue };
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if !how.private {
            let Some(piece) = given.hold(&bytes, Some(&name), whose) else { continue };
            shows.pictures.extend(given.for_model(&piece));
            shows.pieces.push(piece);
            continue;
        }
        if how.model_sees {
            shows.pictures.extend(preview::of_bytes(&bytes, preview::MODEL_SIDE).ok().map(LlmPicture::jpeg));
        }
        if how.on_screen {
            shows.things.extend(given.hold_private(bytes, &name, &whose.owner, whose.from.clone()));
        }
    }
    shows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::given::Limits;

    fn png() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 3).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn an_app_shows_its_own_files_and_a_persons_only_to_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for file in ["mail/a.png", "mail/people/anna/b.png", "other/c.png"] {
            std::fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
            std::fs::write(root.join(file), png()).unwrap();
        }
        let may = |named: &str, person: Option<&str>| file_of(root, "mail", named, person).is_some();
        assert!(may("a.png", None) && may("files/app/mail/a.png", Some("boris")));
        assert!(may("people/anna/b.png", Some("anna")));
        for (named, person) in [
            ("people/anna/b.png", Some("boris")),
            ("People/anna/b.png", Some("boris")),
            ("people/anna/b.png", None),
            ("../other/c.png", Some("anna")),
            ("files/app/other/c.png", Some("anna")),
            ("files/home/c.png", Some("anna")),
            ("/etc/hosts", Some("anna")),
            ("none.png", Some("anna")),
            ("", None),
        ] {
            assert!(!may(named, person), "{named} for {person:?}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("other/c.png"), root.join("mail/out.png")).unwrap();
            std::os::unix::fs::symlink(root.join("mail/people/anna/b.png"), root.join("mail/hers.png")).unwrap();
            assert!(!may("out.png", Some("anna")), "a link out of the folder");
            assert!(!may("hers.png", Some("boris")) && may("hers.png", Some("anna")), "a link to a person's file");
        }
    }

    #[test]
    fn a_picture_beside_private_words_is_only_in_memory() {
        let dir = tempfile::tempdir().unwrap();
        let (photo, text) = (dir.path().join("photo.png"), dir.path().join("letter.txt"));
        std::fs::write(&photo, png()).unwrap();
        std::fs::write(&text, "a letter").unwrap();
        let store = dir.path().join("given");
        let given = Given::new(store.clone(), Limits::COMPUTER);
        let whose = Whose { owner: "anna".into(), thread: None, from: Some("Mail".into()) };
        let files = [photo, text];
        let private = How { private: true, on_screen: true, model_sees: false };
        let shows = held(&given, &files, &whose, private);
        assert_eq!((shows.things.len(), shows.pieces.len(), shows.pictures.len()), (1, 0, 0), "{shows:?}");
        assert!(!store.exists() || std::fs::read_dir(&store).unwrap().next().is_none(), "nothing on the disk");
        let id = &shows.things[0].id;
        assert!(given.hidden_of(id, "anna").is_some() && given.hidden_of(id, "boris").is_none());
        assert!(given.get(id).is_none(), "no piece: it can be put on no line");
        let heard = held(&given, &files, &whose, How { on_screen: false, ..private });
        assert!(heard.things.is_empty(), "by voice there is no picture");
        assert_eq!(held(&given, &files, &whose, How { model_sees: true, ..private }).pictures.len(), 1);
        let open = held(&given, &files, &whose, How { private: false, on_screen: true, model_sees: true });
        assert_eq!((open.pieces.len(), open.things.len()), (2, 0));
        assert!(open.named("Here.".into()).contains(&open.pieces[1].id));
    }
}
