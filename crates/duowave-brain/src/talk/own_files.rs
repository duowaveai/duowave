//! A file of the person's own folder (docs/plans/file-marks.md, section 10): a run changed it in a copy, the changed one
//! is the next version of its result, and the folder has the old one until a press. Here the store does what was pressed:
//! into the folder, beside, back. The files themselves go by `files/put.rs`; who may press, and where from, is the
//! routes' to say (duowave-apps, client/own_files.rs).

use std::path::{Path, PathBuf};

use serde_json::json;

use super::results::{is_file, of_a_person, Kept, Results};
use crate::course::{self, kinds, Event, How};
use crate::files::{same_sort, what, Going, No, Step};

/// A result and the version of it that a press takes.
#[derive(Debug, Clone)]
pub struct Pressed {
    pub kept: Kept,
    pub version: u32,
}

/// Why nothing was done: which of them, by its title, and the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub title: String,
    pub no: No,
}

impl Results {
    /// What lies in the folder and what waits to take its place, of one that waits.
    pub fn both(&self, known: &Kept) -> Option<(PathBuf, PathBuf)> {
        let there = self.place_of(&known.of.id)?;
        let version = self.version(&known.id, known.version)?;
        Some((there, self.file_of(known, &version)?))
    }

    /// Whether the version that waits is of the same kind as the file: a JPEG does not take the place of a PNG.
    pub fn takes_its_place(&self, known: &Kept) -> bool {
        let name = self.version(&known.id, known.version).and_then(|version| version.name);
        name.is_some_and(|name| same_sort(&name, &known.of.id))
    }

    /// Whether it is a file of the person's own folder: an agent changes those in a copy.
    pub fn is_of_own_folder(&self, known: &Kept) -> bool {
        is_file(&known.kind) && of_a_person(&known.of.id)
    }

    /// The bus address of a place in the home's folders.
    pub fn address_of_place(&self, place: &Path) -> Option<String> {
        self.address_at(place)
    }

    /// Whether the folder has what a press put there, and the file before it can go back.
    pub fn can_go_back(&self, known: &Kept) -> bool {
        let file = known.file.as_deref().filter(|_| is_file(&known.kind)).and_then(|file| self.history().file(file));
        file.is_some_and(|file| self.history().before_put(&file).is_some())
    }

    /// The other things of its task that wait for a press too.
    pub fn waiting_with(&self, known: &Kept) -> Vec<Kept> {
        let Some(task) = known.task.as_deref() else { return Vec::new() };
        let mut all = self.of_task(task);
        all.retain(|other| other.id != known.id && other.removed_at.is_none() && self.waits(other));
        all
    }

    fn goings(&self, pressed: &[Pressed]) -> Result<Vec<Going>, Refused> {
        let going = |Pressed { kept, version }: &Pressed| {
            let refused = || Refused { title: kept.title.clone(), no: No::Gone };
            let held = self.version(&kept.id, *version).and_then(|version| version.file_version);
            let place = self.goes_to(&kept.of.id).filter(|_| is_file(&kept.kind));
            let file = kept.file.clone();
            match (file, held, place) {
                (Some(file), Some(version), Some(place)) => Ok(Going { file, version, place }),
                _ => Err(refused()),
            }
        };
        pressed.iter().map(going).collect()
    }

    fn pressed_step(&self, what: &'static str, pressed: &[Pressed], who: &str) -> Step {
        let label = pressed.first().and_then(|one| self.label_of(&one.kept));
        Step::new(what, course::person(who), How::Said).label(label)
    }

    /// «Заменить в папке»: all of them or none. `anyway`: also over a file the person changed meanwhile.
    pub fn put_into_folder(&self, pressed: &[Pressed], anyway: bool, who: &str) -> Result<(), Refused> {
        let _one = self.writing();
        let goings = self.goings(pressed)?;
        let step = self.pressed_step(what::PUT, pressed, who);
        let now = self.history().put(&goings, anyway, &step).map_err(|(at, no)| refused(pressed, at, no))?;
        for ((one, going), now) in pressed.iter().zip(&goings).zip(now) {
            if now != going.version {
                // What the person had changed there is a version too, and what was put is the one after it.
                self.found_changed(&one.kept, &going.place);
            }
        }
        self.told_of_files(pressed, what::PUT, who);
        Ok(())
    }

    /// «Положить рядом»: under a free name in the same folder; several go into a new folder there, called `folder`. Where
    /// each lies now.
    pub fn put_beside(&self, pressed: &[Pressed], folder: &str, who: &str) -> Result<Vec<PathBuf>, Refused> {
        let _one = self.writing();
        let goings = self.goings(pressed)?;
        let step = self.pressed_step(what::BESIDE, pressed, who);
        let made = self.history().beside(&goings, folder, &step).map_err(|(at, no)| refused(pressed, at, no))?;
        for (going, place) in goings.iter().zip(&made) {
            if let Some(address) = self.address_at(place) {
                let step = Step::new(what::CAME, course::person(who), How::Said);
                self.history().is_copy_of(&address, place, going, &step);
            }
        }
        self.told_of_files(pressed, what::BESIDE, who);
        Ok(made)
    }

    /// «Вернуть прежний»: what lay there before the press lies there again, and the version that was put waits once more.
    pub fn take_back(&self, known: &Kept, who: &str) -> Result<(), Refused> {
        let _one = self.writing();
        let pressed = [Pressed { kept: known.clone(), version: known.version }];
        let going = self.goings(&pressed)?.remove(0);
        let step = self.pressed_step(what::RETURNED, &pressed, who);
        let back = self.history().put_back(&[(going.file, going.place)], &step);
        back.map_err(|(at, no)| refused(&pressed, at, no))?;
        self.told_of_files(&pressed, what::RETURNED, who);
        Ok(())
    }

    fn told_of_files(&self, pressed: &[Pressed], what: &str, who: &str) {
        let of = course::current().unwrap_or_else(|| course::NONE.into());
        let first = pressed.first().map(|one| one.kept.title.clone()).unwrap_or_default();
        let event = Event::new(of, kinds::FILE_PUT, course::person(who), How::Said)
            .work(pressed.first().and_then(|one| one.kept.work.clone()).unwrap_or_default())
            .text(first)
            .data(json!({ "what": what, "files": pressed.len() }));
        self.course().write(event);
        for one in pressed {
            self.changed(&one.kept);
        }
    }
}

fn refused(pressed: &[Pressed], at: usize, no: No) -> Refused {
    Refused { title: pressed.get(at).map(|one| one.kept.title.clone()).unwrap_or_default(), no }
}
