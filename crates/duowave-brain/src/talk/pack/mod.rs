//! The language packs of the talk: the words that depend on the language, one file per language
//! (`gateway/locales/talk/<code>.json`, docs/plans/multilingual-speech.md, «Talk packs into the format»). The
//! assistant of a talk without a station — its name, who it is and how it speaks on a computer (docs/plans/mic-mode.md,
//! «Подсказка без колонки») — and the talk layer's words (docs/plans/audio-interface.md, «Правила работы и пакет
//! языка»): the block «Сейчас», the ready phrases of the works, the words its rules catch. The frame knows no words:
//! whatever a rule or a phrase says comes from here. The ready phrases are impersonal or in the future tense — the
//! character may be of any gender and have any name.
//!
//! `ru` and `en` are built in; every other language comes from our server through the packs' foundation
//! (`duowave_base::locale::packs`). A language without a pack takes the English one (the fallback of
//! `docs/plans/i18n.md`). A pack is read into the structs below (`leak.rs`) and checked (`check.rs`): every pattern
//! compiles and names only the groups the talk reads, every example is taken by its own rule, the numbers' forms cover
//! the language, every template has the English pack's slots.

mod check;
mod leak;

use std::collections::BTreeMap;
use std::sync::Once;

use crate::locale::packs::{self, Kind, Parsed, Spec};
use crate::memory::text::Lang;
use leak::{words, Leak, Ways};

/// The highest talk pack format this build reads. Format 2 (docs/plans/agent-first.md, stage 5): the hand-over's
/// lines, the workshop's door and old build words gone; a format 1 pack still reads (`leak::RETIRED`, `leak::ADDED`).
pub const FORMAT: u32 = 2;

/// The packs built in, by language code.
const BUILT_IN: &[(&str, &str)] = &[
    ("ru", include_str!("../../../../../gateway/locales/talk/ru.json")),
    ("en", include_str!("../../../../../gateway/locales/talk/en.json")),
];

words! {
    pub struct Pack {
        /// The pack's language: its code, from the header.
        pub language: &'static str,
        /// The built-in assistant's name where no station gives it one.
        pub name: &'static str,
        /// The built-in assistant's card in the panel.
        pub description: &'static str,
        /// Who the built-in assistant is: the first line of its prompt, before its regulators' lines.
        pub persona: &'static str,
        /// How any character speaks on a computer: every answer is said aloud, the microphone opens by the button.
        pub voice_rules: &'static [&'static str],
        /// What a computer has not: said after the rules.
        pub here: &'static str,
        /// The talk layer's words: the works.
        pub work: &'static WorkWords,
        /// MagicPlace by voice (talk/store.rs).
        pub store: &'static StoreWords,
        /// The chat by voice: projects made, named and asked about (talk/chat.rs).
        pub chat: &'static ChatWords,
        /// The files attached at the chat's line, as the model's question carries them (talk/attach.rs).
        pub files: &'static FileWords,
        /// Marks on files and results: how a place is said, and what became of them (talk/marks.rs).
        pub marks: &'static MarkWords,
        /// «Управление экраном» (docs/plans/touch.md, touch-voice.md): what a command for it begins with, and what it says.
        pub screen: &'static ScreenWords,
        /// «Разговор» asked for in words (docs/plans/continuous-talk-b.md, Б2).
        pub talk: &'static TalkModeWords,
        /// Said when an answer broke off on an error, before the door's `end` (talk/thinking.rs): the details are the
        /// panel's.
        pub failed: &'static str,
        /// Phrases each rule takes, by the rule's path (`check.rs`).
        pub examples: Examples,
    }

    /// «Разговор» asked for in words (docs/plans/continuous-talk-b.md, Б2): the common phrases that begin it with no
    /// model, each the whole phrase as said — fillers around it let go, as «Чутьё»'s stop words («ну, давай
    /// поговорим»); «давай поговорим о погоде» is no such phrase and goes to the face. And what is said when it begins
    /// or ends.
    pub struct TalkModeWords {
        pub begin: &'static [&'static str],
        /// «Слушаю.»
        pub on: &'static str,
        /// «Хорошо, больше не слушаю.»
        pub off: &'static str,
    }

    /// The files of a message in the model's question (talk/attach.rs, docs/plans/chat-attach.md, 3.3). `{name}` — the
    /// file's name, `{place}` — where it lies in the home folder (`Projects/Ремонт/смета.csv`).
    pub struct FileWords {
        /// The head of a file's text: `{name} {place}`.
        pub text: &'static str,
        /// A PDF without a text layer: `{name} {place}`.
        pub scan: &'static str,
        /// A picture the model does not see. `{name} {place}`.
        pub picture: &'static str,
        /// A picture that goes to the model with the message (it sees pictures). `{name} {place}`.
        pub picture_seen: &'static str,
        /// Any other file: `{name} {place} {size}`.
        pub other: &'static str,
        /// A file whose text was not read: `{name} {place} {why}`.
        pub unread: &'static str,
        /// A file of a closed folder the person did not give to the model in the cloud: `{name} {place}`.
        pub withheld: &'static str,
        /// The end of a text cut by the limit: `{place}`.
        pub cut: &'static str,
        /// The question of a message of files without words.
        pub only_files: &'static str,
        /// The line of «Сейчас»: the chat's last files, `{list}` of «name (place)».
        pub recent: &'static str,
        /// The line of a work's brief before the files' places (in English: for the agents).
        pub brief: &'static str,
        /// A size's units and the mark of its fraction: («КБ», «МБ», ',').
        pub units: (&'static str, &'static str, char),
    }

    /// Marks on files and results (talk/marks.rs, docs/plans/file-marks.md).
    pub struct MarkWords {
        /// The place as people read it, beside its number: a page of a document. `{n}`.
        pub page: &'static str,
        /// A cell of a table: `{cell}` («B4»).
        pub cell: &'static str,
        /// Cells from one corner to the other: `{from}`, `{to}`.
        pub cells: &'static str,
        /// A sheet of a workbook: `{sheet}`.
        pub sheet: &'static str,
        /// The marks went to the agent and it is at them. `{count}`.
        pub doing: &'static str,
        /// The name of marks sent with no words of the person's own: on one thing, `{title}`, and on several, `{count}`.
        pub title: &'static str,
        pub title_several: &'static str,
        /// How a run with many marks ended: `{count}` done of `{of}`, then those that wait for an answer and those not
        /// done.
        pub ended: &'static str,
        pub ended_asks: &'static str,
        pub ended_left: &'static str,
    }

    /// «Управление экраном» (`touch` in the code, docs/plans/touch.md and touch-voice.md): the words a command for the
    /// Mac's screen begins with, and what the screen says to people — in the talk, in the pill and on its page. What it
    /// says to the planning model (a step's result) is not here: the model reads any language. Impersonal or in the
    /// present tense, as every line of the pack.
    pub struct ScreenWords {
        /// What a command for the screen begins with, whole words, as recognition writes them: «на компьютере», «на
        /// маке». The command is what follows. Every language the home holds is heard at once.
        pub calls: &'static [&'static str],
        /// The words of the calls that may be left out, the language's articles and possessives: with «the» and «my»,
        /// «on the screen» is called by «on screen» and «on my screen» too (layer 6 of
        /// docs/plans/continuous-talk-b9-fixes.md). None: the language leaves none out.
        pub optional: Option<&'static [&'static str]>,
        /// The asker's name over the screen's questions in the pill and the chat.
        pub title: &'static str,
        /// The answers of a yes-no-always question: «Да», «Нет», «Всегда».
        pub yes: &'static str,
        pub no: &'static str,
        pub always: &'static str,
        /// «Стоп» said while a work acts: it stopped.
        pub stopped: &'static str,
        /// A held screen work asked to go on while another acts on the screen: one mouse (Б9, step 1).
        pub busy: &'static str,
        /// A station's phrase while the admin keeps the screen to this computer («Кто может вызывать голосом»).
        pub from_station: &'static str,
        /// A phone's phrase while the admin keeps the screen from phones (the switch «Телефоны»,
        /// docs/plans/phone-ear.md, stage 2).
        pub from_phone: &'static str,
        /// Over the Mac's pill while a work a phone began acts: «С телефона».
        pub by_phone: &'static str,
        /// A phrase from a phone or another place.
        pub elsewhere: &'static str,
        /// Why a command cannot act now: switched off.
        pub off: &'static str,
        /// Not the DuoWave app on a computer (a gateway with no window of its own).
        pub app_only: &'static str,
        /// The computer's memory is tight and the person has not pressed «Включить всё равно»: `{memory}`, gigabytes.
        pub memory_tight: &'static str,
        /// Less memory than the model needs.
        pub memory_low: &'static str,
        /// A Mac with an Intel processor.
        pub not_apple_silicon: &'static str,
        /// macOS older than the model's server needs, 14.
        pub old_macos: &'static str,
        /// Windows or Linux with no NVIDIA card (docs/plans/touch-windows-linux.md, «What the others are told»).
        pub no_card: &'static str,
        /// An NVIDIA card too old for the model.
        pub old_card: &'static str,
        /// The card's own memory is tight and the person has not pressed «Включить всё равно»: `{memory}`, gigabytes.
        pub card_memory_tight: &'static str,
        /// Less memory on the card than the model needs.
        pub card_memory_low: &'static str,
        /// NVIDIA's driver is too old, does not work, or is not installed.
        pub old_driver: &'static str,
        /// A Linux too old for what sees the screen on Wayland.
        pub old_linux: &'static str,
        /// The model is still downloading: `{model}`, its name.
        pub downloading: &'static str,
        /// The model is not downloaded: `{model}`, its name.
        pub not_downloaded: &'static str,
        /// A whole install of an older Dexter is on disk: DuoWave pins a newer one, «Обновить» brings it, the model
        /// stays.
        pub outdated: &'static str,
        /// macOS's permissions are missing.
        pub permissions: &'static str,
        /// The screen's floor is not up (the app starts or stops).
        pub unavailable: &'static str,
        /// A command of no words.
        pub empty: &'static str,
        /// Said when a command begins: short, without the command again (it stays in the work's card).
        pub started: &'static str,
        /// Said when a command waits behind the one that acts: without the command again, as `started`.
        pub queued: Ways,
        /// Said when an instant command opened an app, at once and with no work (fix 12 of
        /// docs/plans/continuous-talk-b9-fixes.md): `{app}`. None: a pack made before it, and nothing is said.
        pub instant_opened: Option<&'static str>,
        /// Said when another instant command was done: a scroll, keys. None as `instant_opened`.
        pub instant_done: Option<&'static str>,
        /// What the work that acts does, said for «что делаешь?»: `{line}`, its line.
        pub doing: &'static str,
        /// What a work does now, for the pill and «как там?»: the local model starts, cold (up to a minute).
        pub starting: &'static str,
        /// The planning model thinks over the next step.
        pub thinking: &'static str,
        /// A step that says nothing of itself.
        pub looking: &'static str,
        /// An app opens: `{app}`.
        pub opening: &'static str,
        /// Text is typed.
        pub typing: &'static str,
        /// The line with its step: `{line}`, `{step}`.
        pub step: &'static str,
        /// The questions of a work: show the screen to a model on the internet, `{model}`.
        pub ask_online: &'static str,
        /// Press and type in an app the list asks about: `{app}`.
        pub ask_act_in: &'static str,
        /// The same for a window of no known app.
        pub ask_act_here: &'static str,
        /// Open an app: `{app}`.
        pub ask_open: &'static str,
        /// A step that sends, pays, publishes or deletes, when the model gave no question of its own: `{line}`.
        pub ask_step: &'static str,
        /// The person said no to showing the screen.
        pub not_shown: &'static str,
        /// The list never shows the screen to a model on the internet.
        pub online_never: &'static str,
        /// Thinking is not up.
        pub no_thinking: &'static str,
        /// No model is chosen for Thinking.
        pub no_model: &'static str,
        /// The chosen model does not see pictures: `{model}`.
        pub blind_model: &'static str,
        /// The model's server fell three times in five minutes and waits for «Повторить»: `{model}`, its name.
        pub server_paused: &'static str,
        /// The model's server did not start: `{model}`, its name, and `{why}`, its own words (the error, or its exit and
        /// its log's last line).
        pub server_failed: &'static str,
        /// The model's server did not answer while it started: `{model}`, its name, and `{seconds}`.
        pub server_slow: &'static str,
        /// The screen's client did not start: `{why}`, its own words.
        pub client_failed: &'static str,
        /// The model refused to begin: `{why}`, its words.
        pub no_session: &'static str,
        /// The model did not answer: `{error}`.
        pub no_answer: &'static str,
        /// The planning model did not answer: `{error}`.
        pub thinking_failed: &'static str,
        /// The list's limit of time: `{minutes}`.
        pub out_of_time: &'static str,
        /// The list's limit of acts (its stored name `steps`, fix 28 of docs/plans/continuous-talk-b9-fixes.md):
        /// `{acts}` (a pack drafted before says `{steps}`, filled the same).
        pub out_of_steps: &'static str,
        /// The work ended because the screen's floor went away.
        pub gone: &'static str,
        /// A screen work asked to open again: it is done, a new command is a new work.
        pub done_before: &'static str,
        /// The trail of a work's steps on its card and its page (docs/plans/touch-ux.md, item 1): the request,
        /// `{text}`.
        pub heard: &'static str,
        /// A step with the time it took: `{line}`, `{seconds}` (one decimal).
        pub took: &'static str,
        /// A question and how long it waited: `{seconds}`.
        pub waited: &'static str,
        /// A press the guard held until the person's yes: `{name}`, the button.
        pub held: &'static str,
        /// Where the screen goes while a work acts (item 4): `{who}`, the provider people know.
        pub goes_to: &'static str,
        /// Through a router: `{router}`, `{company}` whose model gets the request.
        pub goes_via: &'static str,
        /// A model in the house: nothing leaves it.
        pub stays: &'static str,
        /// The badge next to the pointer (item 7), a word or two: waiting for the person, done, failed, a press held.
        pub badge_waiting: &'static str,
        pub badge_done: &'static str,
        pub badge_failed: &'static str,
        pub badge_held: &'static str,
        /// A held work's word on the island (ScreenWave, docs/plans/screenwave-look.md, decision 2): held by a «стоп»,
        /// the planner or the person's mouse, one pause.
        pub badge_paused: &'static str,
        /// The guard of presses (item 3): names of buttons, menu items and links whose press cannot be undone (send,
        /// delete, pay, buy, order, publish), as macOS and the web show them in this language; English ones too where
        /// the language's Macs show English. Whole words, any case.
        pub risky: &'static [&'static str],
        /// Names that back out and pass even with a risky word in them («Не отправлять», «Cancel»).
        pub back_out: &'static [&'static str],
        /// Instant commands with no model (item 6).
        pub instant: &'static InstantWords,
        /// The words that make a command «Покажи» (item 8): it points and marks, never presses or types. At the
        /// command's start, or at its end in a language whose verb comes last.
        pub show: &'static [&'static str],
        /// The label of a mark with nothing of its own.
        pub mark_here: &'static str,
        /// The try without presses (item 9): a press it would make, a text it would type (`{text}`).
        pub would_press: &'static str,
        pub would_type: &'static str,
    }

    /// Instant commands (crates/duowave-pc/src/touch/instant.rs): whole commands after the call words, matched as
    /// normalized words. Several phrasings each; a language whose verb comes last puts its verbs in the `_last` lists.
    pub struct InstantWords {
        pub scroll_down: &'static [&'static str],
        pub scroll_down_little: &'static [&'static str],
        pub page_down: &'static [&'static str],
        pub scroll_up: &'static [&'static str],
        pub scroll_up_little: &'static [&'static str],
        pub page_up: &'static [&'static str],
        /// The last scroll or keys again, within 15 s.
        pub again: &'static [&'static str],
        /// Half of the last scroll.
        pub little_more: &'static [&'static str],
        pub next_tab: &'static [&'static str],
        pub previous_tab: &'static [&'static str],
        /// Back, forward, reload, a new tab: in a browser only.
        pub back: &'static [&'static str],
        pub forward: &'static [&'static str],
        pub reload: &'static [&'static str],
        pub new_tab: &'static [&'static str],
        pub find: &'static [&'static str],
        pub zoom_in: &'static [&'static str],
        pub zoom_out: &'static [&'static str],
        pub undo: &'static [&'static str],
        /// The words before an app's name that open it («открой», «open»), and after it («Notları aç»).
        pub opens: &'static [&'static str],
        pub opens_last: &'static [&'static str],
        /// The words before a key's name that press it («нажми», «press»), and after it («Enter'a bas»).
        pub presses: &'static [&'static str],
        pub presses_last: &'static [&'static str],
        /// The keys' spoken names: (`return` | `escape` | `tab` | `space` | `backspace` | `up` | `down` | `left` |
        /// `right`, the name).
        pub keys: &'static [(&'static str, &'static str)],
    }

    /// The chat by voice (talk/chat.rs, docs/plans/own-agent/home-agent.md, stage 8): regular expressions over the
    /// normalized phrase (as `RuleWords`), and what is said. Impersonal: the character may be of any gender and name.
    pub struct ChatWords {
        /// «заведи проект переезд», «создай новый проект ремонт кухни»: `name`, none — the name is missing.
        pub create: &'static [&'static str],
        /// «что в проекте переезд», «как дела в проекте переезд»: `name`.
        pub what: &'static [&'static str],
        /// The words before a project's name that put a phrase into the project: «в проекте», «для проекта», «для».
        /// Each as normalized words; the project's name follows them.
        pub into: &'static [&'static str],
        /// «что там у меня», «что меня ждёт»: the top row of «Сейчас» read aloud, its question open (stage 11).
        pub now: &'static [&'static str],
        /// «открой проекты», «покажи стол», «чат»: a place of the panel, as (`chat` | `projects` | `desk`, pattern).
        /// The panel matches its own microphone's words itself; these are for the computer's own ear and a station's.
        pub places: &'static [(&'static str, &'static str)],
        /// «открой стол кофейни», «покажи стол проекта ремонт»: a project's desk (`name`), only when a project has
        /// that name (docs/plans/widgets-apps.md, stage 2). None: the language has no such words yet.
        pub desk: Option<&'static [&'static str]>,
        pub say: ChatSay,
    }

    /// What the chat says by voice.
    pub struct ChatSay {
        /// `{title}`: the project is made.
        pub created: &'static str,
        /// `{title}`: there is one by that name.
        pub exists: &'static str,
        /// Asked to make one with no name.
        pub unnamed: &'static str,
        /// `{title}`: no project by that name.
        pub unknown: &'static str,
        /// `{title}`: nothing waits in it, nothing goes on.
        pub quiet: &'static str,
        /// `{title} {list}`: what waits for the person in it.
        pub waiting: &'static str,
        /// `{title} {list}`: what goes on in it.
        pub going: &'static str,
        /// The project was not made.
        pub failed: &'static str,
        /// `{title} {line}`: the top row of «Сейчас», the work's question after it.
        pub top: &'static str,
        /// `{list}`: nothing waits for the person, this goes on.
        pub only_going: &'static str,
        /// Nothing waits, nothing goes on.
        pub nothing: &'static str,
        /// `{place}`: the open panels went to a place.
        pub opened: &'static str,
        /// The places as `opened` names them: (`chat` | `projects` | `desk`, words).
        pub places: &'static [(&'static str, &'static str)],
        /// A place asked for while no panel is open.
        pub no_panel: &'static str,
        /// `{title}`: the open panels went to a project's desk; none — `opened` with the title.
        pub desk_opened: Option<&'static str>,
    }

    /// MagicPlace by voice (talk/store.rs, docs/plans/magicplace.md, «Голос»): regular expressions over the
    /// normalized phrase (as `RuleWords`), and what is said. The other names of a store — a phone's, the people's — are
    /// for the voice only, never shown: they are other companies' marks; the screen says MagicPlace. A recognizer may
    /// write them in Latin letters: those are a pack's words too.
    pub struct StoreWords {
        /// «магазин», «открой плей маркет», «зайди в app store».
        pub open: &'static [&'static str],
        /// «поставь приложение лента», «установи ленту из магазина»: `name` — the store's, whatever the name.
        pub install: &'static [&'static str],
        /// «поставь персонажа артур»: `name`, a character — the store's, whatever the name.
        pub character: &'static [&'static str],
        /// «установи ленту», «скачай ленту»: `name` — the store's only when it names a package of the catalog
        /// («установи будильник» is the alarm's); one installed here is «уже стоит».
        pub install_maybe: &'static [&'static str],
        /// «поставь ленту»: `name` — the store's only when it names a package of the catalog not installed here:
        /// «поставь» also plays («поставь радио», «поставь сказку») and sets (a timer, an alarm).
        pub put_maybe: &'static [&'static str],
        /// «что обновилось», «есть обновления»: the new versions, and the question.
        pub updates: &'static [&'static str],
        /// «обнови всё»: updates at once, no question — it was asked.
        pub update_all: &'static [&'static str],
        /// «что нового в магазине».
        pub new: &'static [&'static str],
        /// Yandex's name as a phrase says it, a whole word: «Яндекс Маркет» is Yandex's to answer, not the store's.
        pub yandex: &'static [&'static str],
        pub say: StoreSay,
    }

    /// What MagicPlace says by voice. Impersonal: the character may be of any gender and name.
    pub struct StoreSay {
        /// The store is open in the panel.
        pub opened: &'static str,
        /// No panel is open: where the store is.
        pub where_is: &'static str,
        /// `{title} {about} {downloads} {rights}`: the question before an install.
        pub ask_install: &'static str,
        /// `{list}`: what it will download, said after `about`.
        pub downloads: &'static str,
        /// `{title} {mb}`: one download, at once.
        pub download_now: &'static str,
        /// `{title} {mb}`: one download, at its first use.
        pub download_later: &'static str,
        /// Code asks its rights itself, in its window.
        pub rights: &'static str,
        /// `{title}`: installed.
        pub installed: &'static str,
        /// `{title} {why}`.
        pub install_failed: &'static str,
        /// The answer was «нет».
        pub declined: &'static str,
        /// `{title}`: it is here already.
        pub already: &'static str,
        /// `{title} {version}`: here already, and a newer version is out.
        pub already_newer: &'static str,
        /// After `already_newer`: the question.
        pub update_one: &'static str,
        /// `{title} {why}`: it does not go here.
        pub not_here: &'static str,
        /// `{name}`: the catalog has no such thing.
        pub not_found: &'static str,
        /// Said after `not_found` when the panel opened the store.
        pub look_in_panel: &'static str,
        /// `{title}`: installing by voice is off — the panel's window is open.
        pub in_panel: &'static str,
        /// `{title}`: installing by voice is off, and no panel is open.
        pub in_panel_closed: &'static str,
        /// No updates.
        pub fresh: &'static str,
        /// `{list}`: new versions here.
        pub updates: &'static str,
        /// After `updates`: the question.
        pub update_all: &'static str,
        /// After `updates` or `already_newer` when updating by voice is off: where to update.
        pub update_in_panel: &'static str,
        /// `{list}`: their new versions wait for a newer DuoWave.
        pub waits: &'static str,
        /// `{list}`: updated.
        pub updated: &'static str,
        /// `{list}`: not updated.
        pub update_failed: &'static str,
        /// Nothing new in a month.
        pub nothing_new: &'static str,
        /// `{list}`: what is new.
        pub new: &'static str,
        /// The catalog is off or not set up here.
        pub catalog_off: &'static str,
        /// Joins the last two of a list: « и ».
        pub and: &'static str,
        /// A size in megabytes, said in words, not «МБ».
        pub megabytes: Forms,
        /// The quotes a title takes in a list: «Лента».
        pub quotes: (&'static str, &'static str),
    }

    /// What the agent is doing now, in a few words.
    pub struct DoingWords {
        /// A local model starts before the work can begin (the screen's Dexter-1).
        pub starting: &'static str,
        pub thinking: &'static str,
        pub writing: &'static str,
        pub reading: &'static str,
        pub checking: &'static str,
        pub trying: &'static str,
        pub phrase: &'static str,
        pub docs: &'static str,
        pub journal: &'static str,
    }

    /// How a work ended, as the block says it after «—».
    pub struct EndWords {
        /// The thing is gone: removed from the desk and the drafts.
        pub removed: &'static str,
        pub desk: &'static str,
        pub fitting: &'static str,
        pub parked: &'static str,
        pub declined: &'static str,
        pub done: &'static str,
        pub stopped: &'static str,
        pub failed: &'static str,
        pub interrupted: &'static str,
        pub unfinished: &'static str,
        /// Given back by «Ответить быстро»: a quick answer, not a stop (the hand check of 11.12, finding 15).
        pub handback: &'static str,
    }

    /// The works' words. Templates take `{name}` slots (`fill`).
    pub struct WorkWords {
        /// The block's first line: what the brain is told to keep to itself unless asked.
        pub head: &'static str,
        /// A work's label in the block: `[р3]`.
        pub label: &'static str,
        /// «виджет», «навык», «игра», «тема».
        pub faces: Faces,
        /// A new thing's name until its maker names it: «Новый виджет» — never the request itself («Сделай часы
        /// секундами» became a widget's name, live 14.11).
        pub unnamed: Faces,
        /// `{label} {face} {title}`: it waits in the queue.
        pub queued: &'static str,
        /// `{label} {face} {title} {since} {doing}`.
        pub working: &'static str,
        /// `{asks}`: what was asked and added, after a working line.
        pub asked: &'static str,
        /// `{text}`: one ask in its quotes.
        pub ask: &'static str,
        /// Before a note among the asks: «+ кнопка произношения».
        pub added: &'static str,
        /// Said at once when a phrase went into a work (docs/plans/continuous-talk-b9.md, step 5; the screen's since
        /// А3): «Хорошо, учту.», one at a time, never the same twice in a row (talk/taken.rs). Short, and right for a
        /// wish and a correction alike; impersonal, as every line of the pack.
        pub ack: &'static [&'static str],
        /// More ways of it for a work that ends with an answer, not a command on the screen: «Понятно, учту это на
        /// следующем шаге.» None: the pack has only `ack`.
        pub ack_more: Option<&'static [&'static str]>,
        /// The same for a question, whose answer comes later, with the work's: «Сейчас думаю над другим, вернусь с
        /// ответом чуть позже.» (the owner's word of 25.12). None: the pack has only `ack`.
        pub ack_later: Option<&'static [&'static str]>,
        /// `{label} {face} {title} {ago} {said}`: ready, its question not answered yet.
        pub awaiting: &'static str,
        /// `{label} {face} {title} {ago} {said}`: not finished, «Продолжить?» not answered.
        pub unfinished: &'static str,
        /// `{label} {face} {title} {ago}`: cut by a restart.
        pub interrupted: &'static str,
        /// Whether the result was said to the end.
        pub said: &'static str,
        pub unsaid: &'static str,
        /// `{label} {face} {title} {end}`.
        pub recent: &'static str,
        pub ends: EndWords,
        /// `{list}`: the apps that are on — installed and switched on; where their widgets stand on a screen the block
        /// does not know (clean-path check 19.11: «на столе» was taken for «I see it on my desk»).
        pub desk: &'static str,
        /// After an app's name: its code runs on the home's Турбо, so it answers while the Турбо is on the line.
        pub turbo: &'static str,
        /// `{n}`: how many are on the desk when the list is cut.
        pub more: &'static str,
        /// `{text}`: what went to the chat without a sound lately (the outbox, docs/plans/always-on.md, section 5): the
        /// brain may mention it when asked what happened.
        pub written: &'static str,
        /// `{n}`: a duration.
        pub seconds: &'static str,
        pub minutes: &'static str,
        pub hours: &'static str,
        pub days: &'static str,
        pub doing: DoingWords,
        /// The ready phrases of the works: said as they are, without a round of the model.
        pub say: SayWords,
        /// The background works' phrases (docs/plans/long-tools.md): a tool's call, an app's task.
        pub background: BackgroundWords,
        /// The works in folders (docs/plans/router-and-works.md, 10): an agent in a work folder.
        pub folder: FolderWords,
        /// The words the layer's rules catch (talk/rules.rs): regular expressions over the normalized phrase — lower
        /// case, «ё» as «е», no punctuation. Named groups: `thing` (what it is about), `text` (the words added),
        /// `what` (the face asked for), `ask` (the wish).
        pub rules: RuleWords,
        /// The work systems' phrases (docs/plans/work-systems.md, stage 3): Claude Code run by hand, bb, T3 Code.
        pub system: SystemWords,
        /// A «да» in words to a dangerous question (talk/allow.rs).
        pub allow: AllowWords,
        /// A handoff (docs/plans/course-and-lessons.md, section 3): the brief's parts and what is said around it.
        pub handoff: HandoffWords,
        /// A thing's build (talk/builds.rs).
        pub build: BuildWords,
    }

    /// The builds' words: `{title}` the thing's title.
    pub struct BuildWords {
        /// A new version went on the desk at once (the full mode).
        pub updated: &'static str,
    }

    /// A handoff's words. The brief's parts go to the next system in the work's language; the rest is said to the
    /// person.
    pub struct HandoffWords {
        /// The heads of the brief's parts.
        pub task: &'static str,
        pub added: &'static str,
        pub done: &'static str,
        pub last: &'static str,
        pub open: &'static str,
        /// `{n} {files}`: the files changed.
        pub files: &'static str,
        pub no_files: &'static str,
        /// `{counts}`: the oldest steps folded into counts, each `{n}` (edits also `{files}`).
        pub folded: &'static str,
        pub reads: &'static str,
        pub edits: &'static str,
        pub commands: &'static str,
        pub searches: &'static str,
        pub says: &'static str,
        pub others: &'static str,
        /// One step each: `{path}`, `{what}`, `{tool}`, `{command}`, `{why}`, `{text}`, `{outcome}`.
        pub read: &'static str,
        pub edited: &'static str,
        pub searched: &'static str,
        pub used: &'static str,
        pub ran: &'static str,
        pub ran_ok: &'static str,
        pub ran_failed: &'static str,
        pub retried: &'static str,
        pub denied: &'static str,
        pub run_ended: &'static str,
        /// No steps were recorded: only the task, the words and the result are known.
        pub no_steps: &'static str,
        /// The marks of what was not seen: a model's guess, a system's own words.
        pub guessed: &'static str,
        pub told: &'static str,
        /// `{text}`, `{why}`: what is open.
        pub question: &'static str,
        pub step: &'static str,
        pub why: &'static str,
        pub why_limit: &'static str,
        pub why_budget: &'static str,
        pub why_failed: &'static str,
        pub why_unfinished: &'static str,
        pub why_person: &'static str,
        pub why_cut: &'static str,
        pub why_handed: &'static str,
        pub why_ended: &'static str,
        /// The last part: what to do.
        pub go_on: &'static str,
        /// Native resume: `{ago}` since the work's last change, `{text}` the words added since.
        pub resume_since: &'static str,
        pub resume_added: &'static str,
        /// The task's tools work again: its agent's calls were refused while it was held or stopped (fix 16 of the Б9
        /// recheck: an agent that was not told so gave its result as plain text, «DuoWave отклоняет мои обращения»).
        pub resume_tools: &'static str,
        /// Said to the person. `{system} {id}`: the left work's record.
        pub left: &'static str,
        /// `{system} {title}`: the same system goes on in its own session.
        pub resumed: &'static str,
        /// `{system}`: offered at a failed or unfinished end.
        pub offer: &'static str,
        /// `{title} {summary}`: a system's work ended unfinished.
        pub unfinished: &'static str,
        /// `{system}`: before a handoff into the cloud.
        pub cloud_q: &'static str,
        pub cloud_kept: &'static str,
        /// «Нет» to the offer.
        pub kept: &'static str,
        /// No work to hand over: none in focus, none ended lately.
        pub nothing: &'static str,
        /// `{system}`: the work goes on there already.
        pub same: &'static str,
        /// `{system}`: a work with no folder goes on only with its own system.
        pub no_folder: &'static str,
        /// The head of a folder's lessons before a task or in a brief (memory/lessons.rs, `block_for`).
        pub lessons: &'static str,
    }

    /// A «да» in words to a dangerous question (docs/plans/dangerous-yes.md, talk/allow.rs). The words are compared as
    /// the rules read a phrase (lower case, «ё» as «е», no punctuation), and an entry may be several words. A phrase is
    /// read only when it is made of these words whole.
    pub struct AllowWords {
        /// Agreement that names nothing: «да», «давай», «угу», «подтверждаю».
        pub yes: &'static [&'static str],
        /// A refusal, and the word that turns a verb into one: «нет», «не», «отмена».
        pub no: &'static [&'static str],
        /// What stands beside and changes nothing: «ну», «пожалуйста», «это», «заказ».
        pub beside: &'static [&'static str],
        /// The act's own verbs, in the forms people say, for each kind there is.
        pub money: ActWords,
        pub delete: ActWords,
        pub outside: ActWords,
        pub locks: ActWords,
        pub camera: ActWords,
        pub access: ActWords,
        pub command: ActWords,
        pub computer: ActWords,
        /// A paid run of a tool, and a work's budget raised: money too, named by words of their own.
        pub run: ActWords,
        pub raise: ActWords,
        /// The act has to be named: `{say}` is that act's phrase.
        pub name_it: &'static str,
        /// No voice may allow it here: the question is answered on the screen.
        pub on_screen: &'static str,
        /// The question was not on the screen and is shown now.
        pub look: &'static str,
        /// Something sounds beside, so the yes was not taken.
        pub noise: &'static str,
        /// A command at a speaker, and a payment there.
        pub must_read: &'static str,
        pub payment: &'static str,
        /// Typed on a phone to what the phone asks for the face, the finger or its code: the button does it.
        pub press: &'static str,
        /// Typed where it may not be allowed: from outside the home, or a phrase nobody typed.
        pub elsewhere: &'static str,
    }

    /// One kind of act in words: what to say to allow it («да, оплати»), and the words that name it.
    pub struct ActWords {
        pub say: &'static str,
        pub words: &'static [&'static str],
    }

    /// The work systems' phrases: `{system}` is the system's title, `{title}` the work's.
    pub struct SystemWords {
        /// In the block «Сейчас» (docs/plans/works-context.md, the index): a system's work as `{system}`, its marks in
        /// brackets after it — begun outside, its folder `{place}`.
        pub now_outside: &'static str,
        pub now_place: &'static str,
        /// A session begun elsewhere that takes no words from here.
        pub now_unheard: &'static str,
        /// The block's line of the projects, `{names}`: the folders a work can begin in.
        pub now_projects: &'static str,
        /// Its line of the places only sessions of programs were in, `{names}`: no work begins there.
        pub now_seen: &'static str,
        /// «{system} спрашивает: {what}. Разрешить?» — a question of rights, said aloud: it holds the work.
        pub permission_q: &'static str,
        /// «{system} спрашивает: {what}» — a question that is one already (it ends with «?»): an agent's yes or no.
        pub asks_q: &'static str,
        /// A question of a choice said aloud with what it lets choose: `{what}`, `{options}` (said_options.rs).
        pub options_q: &'static str,
        /// `{options}` when there are more than a voice names, `{n}` of them left.
        pub options_more: &'static str,
        pub allowed: &'static str,
        pub denied: &'static str,
        /// A choice or words passed on to the system.
        pub answered: &'static str,
        /// An answer its executor takes from the buttons only.
        pub tap_only: &'static str,
        pub admin_only: &'static str,
        pub gone: &'static str,
        /// A system that takes no words on the way.
        pub no_tell: &'static str,
        /// A system that cannot be stopped from here.
        pub no_stop: &'static str,
        /// The system refused the stop: `{system}`, `{title}`, `{why}` in its words.
        pub not_stopped: &'static str,
        /// «Следи за этой»: its end is said aloud.
        pub watched: &'static str,
        pub unwatched: &'static str,
        /// A work given to a system (owner decision 8): `{folder}`, `{system}`, `{title}`.
        pub started: &'static str,
        /// The system has no place for the work folder.
        pub no_place: &'static str,
        /// A work of the same system goes on in the folder: `{title}`.
        pub add_or_new: &'static str,
        /// The two answers to it, as a question of a choice shows them (home_asks.rs).
        pub add_there: &'static str,
        pub begin_new: &'static str,
        /// A task given to an agent of its own, with no folder (docs/plans/own-agent/first-version.md): `{system}`,
        /// `{title}`.
        pub given: &'static str,
        /// The first phrase about a task when no model named its matter (docs/plans/chat-flow.md, decision 1): it is
        /// being done, by whom is not said. No gender.
        pub handed: &'static str,
        /// The same of a task with a time (docs/plans/agent-first-decisions.md, stage 2): it waits, and begins then. `{when}`: «в 18:52», the command packs' `clock.today_at`. No gender.
        pub handed_at: &'static str,
        /// A waiting work's card: `{when}`.
        pub starts_at: &'static str,
        /// The face's picture after «Ответить быстро» (the hand check of 11.12, finding 14), its first line: `{label}`
        /// the work given back («[р5]»). The face answers the phrase itself, briefly, and starts no work this turn.
        /// No gender.
        pub quick: &'static str,
        /// The result line of a work given back by «Ответить быстро» (the hand check of 11.12, finding 15): the face
        /// answers here. Neutral, no words of stopping, no gender.
        pub handback: &'static str,
        /// Words to an agent's ended work go on as a new one: `{system}`, `{title}`.
        pub follows: &'static str,
        /// DuoWave's own agent after «Передала»: «агенту», «the agent», in the line's language (hand check 05.12:
        /// «Передала the agent»).
        pub agent_to: &'static str,
        /// Only the home's admin gives an agent a task.
        pub agent_admin_only: &'static str,
        /// `{system}`: a program turned off in «Программы с ИИ» was asked to do something (turned_off.rs), and it is
        /// turned on in the settings.
        pub off: &'static str,
        /// The same with «Сделать без него?».
        pub off_ask: &'static str,
        /// «Нет» to it. No gender.
        pub off_kept: &'static str,
        /// The household's voice, the admin's setting «Поручать агенту» at «Нельзя» (docs/plans/improvements.md, item
        /// 1).
        pub voice_no_agent: &'static str,
        /// The household's voice at «Безопасное», a work in a folder asked.
        pub voice_no_folder: &'static str,
        /// The household's voice at «Безопасное» or «Нельзя», an agent's question of rights answered.
        pub voice_no_permission: &'static str,
    }

    /// The background works' phrases: the frame is the gateway's, the result in it is the model's retelling.
    pub struct BackgroundWords {
        /// What a background work is in the block «Сейчас», in place of «виджет».
        pub face: &'static str,
        /// «Нет» to «Рассказать подробнее?».
        pub fine: &'static str,
        /// `{title}`: a background tool's call began.
        pub started: &'static str,
        /// `{title}`: a paid run, asked first.
        pub paid: &'static str,
        /// «Нет» to the paid run.
        pub not_run: &'static str,
        /// `{title}`: an app's task began in a conversation.
        pub task_started: &'static str,
        /// `{title} {since} {step}`: how it goes.
        pub working: &'static str,
        /// What it is at when nothing more is known.
        pub waiting_answer: &'static str,
        /// `{title}`: done, the work named. The spoken «done» is put together of parts (the hand check of 11.12, R2):
        /// this or `done_plain`, the retelling, and one pointer at most — `more_q` or `in_panel`.
        pub done: &'static str,
        /// Done, with no name: the retelling after it says what was done.
        pub done_plain: &'static str,
        /// The same head when the one who did it said that a part is done, and that it did not come out
        /// (`system::HowFar`).
        pub part_plain: &'static str,
        pub not_plain: &'static str,
        /// Where the rest is: the pointer to the panel, when nothing more is told aloud and nothing stands there yet.
        pub in_panel: &'static str,
        /// `{title} {why}`: failed.
        pub failed: &'static str,
        /// After a cut retelling: the question.
        pub more_q: &'static str,
        /// No more to tell.
        pub no_more: &'static str,
        /// Words to a background call that runs already: a new call is the way.
        pub no_add: &'static str,
        /// What the model is asked for the retelling: `{title}`, `{lang}`.
        pub summary_prompt: &'static str,
        /// What the model is told when it goes on with a background call's result: `{title}`.
        pub follow_prompt: &'static str,
        /// The pack's language by its own name, for the retelling's `{lang}`: «русский», "English".
        pub language: &'static str,
        /// Why a background call ended unfinished: it ran out of its time.
        pub too_long: &'static str,
        /// The step of a call whose service is still at it.
        pub still_working: &'static str,
        /// The step of a call that is checked and its data fetched.
        pub checking: &'static str,
    }

    /// The words of a work in a folder: its line of how it goes, its end and its questions. The agent is named in
    /// plain words («Claude Code»), never as a thing of DuoWave's own.
    pub struct FolderWords {
        /// What it is in the block «Сейчас».
        pub face: &'static str,
        /// The same with its folder's name, `{folder}`.
        pub face_in: &'static str,
        /// A project card found by itself, before its first work: `{folder}`.
        pub ask_found: &'static str,
        /// «Нет» to it: the card is hidden, `{folder}`.
        pub found_hidden: &'static str,
        /// `{title} {folder}`: it began.
        pub started: &'static str,
        /// `{title}`: words after its end went to the agent in the same session.
        pub again: &'static str,
        /// What it is at, from its journal: `{what}` — a file or a command.
        pub reads: &'static str,
        pub edits: &'static str,
        pub runs: &'static str,
        /// What a command does, said in words instead of the command (the live check of 05.12): tests, a build, the
        /// dependencies, git.
        pub runs_tests: &'static str,
        pub runs_build: &'static str,
        pub runs_install: &'static str,
        pub runs_git: &'static str,
        pub searches: &'static str,
        pub fetches: &'static str,
        pub thinks: &'static str,
        pub writes: &'static str,
        pub prepares: &'static str,
        /// `{what}`: a check of the folder.
        pub checks: &'static str,
        pub hands: &'static str,
        pub begins: &'static str,
        /// `{until}`: a plan's limit holds it.
        pub waits_until: &'static str,
        pub waits: &'static str,
        /// `{agent} {until}`: a plan's limit — wait or stop?
        pub limit_q_until: &'static str,
        pub limit_q: &'static str,
        /// «Подождать» to the limit's question.
        pub waiting: &'static str,
        /// `{agent} {until} {choices}`: the limit's question with more than waiting and stopping (stage 5 of
        /// docs/plans/work-systems.md): only what is possible now.
        pub limit_q_choices: &'static str,
        /// `{until}`: its part «до 15:00».
        pub limit_until: &'static str,
        /// `{title} {limit} {spent} {choices}`: the budget's question with more than adding and stopping.
        pub budget_q_choices: &'static str,
        /// The choices: «Подождать», «Добавить ещё {limit}», «остановить», «перейти на «{set}»», «передать {system}»,
        /// and the word before the last one.
        pub choice_wait: &'static str,
        pub choice_raise: &'static str,
        pub choice_stop: &'static str,
        pub choice_switch: &'static str,
        pub choice_hand: &'static str,
        pub choice_or: &'static str,
        /// `{set}`: the work goes on with a cheaper set.
        pub switched: &'static str,
        pub no_switch: &'static str,
        /// `{system} {title}`: the work went to another system; here it stopped.
        pub handed: &'static str,
        /// `{name}`: no such system.
        pub no_system: &'static str,
        /// The head of what was done, given with the task to the other system.
        pub handed_note: &'static str,
        /// The words of a phrase that choose a set («сделай подешевле …»), taken out of the task: the cheapest, the
        /// best.
        pub set_economy: &'static [&'static str],
        pub set_quality: &'static [&'static str],
        /// The bundled sets' titles: «Экономно», «Обычно», «Качество».
        pub set_titles: [&'static str; 3],
        /// `{title} {limit} {spent}`: the budget's question before the next run — add as much again, or stop?
        pub budget_q: &'static str,
        /// `{limit}`: «добавить» to the budget's question.
        pub budget_added: &'static str,
        /// `{n}`: an amount of tokens.
        pub tokens: &'static str,
        /// What it is at while the budget's question waits.
        pub waits_budget: &'static str,
        /// `{branch}`: the result's parts.
        pub branch: &'static str,
        pub no_changes: &'static str,
        pub checks_passed: &'static str,
        /// `{command}`: the first check that failed.
        pub checks_failed: &'static str,
        pub checks_skipped: &'static str,
        /// `{usd}`: the agent's own estimate; by a plan — what a key would have cost.
        pub usd: &'static str,
        pub usd_plan: &'static str,
        pub price_unknown: &'static str,
        /// `{why}`: the branch did not reach the folder.
        pub not_fetched: &'static str,
        /// `{title} {summary}`: done.
        pub ready: &'static str,
        /// `{title} {says}`: the agent ended and the folder is as it was, with the first words of what it wrote.
        pub unchanged: &'static str,
        /// `{title} {why} {summary}`: not finished.
        pub unfinished: &'static str,
        /// `{title} {why}`: failed.
        pub failed: &'static str,
        /// Why, in words: `{agent}`, `{why}` where they take it.
        pub why_auth: &'static str,
        pub why_billing: &'static str,
        pub why_budget: &'static str,
        /// `{agent}`: the regulator «Что может уходить из дома» keeps the agent's model in.
        pub why_closed: &'static str,
        pub why_turns: &'static str,
        pub why_refused: &'static str,
        pub why_limit: &'static str,
        pub why_agent: &'static str,
        pub why_folder: &'static str,
        pub why_git: &'static str,
        pub why_failed: &'static str,
        /// `{why}`: the review's blocking remarks were not fixed in its rounds (stage 6 of
        /// docs/plans/work-systems.md).
        pub why_review: &'static str,
        /// The review's part of «Готово»: no remarks; `{n}` remarks fixed after it.
        pub review_clean: &'static str,
        pub review_fixed: &'static str,
        /// `{title} {plan}`: «с планом» — the plan, and «Делаю?».
        pub plan_q: &'static str,
        /// «Да» to the plan.
        pub plan_go: &'static str,
        /// What it is at while the plan waits for «да».
        pub waits_plan: &'static str,
        /// `{agent} {title}`: the agent is not signed in, the work waits; «Открыть вход?».
        pub signin_q: &'static str,
        /// «Да» to it: the sign-in opened on the work's computer. It did not open. «Нет»: the work waits.
        pub signin_open: &'static str,
        pub signin_failed: &'static str,
        pub signin_waiting: &'static str,
        /// What it is at meanwhile.
        pub waits_signin: &'static str,
        /// The words of a phrase that choose a way: «с проверкой», «сначала план».
        pub way_review: &'static [&'static str],
        pub way_plan: &'static [&'static str],
        /// Said to the agent to go on in its session: after a restart, after a plan's limit.
        pub resume_prompt: &'static str,
        /// No helper does works in folders here.
        pub no_computer: &'static str,
        /// The work has nothing to go on with (its folder is gone).
        pub no_again: &'static str,
        /// After «Готово» with the agent's last message: «подробнее» reads it.
        pub more_q: &'static str,
        /// After «Готово» without one.
        pub in_panel: &'static str,
        /// Begun by voice (stage 5): only the home's admin may.
        pub only_admin: &'static str,
        /// No work folder was added yet.
        pub no_folders: &'static str,
        /// `{folders}`: more than one, none said — which?
        pub which_folder: &'static str,
        /// `{name} {folders}`: no folder by that name.
        pub no_folder: &'static str,
        /// `{name} {agents}`: no agent by that name.
        pub no_agent: &'static str,
        /// A work's name when its task has no words to take one from.
        pub untitled: &'static str,
        /// The beginnings of the words an agent's last message speaks of commits by («коммит», «commit»): DuoWave
        /// commits the change itself, so those sentences are not said.
        pub commits: &'static [&'static str],
        /// The words a task may keep at its head after «сначала план»: «потом», «then».
        pub then: &'static [&'static str],
        /// The words that give a task to a system named at its head: «дай bb: …», «give bb: …».
        pub give: &'static [&'static str],
    }

    /// The rules' words.
    pub struct RuleWords {
        /// «как там виджет», «что с испанским», «долго еще»: how the work goes; `thing` when named.
        pub status: &'static [&'static str],
        /// «и еще кнопку…», «а также…»: words added to the thing in focus; `text`.
        pub add: &'static [&'static str],
        /// «примерить», «покажи виджет»; `thing`.
        pub show: &'static [&'static str],
        /// «на стол», «поставь испанский»; `thing`.
        pub desk: &'static [&'static str],
        /// «подробнее», «что ты сделала».
        pub details: &'static [&'static str],
        /// «отмени виджет», «останови испанский»; `thing`.
        pub stop: &'static [&'static str],
        /// The words of things and the face each is (its place in `Faces`): «виджет», «игру», «приложение»…
        pub things: &'static [(&'static str, usize)],
        /// «мне», «нам»: whom a thing is made for, after «напиши».
        pub for_us: &'static [&'static str],
        /// The answers to the layer's question, said without the wake word.
        pub answers: AnswerWords,
        /// «следи за этой», «скажи, когда закончит»: a work begun outside is said aloud like ours; `thing` when named.
        pub watch: &'static [&'static str],
        /// «не следи», «хватит следить»: quiet again; `thing` when named.
        pub unwatch: &'static [&'static str],
        /// «запомни глянь значит как там»: one's own words (`words`) for what the pack's words name (`what`), stage 7.
        pub learn: &'static [&'static str],
    }

    /// The answers to «На стол или примерить?», «Продолжить?», «Применить?», «Удалить черновик?»; what none of them
    /// takes is not the question's: the phrase is read as any other.
    pub struct AnswerWords {
        /// «да», «на стол», «поставь».
        pub yes: &'static [&'static str],
        /// «примерить», «покажи».
        pub fit: &'static [&'static str],
        /// «нет», «потом».
        pub no: &'static [&'static str],
        /// «в черновики».
        pub park: &'static [&'static str],
        /// «подробнее».
        pub details: &'static [&'static str],
        /// «переделай…», «а слова сделай покрупнее»: `text`.
        pub redo: &'static [&'static str],
        /// «не надо», «удали».
        pub drop: &'static [&'static str],
        /// «новую», «другую»: to «Поправить … или новую?» — a new thing.
        pub new: &'static [&'static str],
        /// «подожди», «пусть ждёт»: to a work's «подождать или остановить?» — it waits.
        pub wait: &'static [&'static str],
        /// «остановить», «стоп»: to the same question, or to a work's budget question — it stops.
        pub stop: &'static [&'static str],
        /// «добавь», «добавить ещё»: to a work's «бюджет кончился: добавить ещё или остановить?» — as much again.
        pub raise: &'static [&'static str],
        /// «поправь», «эту»: to «Поправить … или новую?» — a new version of that thing.
        pub edit: &'static [&'static str],
        /// «перейди на экономно», «давай подешевле»: to a limit's question — the cheaper set offered.
        pub switch: &'static [&'static str],
        /// «передай bb»: to a limit's question — the work goes to that system (`to`).
        pub hand: &'static [&'static str],
        /// To «Какую: … или …?»: the first, the second, the third, the last named.
        pub choices: [&'static str; 4],
        /// To «Что-то ещё добавить?»: the words a «nothing to add» is made of — «нет», «не надо», «ничего», «так
        /// оставь», «продолжай». A phrase of these words only lets the work go on.
        pub enough: &'static [&'static str],
        /// To «Что-то ещё добавить?»: the words of stopping (found in the phrase) — «останови», «отмени», «не делай».
        pub halt: &'static [&'static str],
        /// To «Что-то ещё добавить?»: a lone «да» — the person has something to add and is asked what.
        pub add_yes: &'static [&'static str],
        /// To «Что-то ещё добавить?»: words that only open an addition («да, …», «нет, …») and are left out of it.
        pub lead: &'static [&'static str],
    }

    /// A word said with a number, in the forms the language's numbers take (the CLDR plural categories), `{n}` the
    /// number: Russian `one`, `few`, `many`; English `one`, `other`.
    pub struct Forms {
        pub zero: Option<&'static str>,
        pub one: Option<&'static str>,
        pub two: Option<&'static str>,
        pub few: Option<&'static str>,
        pub many: Option<&'static str>,
        pub other: Option<&'static str>,
    }

    /// A duration said aloud: the number with the unit in its form for that number.
    pub struct SpokenUnits {
        /// The pack's language, set by the reader: the forms follow its plural rules.
        pub language: &'static str,
        pub seconds: Forms,
        pub minutes: Forms,
        pub hours: Forms,
    }

    /// What a finished thing needs filled in, as a sentence after its line: «Нужен ключ Todoist.».
    pub struct NeedsWords {
        /// One need, `{title}`: the line of the first ending the title's first word ends with («мя», «а»); «» ends any
        /// word. None ends it — the last line.
        pub one: &'static [(&'static str, &'static str)],
        /// More than one, `{list}`: the titles joined by `separator`.
        pub many: &'static str,
        pub separator: &'static str,
        /// Whether a title begins with a small letter in the line: «Нужен ключ Todoist».
        pub lower: bool,
    }

    /// The works' ready phrases. Impersonal or in the future tense: the character may be of any gender and name.
    pub struct SayWords {
        /// `{title}`: a new work began.
        pub started: &'static str,
        /// `{title}`: the same, the first time a day on a device — with how to add on the way, in the owner's words
        /// (docs/plans/audio-interface.md, «Доводка после проверки руками 14.11», 6).
        pub started_first: &'static str,
        /// `{title}`: words were added to a work, and several go — the line names the work, never echoes the words (the
        /// hand check of 11.12, finding 18: «Добавлю: добавь молоко.»).
        pub noted: Ways,
        /// `{title}`: the same for a question, whose answer comes later: «Добавлю этот вопрос в «Отели» и вернусь к нему
        /// чуть позже.» None: the pack has only `noted`.
        pub noted_later: Option<Ways>,
        /// `{title} {system}`: the same, when the work's doer reads words only after its turn ends (an agent DuoWave
        /// cannot reach between its steps, М3 of docs/plans/continuous-talk-b9-fixes.md): the line says they wait.
        pub noted_after: &'static str,
        /// `{entry}`: the doer put the person's words into its plan as a step (docs/plans/continuous-talk-b9.md, step
        /// 5): «Учтено: сравнить завтраки.» — its news, said where the person listens.
        pub placed: &'static str,
        /// `{entry}`: the doer took a step out of its plan at the person's words: «Убрано из плана: купить хлеб.».
        pub taken_out: &'static str,
        /// `{entry}`: a step of the plan is done — what came of it, never what is about to be done: «Сделано: найти
        /// рейсы.».
        pub step_done: &'static str,
        /// To «Что-то ещё добавить?» — a lone «да»: what to add.
        pub extra_what: &'static str,
        /// To «Что-то ещё добавить?» — «нет, не надо»: nothing to add, the work goes on.
        pub going_on: &'static str,
        /// `{title} {version}`: a new version of a finished thing began — which thing, which version: «непонятно,
        /// правит ли она предыдущую» (live 14.11).
        pub again: &'static str,
        /// `{since} {doing}`: how the work goes.
        pub working: &'static str,
        /// `{title}`: the thing is ready.
        pub ready: &'static str,
        /// Nothing in work and nothing talked about lately.
        pub nothing: &'static str,
        /// `{title}`: stopped.
        pub stopped: &'static str,
        /// `{title}`: it stops at its next step; what runs now goes to its end.
        pub stops_next: &'static str,
        /// `{title}`: a work is held (docs/plans/continuous-talk-b9-fixes.md, layer 1): nothing more happens until
        /// «продолжай», and a hold not taken back ends by itself. Said on the hold and asked about a held work.
        pub held: &'static str,
        /// `{title} {done} {total}`: a held work with a plan, asked about: where it stands.
        pub held_at: &'static str,
        /// `{title}`: a work the hub's stop cut off, asked about.
        pub cut: &'static str,
        /// `{title}`: a thing not in work any more was asked to stop.
        pub not_going: &'static str,
        /// `{title}`: a held work goes on (docs/plans/continuous-talk-b9.md, step 1).
        pub resumed: &'static str,
        /// `{title}`: a work was cancelled: it ended, and «продолжай» brings it back no more.
        pub cancelled: &'static str,
        /// `{title}`: «продолжай» said to a work that goes on.
        pub going_already: &'static str,
        /// The panel opened «Примерка»; no panel is open — the tile waits on the desk.
        pub shown: &'static str,
        pub tile_waits: &'static str,
        /// `{system}`: a work system's work opened in the system itself; one that cannot show its works from here.
        pub opened_in: &'static str,
        pub no_open: &'static str,
        /// `{title} {result}`: what a done work came to, as the home keeps it, on «покажи» or «где они?» (layer 8 of
        /// docs/plans/continuous-talk-b9-fixes.md).
        pub result: &'static str,
        /// In the drafts.
        pub parked: &'static str,
        /// Put on the desk only in the panel: its window is open, or the tile waits.
        pub approve_open: &'static str,
        pub approve_tile: &'static str,
        /// Nothing more was said of it.
        pub no_details: &'static str,
        /// What to make, or what to add: the words were not heard.
        pub what: &'static str,
        /// A scrap of speech or a word that says nothing to do («Ос»): not a wish.
        pub noise: &'static str,
        /// «Сделать свою копию?» — no.
        pub not_copied: &'static str,
        /// `{title}`: the thing named is gone (deleted) — make it again?
        pub gone: &'static str,
        /// «Сделать заново?» — no.
        pub not_remade: &'static str,
        /// «Это к «{title}»?»: words not surely said for the work (docs/plans/voices-apart.md).
        pub meant: &'static str,
        /// The answer to it was no.
        pub not_meant: &'static str,
        /// `{title}`: a run ended without changing the thing — not «готово».
        pub unchanged_line: &'static str,
        /// «На стол» while the thing is being made: it goes there once it is ready.
        pub desk_later: &'static str,
        /// The limit of a day: ten new things by voice.
        pub enough: &'static str,
        /// `{title}`: the places are taken — this work waits in the queue and starts next, whatever its kind.
        pub queued_next: Ways,
        /// `{in} {title}`: a new one by voice once in two minutes — this one starts by itself in so long.
        pub queued_in: &'static str,
        /// `{title}`: how a work in the queue goes.
        pub waiting: &'static str,
        /// `{title}`: a thing alike of the last half hour — change it, or make a new one?
        pub similar: &'static str,
        /// The two answers to it, as a question of a choice shows them (home_asks.rs).
        pub similar_change: &'static str,
        pub similar_new: &'static str,
        /// `{words} {what}`: one's own words kept; `{what}`: a meaning not understood.
        pub learned: &'static str,
        pub not_learned: &'static str,
        /// `{list}`: which of these; `or` joins them.
        pub which: &'static str,
        pub or: &'static str,
        /// `{title}`: a built-in app is not changed — one's own copy?
        pub built_in: &'static str,
        /// `{why}`: it did not work out.
        pub failed: &'static str,
        /// The line of a finished work (docs/plans/audio-interface.md, «Честное «Готово»»): `{title}` and the parts
        /// after it — what it needs, where it will go, the question.
        pub ready_line: &'static str,
        /// What it needs to be filled in: the needs' titles («ключ Todoist») into a sentence.
        pub needs: NeedsWords,
        /// `{title}`, `{needs}`: a thing ready in the chat that waits for keys or fields first — their form is there,
        /// and «На стол или примерить?» comes once they are filled in (talk/ready.rs, `ready_ask`).
        pub fill_first: &'static str,
        /// `{hosts}`: the hosts it will reach that it did not before.
        pub hosts: &'static str,
        /// The question after a new thing is ready.
        pub desk_or_fit: &'static str,
        /// The question after a new theme is ready: a theme is applied, not put on the desk.
        pub theme_or_fit: &'static str,
        /// `{what}`: what an app or a skill an agent made can do (its description), said before `enable_q`
        /// (docs/plans/agent-first-decisions.md, stage 3).
        pub can: &'static str,
        /// The question after an app or a skill an agent made is ready: it is switched on, not put on the desk.
        pub enable_q: &'static str,
        /// An agent's skill switched on by «да».
        pub switched_on: &'static str,
        /// `{title}`: the run ended half-way.
        pub unfinished_line: &'static str,
        /// `{title}`: a stop of DuoWave cut the work (docs/plans/always-on.md, section 10).
        pub cut_line: &'static str,
        /// `{title}`: the run ended half-way because the model's thinking took its whole answer again.
        pub overthought_line: &'static str,
        /// `{title}`: it did not work out.
        pub failed_line: &'static str,
        /// `{title} {why}`: it did not work out for a plain cause the person can fix (one of the `why_*` below).
        pub failed_why_line: &'static str,
        /// The brain's key ran out of money (a 402, «insufficient_quota», «no credits»).
        pub why_money: &'static str,
        /// The brain hit its rate limit (a 429 without a word of money).
        pub why_rate: &'static str,
        /// The brain's key was refused or is missing (a 401, a 403).
        pub why_key: &'static str,
        /// `{title} {text}`: a new version of a thing on the desk — then «На столе.» when it went there at once, or the
        /// question `apply` when it asks for more.
        pub changed: &'static str,
        pub apply: &'static str,
        /// On the desk; on the desk but it waits for `{needs}` to be filled in — the panel's window open, or not.
        pub on_desk: &'static str,
        /// Put in, but it did not turn on: `{why}`, the gateway's words (another app gives one of its tools…).
        pub not_on: &'static str,
        /// A theme put in by «да» / «применить»: the panel applies it (shell/theme-apply.ts).
        pub theme_on: &'static str,
        pub on_desk_needs_open: &'static str,
        pub on_desk_needs_tile: &'static str,
        /// Rights only the panel approves: its window is open, or the tile waits.
        pub dangerous_open: &'static str,
        pub dangerous_tile: &'static str,
        /// «нет» after the question: it stays to be tried on.
        pub kept: &'static str,
        /// `{title} {ask}`: the question of a work nobody answered, asked once more after the device's next talk
        /// (docs/plans/audio-interface-2.md, «К3»).
        pub remind: &'static str,
        /// «удали»: asked first; deleted; kept.
        pub delete_q: &'static str,
        pub deleted: &'static str,
        pub not_deleted: &'static str,
        /// The wish of a run that finishes what the last one left: «доделай и проверь».
        pub finish_brief: &'static str,
        /// Constant phrases kept ahead in the household's own voice (`Pack::ahead`): a layer's line that begins with
        /// one says it at once.
        pub kept_ahead: &'static [&'static str],
        /// A duration aloud.
        pub units: SpokenUnits,
    }
}

/// The faces of a thing the workshop makes, in the order of `talk::works::Face`: a widget, a skill, a game, a theme.
pub type Faces = [&'static str; 4];

/// The phrases each rule takes, by the rule's path (`work.rules.status`, `chat.places.desk`,
/// `work.rules.answers.choices.0`), written as the rules read them: lower case, «ё» as «е», no punctuation, an
/// apostrophe as a space.
pub struct Examples(pub BTreeMap<String, Vec<String>>);

impl Leak for Examples {
    type Owned = Option<BTreeMap<String, Vec<String>>>;
    fn leak(owned: Self::Owned) -> Result<Self, String> {
        Ok(Examples(owned.unwrap_or_default()))
    }
}

impl Pack {
    /// A pack's text read: every field there and no other, every pattern compiling and naming only the groups the
    /// talk reads, every template with the English pack's slots. The examples and the forms are checked apart
    /// (`check`). A template that does not fit its slots refuses the pack: the check of a pack file and of a draft.
    pub fn read(text: &str) -> Result<Pack, String> {
        let (pack, unfit) = Pack::fitted(text)?;
        match unfit.first() {
            Some(first) => Err(first.clone()),
            None => Ok(pack),
        }
    }

    /// A pack's text read as `read` does, except that a template that does not fit its slots takes the English
    /// pack's words in its place; the misfits are returned with the pack. A kept or fetched pack made before a
    /// template's slots changed is still taken, that one line in English.
    pub fn fitted(text: &str) -> Result<(Pack, Vec<String>), String> {
        let mut object: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(text).map_err(|error| error.to_string())?;
        // The header is the foundation's.
        for key in ["version", "format", "status"] {
            object.remove(key);
        }
        added_words(&mut object)?;
        let language =
            object.get("language").and_then(serde_json::Value::as_str).ok_or("language: missing")?.to_string();
        if let Some(units) = object
            .get_mut("work")
            .and_then(|work| work.get_mut("say"))
            .and_then(|say| say.get_mut("units"))
            .and_then(serde_json::Value::as_object_mut)
        {
            units.insert("language".into(), serde_json::Value::String(language));
        }
        let english = BUILT_IN.iter().find(|(code, _)| *code == crate::locale::FALLBACK).map(|(_, text)| *text);
        let mut unfit = check::fit_slots(&mut object, english)?;
        let english: Option<serde_json::Value> = english.and_then(|english| serde_json::from_str(english).ok());
        // A line the talk reads and the pack has not — one added after the pack was made — takes the English words,
        // as a line of old slots does: the reader says which line is missing, the English pack gives it, and the
        // reading goes on. The shape decides what is missing, so a field a language may leave out (a plural form,
        // the examples) is never filled; the second re-check of 11.12, N46, where a pack without `work.build` was
        // refused whole.
        let pack = loop {
            match <Pack as Leak>::leak(object.clone()) {
                Ok(pack) => break pack,
                Err(why) => {
                    let path: Option<Vec<&str>> = why.strip_suffix(": missing").map(|path| path.split(": ").collect());
                    let filled = path.as_deref().filter(|_| unfit.len() < MISSING_MAX).and_then(|path| {
                        english.as_ref().and_then(|english| fill_missing(&mut object, english, path).then_some(path))
                    });
                    match filled {
                        Some(path) => unfit.push(format!("{}: missing, the English words", path.join("."))),
                        None => return Err(why),
                    }
                }
            }
        };
        check::patterns(&pack)?;
        Ok((pack, unfit))
    }
}

/// Lines a pack may lack and still be taken with the English words for them, at most.
const MISSING_MAX: usize = 200;

/// The English pack's value at `path` put into `object` at the same place; false when it has none there, or the way
/// runs through anything but objects.
fn fill_missing(
    object: &mut serde_json::Map<String, serde_json::Value>,
    english: &serde_json::Value,
    path: &[&str],
) -> bool {
    let Some((key, parents)) = path.split_last() else { return false };
    let mut from = english;
    let mut at = object;
    for part in parents {
        let Some(next) = from.get(*part) else { return false };
        from = next;
        let Some(into) = at.get_mut(*part).and_then(serde_json::Value::as_object_mut) else { return false };
        at = into;
    }
    match from.get(*key) {
        Some(words) if !at.contains_key(*key) => {
            at.insert(key.to_string(), words.clone());
            true
        }
        _ => false,
    }
}

/// The fields a format 1 pack has not (`leak::ADDED`) take the English pack's words.
fn added_words(object: &mut serde_json::Map<String, serde_json::Value>) -> Result<(), String> {
    let english = BUILT_IN.iter().find(|(code, _)| *code == crate::locale::FALLBACK).map(|(_, text)| *text);
    let english: serde_json::Value =
        serde_json::from_str(english.ok_or("no English pack")?).map_err(|error| error.to_string())?;
    for (path, key) in leak::ADDED {
        let mut at = Some(&mut *object);
        for part in *path {
            at = at.and_then(|at| at.get_mut(*part)).and_then(serde_json::Value::as_object_mut);
        }
        let Some(at) = at else { continue };
        if at.contains_key(*key) {
            continue;
        }
        let mut from = &english;
        for part in *path {
            from = &from[*part];
        }
        if let Some(words) = from.get(*key) {
            at.insert(key.to_string(), words.clone());
        }
    }
    Ok(())
}

impl Pack {
    /// The lines kept ahead in the household's own voice (src/speech/tts/phrase_cache.rs), so each is heard at once:
    /// the pack's `kept_ahead`, and those that answer words and commands taken in (talk/taken.rs).
    pub fn ahead(&self) -> Vec<&'static str> {
        let work = self.work;
        let (more, later) = (work.ack_more.unwrap_or_default(), work.ack_later.unwrap_or_default());
        [work.say.kept_ahead, work.ack, more, later, self.screen.queued.0].concat()
    }
}

impl Forms {
    /// The form of a category: its own, else `other`, else `many`.
    fn of(&self, category: &str) -> Option<&'static str> {
        let own = match category {
            "zero" => self.zero,
            "one" => self.one,
            "two" => self.two,
            "few" => self.few,
            "many" => self.many,
            _ => self.other,
        };
        own.or(self.other).or(self.many)
    }

    /// `n` with its word in a language: «5 секунд», «1 second».
    pub fn say(&self, language: &str, n: u64) -> String {
        let form = self.of(crate::skills::commands::category(language, n)).unwrap_or("{n}");
        form.replace("{n}", &n.to_string())
    }
}

impl NeedsWords {
    /// The needs' titles in a sentence after a line: « Нужен ключ Todoist.», « It needs: a, b.»; none — nothing.
    pub fn said(&self, titles: &[String]) -> String {
        let title = |title: &str| -> String {
            let title = title.trim();
            if !self.lower {
                return title.to_string();
            }
            let mut chars = title.chars();
            chars.next().map(|first| first.to_lowercase().chain(chars).collect()).unwrap_or_default()
        };
        match titles {
            [] => String::new(),
            [one] => {
                let first = one.split_whitespace().next().unwrap_or_default().to_lowercase();
                let line = self.one.iter().find(|(ending, _)| first.ends_with(ending)).or(self.one.last());
                format!(" {}", fill(line.map_or("", |(_, line)| *line), &[("title", &title(one))]))
            }
            many => {
                let list: Vec<String> = many.iter().map(|one| title(one)).collect();
                format!(" {}", fill(self.many, &[("list", &list.join(self.separator))]))
            }
        }
    }
}

impl SayWords {
    /// «сорок секунд», «2 минуты», «1 hour».
    pub fn duration(&self, ms: u64) -> String {
        let seconds = ms / 1000;
        let (forms, n) = match seconds {
            0..=59 => (&self.units.seconds, seconds.max(1)),
            60..=3599 => (&self.units.minutes, seconds / 60),
            _ => (&self.units.hours, seconds / 3600),
        };
        forms.say(self.units.language, n)
    }
}

/// The packs' reader: a template that no longer fits its slots is said in the log and takes the English words.
fn parse(text: &str) -> Result<Parsed, String> {
    let (pack, unfit) = Pack::fitted(text)?;
    if !unfit.is_empty() {
        tracing::warn!(
            target: "packs",
            "the talk pack of {}: the English words serve the lines it lacks or that do not fit their slots: {}",
            pack.language,
            unfit.join("; ")
        );
    }
    Ok(packs::leak(pack))
}

fn checked(parsed: &Parsed) -> Result<(), String> {
    let pack = parsed.downcast_ref::<&'static Pack>().ok_or("not a talk pack")?;
    check::pack(pack)
}

/// The kind's reader and its built-in packs, in the process's packs; any reader calls it first.
pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        packs::register(Spec { kind: Kind::Talk, format: FORMAT, parse, check: Some(checked), built_in: BUILT_IN })
    });
}

/// What a talk pack is chosen by: a language code (`ru`, `de`), or the letters' `Lang` of the code from before the
/// packs.
pub trait Language: Copy {
    fn code(self) -> String;
}

impl Language for &str {
    fn code(self) -> String {
        self.to_string()
    }
}

impl Language for &String {
    fn code(self) -> String {
        self.clone()
    }
}

impl Language for Lang {
    /// `Other` — no letters to tell by — is the household's language; none set — Russian.
    fn code(self) -> String {
        match self {
            Lang::Ru => "ru".into(),
            Lang::En => "en".into(),
            Lang::Other => crate::locale::text::household_now()
                .and_then(|code| crate::locale::normalize(&code))
                .unwrap_or_else(|| crate::locale::SOURCE.to_string()),
        }
    }
}

/// The talk pack of a language: its own, else the English one.
pub fn of(language: impl Language) -> &'static Pack {
    register();
    let code = crate::locale::normalize(&language.code()).unwrap_or_default();
    packs::current_static::<Pack>(Kind::Talk, &code)
        .or_else(|| packs::current_static::<Pack>(Kind::Talk, crate::locale::FALLBACK))
        .expect("the English talk pack is built in")
}

/// The talk packs the home holds: `ru`, `en`, the household's and the languages heard here.
pub fn held() -> Vec<&'static Pack> {
    register();
    packs::global().held().iter().filter_map(|code| packs::current_static::<Pack>(Kind::Talk, code)).collect()
}

/// The words of every pack the home holds, each once: for text an agent or a model writes, in any language.
pub fn words_of_all(pick: impl Fn(&'static Pack) -> &'static [&'static str]) -> Vec<&'static str> {
    let mut all: Vec<&'static str> = Vec::new();
    for pack in held() {
        for word in pick(pack) {
            if !all.contains(word) {
                all.push(word);
            }
        }
    }
    all
}

/// The words of a failure that has its own (`SpokenFailure`: no model on the line, the plan's limit).
pub fn spoken_of(error: &anyhow::Error) -> Option<String> {
    error
        .downcast_ref::<crate::dialog::llm::SpokenFailure>()
        .map(|failure| failure.phrase.trim().to_string())
        .filter(|phrase| !phrase.is_empty())
}

/// Said when an answer broke off: the failure's own words when it has them, else `failed` («подробности в пульте»):
/// the owner heard only «подробности в пульте» while the hub's model was off (hand check 01.12).
pub fn failed_words(pack: &Pack, spoken: Option<&str>) -> String {
    spoken.map(str::to_string).unwrap_or_else(|| pack.failed.to_string())
}

/// The chat's line of an answer that broke off, where the voice sends for the details: the failure's own words when it
/// has them, else what went wrong.
pub fn failed_line(pack: &Pack, spoken: Option<&str>, why: &str) -> String {
    let said = || fill(pack.work.say.failed, &[("why", &super::work_tools::clause(why))]);
    spoken.map(str::to_string).unwrap_or_else(said)
}

/// A template with its slots filled: `{name}` → its value; a slot without a value stays as it is. The one composer of
/// lines (layer 5 of docs/plans/continuous-talk-b9-fixes.md): a value is a piece of the template's sentence, so where
/// the sentence goes on right after it, the piece's own end goes (`piece`).
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut text = template.to_string();
    for (name, value) in values {
        let slot = format!("{{{name}}}");
        if !text.contains(&slot) {
            continue;
        }
        let mut filled = String::with_capacity(text.len() + value.len());
        let mut rest = text.as_str();
        while let Some(at) = rest.find(&slot) {
            filled.push_str(&rest[..at]);
            rest = &rest[at + slot.len()..];
            let (piece, skip) = piece(value, rest);
            filled.push_str(piece);
            rest = &rest[skip..];
        }
        filled.push_str(rest);
        text = filled;
    }
    text
}

/// What stands at `{name}` in a line this template was filled into: `fill` the other way round, for a record that keeps
/// its line alone. None: the line is not of this template, or nothing stands there.
pub fn unfill(template: &str, line: &str, name: &str) -> Option<String> {
    // With nothing in the last slot the space before it is gone from the line.
    let line = format!("{} ", line.trim_end());
    let mut parts = template.split('{');
    let mut rest = line.strip_prefix(parts.next()?)?;
    let mut found = "";
    for part in parts {
        // A slot, and the template's words from it to the next one.
        let (slot, after) = part.split_once('}')?;
        let at = if after.is_empty() { rest.len() } else { rest.find(after)? };
        if slot == name {
            found = rest[..at].trim();
        }
        rest = &rest[at + after.len()..];
    }
    Some(found).filter(|found| !found.is_empty()).map(str::to_string)
}

/// The marks that end a sentence with a full stop, in the packs' scripts.
const FULL_STOPS: &[char] = &['.', '。', '．', '।', '۔', '።'];
/// The marks a question or an exclamation ends with: such a piece keeps its own, and the line's full stop after it
/// goes.
const ASKS: &[char] = &['?', '!', '？', '！', '؟', '…'];
/// Whether a sentence ends at this mark, with a space or nothing after it (`next`). The wide marks need no space.
pub fn ends_sentence(mark: char, next: Option<char>) -> bool {
    let ends = FULL_STOPS.contains(&mark) || ASKS.contains(&mark);
    ends && (matches!(mark, '。' | '．' | '？' | '！') || next.is_none_or(char::is_whitespace))
}

/// The marks that open something: a slot before one of them is not followed by the line's own mark.
const OPENS: &[char] = &['(', '[', '«', '“', '„', '‘', '「', '『', '{'];

/// A value as it goes into a line before the template's `after`, and how much of `after` goes with it. Where the line
/// goes on right after the value — with a mark of its own («На паузе: {title}.», «{title}: готово.») or with its words
/// in lower case («{title} ещё ждёт») — the value is a piece of the line's sentence: its own full stop goes (a wish
/// said with one gave «по почте..»), and after a question or an exclamation the line's full stop goes instead. At the
/// line's end, or before a sentence of the line's own («{summary} Рассказать подробнее?»), the value stays whole.
fn piece<'a>(value: &'a str, after: &str) -> (&'a str, usize) {
    let goes_on = match after.chars().next() {
        Some(next) if next.is_whitespace() => after.trim_start().chars().next().is_some_and(char::is_lowercase),
        Some(next) => !next.is_alphanumeric() && !OPENS.contains(&next),
        None => false,
    };
    if !goes_on {
        return (value, 0);
    }
    let trimmed = value.trim_end();
    let piece = trimmed.trim_end_matches(FULL_STOPS);
    let stop = after.chars().next().filter(|next| FULL_STOPS.contains(next));
    match stop {
        Some(stop) if piece.ends_with(ASKS) => (piece, stop.len_utf8()),
        _ => (piece, 0),
    }
}

/// A line of parts (layer 5 of docs/plans/continuous-talk-b9-fixes.md): each trimmed, the empty ones left out, joined
/// by a space; the `head` is left out when the part after it begins with the same words — the pack's «Готово.» before
/// a summary that says «Готово: …» itself (the owner's check 94 of 20.12: «Готово. Готово: в Заметках…»). Compared by
/// words, case and marks aside, so it holds in every language.
pub fn line(head: &str, parts: &[&str]) -> String {
    let parts: Vec<&str> = parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()).collect();
    let head = head.trim();
    let said = parts.first().is_some_and(|first| begins_with(first, head));
    std::iter::once(head).filter(|head| !head.is_empty() && !said).chain(parts).collect::<Vec<_>>().join(" ")
}

/// Whether `text` begins with the words of `head`, case and marks aside.
pub fn begins_with(text: &str, head: &str) -> bool {
    fn words(text: &str) -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect()
    }
    let head = words(head);
    !head.is_empty() && words(text).starts_with(&head)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one composer (layer 5): a piece of a line loses its own full stop where the line goes on after it, keeps a
    /// question's mark in place of the line's, and stays whole at the line's end or before a sentence of its own.
    #[test]
    fn a_piece_put_into_a_line_loses_its_own_end_where_the_line_goes_on() {
        assert_eq!(fill("Учтено: {entry}.", &[("entry", "ответить по почте.")]), "Учтено: ответить по почте.");
        assert_eq!(fill("{title}: готово.", &[("title", "Покупки.")]), "Покупки: готово.");
        assert_eq!(fill("Done: «{title}».", &[("title", "Groceries.")]), "Done: «Groceries».");
        assert_eq!(
            fill("{title} ещё ждёт: {ask}", &[("title", "Отчёт."), ("ask", "Отправить?")]),
            "Отчёт ещё ждёт: Отправить?"
        );
        assert_eq!(fill("На паузе: {title}.", &[("title", "Что купить?")]), "На паузе: Что купить?");
        assert_eq!(fill("«{text}»", &[("text", "Какой выбрать?")]), "«Какой выбрать?»");
        assert_eq!(
            fill("{summary} Рассказать подробнее?", &[("summary", "Нашла три.")]),
            "Нашла три. Рассказать подробнее?"
        );
        assert_eq!(fill("Готово: {summary}", &[("summary", "всё.")]), "Готово: всё.");
        assert_eq!(fill("已完成：{title}。", &[("title", "购物清单。")]), "已完成：购物清单。");
        assert_eq!(fill("{a} and {a}.", &[("a", "x.")]), "x and x.");
        assert_eq!(fill("{left}", &[]), "{left}");
    }

    /// What a slot held is read back from the line, whatever goes on after it; a line of another template has none.
    #[test]
    fn a_line_tells_what_its_slot_was_filled_with() {
        let failed = "{title}: не получилось — {why}. Подробности в чате.";
        let line = fill(failed, &[("title", "Отели: где жить?"), ("why", "нет связи. Совсем")]);
        assert_eq!(unfill(failed, &line, "title").as_deref(), Some("Отели: где жить?"));
        assert_eq!(unfill(failed, &line, "why").as_deref(), Some("нет связи. Совсем"));
        assert_eq!(unfill(failed, "Отели: готово.", "why"), None);
        let unfinished = "{title}: не доделано — {why}. {summary}";
        let line = "Отели: не доделано — кончилось время.";
        assert_eq!(unfill(unfinished, line, "why").as_deref(), Some("кончилось время"), "nothing in the last slot");
        assert_eq!(unfill(unfinished, line, "summary"), None);
        assert_eq!(unfill("{title}: готово.", "Отели: готово. Рассказать?", "title").as_deref(), Some("Отели"));
    }

    /// The pack's head word is not put before a part that begins with it, in any language.
    #[test]
    fn a_head_is_not_put_before_a_part_that_begins_with_it() {
        assert_eq!(
            line("Готово.", &["Готово: в Заметках создана заметка.", ""]),
            "Готово: в Заметках создана заметка."
        );
        assert_eq!(line("Готово.", &["Готово."]), "Готово.");
        assert_eq!(
            line("Готово.", &["Нашла три отеля.", "Рассказать подробнее?"]),
            "Готово. Нашла три отеля. Рассказать подробнее?"
        );
        assert_eq!(line("Done.", &["done — the note is made."]), "done — the note is made.");
        assert_eq!(line("Done.", &["Doneness checked."]), "Done. Doneness checked.");
        assert_eq!(line("", &["  ", "Подробности в чате."]), "Подробности в чате.");
    }

    #[test]
    fn every_pack_names_the_assistant_and_none_names_a_station() {
        assert_eq!((of(Lang::Ru).name, of(Lang::En).name, of(Lang::Other).name), ("ДиВи", "Deevi", "ДиВи"));
        for pack in [of(Lang::Ru), of(Lang::En)] {
            let all = format!("{}\n{}\n{}\n{}", pack.description, pack.persona, pack.voice_rules.join("\n"), pack.here);
            for word in ["Алис", "колонк", "Яндекс", "Alice", "speaker", "station", "Yandex"] {
                assert!(!all.contains(word), "{word} in the pack of {}", pack.name);
            }
            assert!(pack.persona.contains(pack.name));
        }
    }

    /// The capabilities of the catalog a text names: by a name in English, whole («alarms», «do not disturb») or one
    /// of many («alarm»); by a word of its title in Russian in any of its forms («Будильники»: «будильников»).
    fn capabilities_named(text: &str) -> Vec<&'static str> {
        use crate::core::capabilities::CAPABILITY_NAMES;
        let words: Vec<String> = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_string)
            .collect();
        let spaced = format!(" {} ", words.join(" "));
        let length = |word: &str| word.chars().count();
        CAPABILITY_NAMES
            .iter()
            .filter(|capability| {
                let name = capability.as_str().replace('_', " ");
                let one = name.strip_suffix('s').filter(|one| length(one) > 3).unwrap_or(&name);
                let english = [name.as_str(), one].iter().any(|form| spaced.contains(&format!(" {form} ")));
                let title = capability.info().title.to_lowercase();
                let russian = title.split(|c: char| !c.is_alphabetic()).filter(|word| length(word) >= 4).any(|word| {
                    let stem: String = word.chars().take(length(word) - 1).collect();
                    words.iter().any(|said| said.starts_with(&stem) && length(said) <= length(word) + 2)
                });
                english || russian
            })
            .map(|capability| capability.as_str())
            .collect()
    }

    /// The hand check of 11.12 (finding 1) and the owner's rule for its fix: the line every computer prompt carries
    /// names what the computer has not — it named timers once the computer kept its own, and the face answered «только
    /// на колонке» with `set_timer` offered. What a device has and lacks is its picture's alone (talk/recent.rs, from
    /// the hands it declares), so the line names no capability at all: none can clash with the picture again.
    #[test]
    fn the_computer_s_line_names_no_capability() {
        for pack in [of(Lang::Ru), of(Lang::En)] {
            assert_eq!(capabilities_named(pack.here), Vec::<&str>::new(), "{}", pack.here);
        }
        // What the line said before: the check reads such a line.
        let before = "Ты на компьютере: музыки, радио, будильников, громкости и света здесь нет.";
        assert_eq!(capabilities_named(before), ["volume", "radio", "music", "alarms"]);
        assert_eq!(
            capabilities_named("There is no music, radio, alarm or volume here."),
            ["volume", "radio", "music", "alarms"]
        );
    }

    #[test]
    fn says_a_duration_in_the_form_its_number_takes() {
        let ru = &of(Lang::Ru).work.say;
        let said: Vec<String> = [1_000, 2_000, 5_000, 21_000, 40_000, 60_000, 180_000, 660_000, 3_600_000]
            .iter()
            .map(|ms| ru.duration(*ms))
            .collect();
        assert_eq!(
            said,
            [
                "1 секунду",
                "2 секунды",
                "5 секунд",
                "21 секунду",
                "40 секунд",
                "1 минуту",
                "3 минуты",
                "11 минут",
                "1 час"
            ]
        );
        let en = &of(Lang::En).work.say;
        assert_eq!(
            (en.duration(1_000), en.duration(40_000), en.duration(7_200_000)),
            ("1 second".into(), "40 seconds".into(), "2 hours".into())
        );
    }

    #[test]
    fn fills_the_slots_of_a_template() {
        assert_eq!(
            fill("- В работе [{label}]: {title}", &[("label", "р3"), ("title", "Испанский")]),
            "- В работе [р3]: Испанский"
        );
        assert_eq!(fill("{a} и {b}", &[("a", "раз")]), "раз и {b}", "a slot without a value stays");
    }

    /// Every template of every pack has the slots its frame fills, and no other: a translation that drops one
    /// loses a word, one that invents one shows its braces.
    #[test]
    fn every_pack_has_the_slots_of_every_template() {
        let slots = |text: &str| -> Vec<String> {
            let mut found = Vec::new();
            let mut rest = text;
            while let Some(start) = rest.find('{') {
                let Some(end) = rest[start..].find('}') else { break };
                found.push(rest[start + 1..start + end].to_string());
                rest = &rest[start + end + 1..];
            }
            found.sort();
            found
        };
        for pack in [of(Lang::Ru), of(Lang::En)] {
            let work = pack.work;
            let expected: &[(&str, &str, &[&str])] = &[
                ("working", work.working, &["doing", "face", "label", "since", "title"]),
                ("asked", work.asked, &["asks"]),
                ("ask", work.ask, &["text"]),
                ("awaiting", work.awaiting, &["ago", "face", "label", "said", "title"]),
                ("unfinished", work.unfinished, &["ago", "face", "label", "said", "title"]),
                ("interrupted", work.interrupted, &["ago", "face", "label", "title"]),
                ("recent", work.recent, &["end", "face", "label", "title"]),
                ("desk", work.desk, &["list"]),
                ("more", work.more, &["n"]),
                ("seconds", work.seconds, &["n"]),
                ("minutes", work.minutes, &["n"]),
                ("hours", work.hours, &["n"]),
                ("days", work.days, &["n"]),
                ("say.started", work.say.started, &["title"]),
                ("say.started_first", work.say.started_first, &["title"]),
                ("say.noted_after", work.say.noted_after, &["system", "title"]),
                ("say.placed", work.say.placed, &["entry"]),
                ("say.taken_out", work.say.taken_out, &["entry"]),
                ("say.result", work.say.result, &["result", "title"]),
                ("say.step_done", work.say.step_done, &["entry"]),
                ("say.again", work.say.again, &["title", "version"]),
                ("say.similar", work.say.similar, &["title"]),
                ("say.meant", work.say.meant, &["title"]),
                ("say.which", work.say.which, &["list"]),
                ("say.built_in", work.say.built_in, &["title"]),
                ("say.failed", work.say.failed, &["why"]),
                ("say.ready_line", work.say.ready_line, &["title"]),
                ("say.hosts", work.say.hosts, &["hosts"]),
                ("say.unfinished_line", work.say.unfinished_line, &["title"]),
                ("say.cut_line", work.say.cut_line, &["title"]),
                ("say.overthought_line", work.say.overthought_line, &["title"]),
                ("say.unchanged_line", work.say.unchanged_line, &["title"]),
                ("say.gone", work.say.gone, &["title"]),
                ("say.queued_in", work.say.queued_in, &["in", "title"]),
                ("say.waiting", work.say.waiting, &["title"]),
                ("queued", work.queued, &["face", "label", "title"]),
                ("say.failed_line", work.say.failed_line, &["title"]),
                ("say.failed_why_line", work.say.failed_why_line, &["title", "why"]),
                ("say.changed", work.say.changed, &["text", "title"]),
                ("say.on_desk_needs_open", work.say.on_desk_needs_open, &["needs"]),
                ("say.fill_first", work.say.fill_first, &["needs", "title"]),
                ("say.not_on", work.say.not_on, &["why"]),
                ("say.on_desk_needs_tile", work.say.on_desk_needs_tile, &["needs"]),
                ("say.working", work.say.working, &["doing", "since"]),
                ("say.ready", work.say.ready, &["title"]),
                ("say.remind", work.say.remind, &["ask", "title"]),
                ("say.stopped", work.say.stopped, &["title"]),
                ("say.stops_next", work.say.stops_next, &["title"]),
                ("say.held", work.say.held, &["title"]),
                ("say.held_at", work.say.held_at, &["done", "title", "total"]),
                ("say.cut", work.say.cut, &["title"]),
                ("say.not_going", work.say.not_going, &["title"]),
                ("say.resumed", work.say.resumed, &["title"]),
                ("say.cancelled", work.say.cancelled, &["title"]),
                ("say.going_already", work.say.going_already, &["title"]),
                ("system.handed_at", work.system.handed_at, &["when"]),
                ("say.can", work.say.can, &["what"]),
                ("system.starts_at", work.system.starts_at, &["when"]),
                ("system.off", work.system.off, &["system"]),
                ("system.off_ask", work.system.off_ask, &["system"]),
                ("handoff.files", work.handoff.files, &["files", "n"]),
                ("handoff.folded", work.handoff.folded, &["counts"]),
                ("handoff.edits", work.handoff.edits, &["files", "n"]),
                ("handoff.ran", work.handoff.ran, &["command"]),
                ("handoff.denied", work.handoff.denied, &["tool", "why"]),
                ("handoff.why_failed", work.handoff.why_failed, &["why"]),
                ("handoff.left", work.handoff.left, &["id", "system"]),
                ("handoff.resumed", work.handoff.resumed, &["system", "title"]),
                ("handoff.offer", work.handoff.offer, &["system"]),
                ("handoff.unfinished", work.handoff.unfinished, &["summary", "title"]),
                ("handoff.cloud_q", work.handoff.cloud_q, &["system"]),
                ("handoff.same", work.handoff.same, &["system"]),
                ("handoff.no_folder", work.handoff.no_folder, &["system"]),
            ];
            for (name, template, wanted) in expected {
                assert_eq!(slots(template), *wanted, "{name} of {}", pack.name);
            }
        }
    }

    /// A failure with its own words is said by them, any other by «подробности в чате» (hand check 01.12), and the chat
    /// has them: what went wrong stands there.
    #[test]
    fn a_failure_with_its_words_is_said_by_them() {
        let pack = of(Lang::Ru);
        let spoken = anyhow::Error::new(crate::dialog::llm::SpokenFailure {
            phrase: "Модель на этом компьютере не отвечает, а запасной модели нет.".into(),
            detail: "no model".into(),
            held: None,
        });
        let said = failed_words(pack, spoken_of(&spoken).as_deref());
        assert_eq!(said, "Модель на этом компьютере не отвечает, а запасной модели нет.");
        assert_eq!(failed_line(pack, Some(&said), "no model"), said);
        let plain = anyhow::anyhow!("connection refused");
        assert_eq!(failed_words(pack, spoken_of(&plain).as_deref()), pack.failed);
        assert_eq!(failed_line(pack, None, "connection refused"), "Не получилось: connection refused.");
    }

    /// The built-in packs pass the check a pack from the server passes: their examples, their forms.
    #[test]
    fn the_built_in_packs_pass_their_check() {
        for code in ["ru", "en"] {
            let pack = of(code);
            assert_eq!(pack.language, code);
            check::pack(pack).unwrap_or_else(|error| panic!("the {code} talk pack: {error}"));
            assert!(!pack.examples.0.is_empty());
        }
    }

    /// A language without a talk pack takes the English one, not Russian (docs/plans/multilingual-speech.md).
    #[test]
    fn a_language_without_a_pack_takes_the_english_one() {
        assert_eq!(of("de").language, "en");
        assert_eq!(of("ru-RU").language, "ru");
    }

    /// What a thing needs is said as the Rust packs said it: the Russian form by the title's first word.
    #[test]
    fn says_what_a_thing_needs_in_its_language() {
        let ru = &of(Lang::Ru).work.say.needs;
        let titles = |all: &[&str]| all.iter().map(|title| title.to_string()).collect::<Vec<_>>();
        assert_eq!(ru.said(&[]), "");
        assert_eq!(ru.said(&titles(&["Ключ Todoist"])), " Нужен ключ Todoist.");
        assert_eq!(ru.said(&titles(&["Почта"])), " Нужна почта.");
        assert_eq!(ru.said(&titles(&["Имя ученика"])), " Нужно имя ученика.");
        assert_eq!(ru.said(&titles(&["Место"])), " Нужно место.");
        assert_eq!(ru.said(&titles(&["Ключ Todoist", " Почта "])), " Нужны: ключ Todoist, почта.");
        let en = &of(Lang::En).work.say.needs;
        assert_eq!(en.said(&titles(&["Todoist key"])), " It needs Todoist key.");
        assert_eq!(en.said(&titles(&["Todoist key", "Email"])), " It needs: Todoist key, Email.");
    }

    fn english() -> serde_json::Value {
        serde_json::from_str(BUILT_IN[1].1).expect("the English talk pack is JSON")
    }

    fn read(value: &serde_json::Value) -> Result<Pack, String> {
        Pack::read(&value.to_string())
    }

    fn refused(value: &serde_json::Value) -> String {
        match read(value) {
            Ok(_) => panic!("a broken pack was taken"),
            Err(error) => error,
        }
    }

    /// A pack from the server made before the workshop's door, its old template and the handoff's and the resume's
    /// rules went still carries their words and examples: it is still taken and passes its check.
    #[test]
    fn an_older_pack_with_retired_words_is_still_taken() {
        let mut older = english();
        older["work"]["door"] = "- The workshop is open.".into();
        older["work"]["say"]["door_open"] = "The workshop is open. What shall we make?".into();
        older["work"]["say"]["door_closed"] = "The workshop is closed.".into();
        older["work"]["folder"]["cues"] = serde_json::json!(["folder", "repo"]);
        // Drafted before one pause (fix 26 of docs/plans/continuous-talk-b9-fixes.md).
        older["screen"]["mouse_taken"] = "You took the mouse: I stopped.".into();
        let rules = &mut older["work"]["rules"];
        rules["door_open"] = serde_json::json!(["^(?:workshop|open the workshop)$"]);
        rules["door_close"] = serde_json::json!(["^(?:leave the workshop|close the workshop)$"]);
        rules["door_open_any"] = serde_json::json!({ "all": [["open"], ["workshop"]], "extra": 2 });
        rules["door_close_any"] = serde_json::json!({ "all": [["leav"], ["workshop"]], "extra": 2 });
        rules["start"] = serde_json::json!(["^(?:make) (?P<what>widget)(?: (?P<ask>.+))?$"]);
        rules["hand_work"] = serde_json::json!(["^let (?P<to>.+?) take over$"]);
        rules["go_on"] = serde_json::json!(["^continue yesterday s work$"]);
        older["examples"]["work.rules.door_open"] = serde_json::json!(["workshop"]);
        older["examples"]["work.rules.start"] = serde_json::json!(["make widget"]);
        older["examples"]["work.rules.go_on"] = serde_json::json!(["continue yesterday s work"]);
        // A format 1 pack: the old build words, and no hand-over lines (they take the English ones).
        for key in ["started", "busy", "later", "gone", "handed", "same", "no_builder", "workshop_names", "workshop_to"]
        {
            older["work"]["build"][key] = "{title}".into();
        }
        let system = older["work"]["system"].as_object_mut().unwrap();
        system.remove("handed");
        // Drafted before the person was no longer told which agent does it.
        system.insert("handed_away".into(), "The main agent is away.".into());
        let pack: &'static Pack = Box::leak(Box::new(read(&older).unwrap_or_else(|error| panic!("{error}"))));
        check::pack(pack).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pack.work.system.handed, of(Lang::En).work.system.handed);

        let mut misplaced = english();
        misplaced["work"]["say"]["start"] = serde_json::json!(["^make$"]);
        assert!(refused(&misplaced).contains("start: no such field"));
    }

    /// A pack file is refused for a lost or an unknown field, a broken pattern, a group the talk does not
    /// read, a lost slot; its check fails for an example its rule does not take and for forms that miss a number.
    #[test]
    fn a_broken_pack_is_refused() {
        assert!(read(&english()).is_ok());

        let mut lost = english();
        lost["work"]["say"].as_object_mut().unwrap().remove("started");
        assert!(
            refused(&lost).contains("work.say.started: missing"),
            "a file is refused; a kept pack takes the English line"
        );

        let mut unknown = english();
        unknown["chat"]["say"]["creatd"] = "Made.".into();
        assert!(refused(&unknown).contains("creatd"));

        let mut broken = english();
        broken["store"]["open"] = serde_json::json!(["^(?:open the store$"]);
        assert!(refused(&broken).contains("store.open"));

        let mut group = english();
        group["store"]["install"] = serde_json::json!(["^install (?P<app>.+)$"]);
        assert!(refused(&group).contains("app"));

        let mut slot = english();
        slot["work"]["say"]["started"] = "Started.".into();
        assert!(refused(&slot).contains("title"));

        let mut example = english();
        example["examples"]["store.open"] = serde_json::json!(["close the store"]);
        let pack: &'static Pack = Box::leak(Box::new(read(&example).unwrap_or_else(|error| panic!("{error}"))));
        assert!(check::pack(pack).unwrap_err().contains("close the store"));

        let mut forms = english();
        forms["work"]["say"]["units"]["seconds"] = serde_json::json!({"one": "{n} second"});
        let pack: &'static Pack = Box::leak(Box::new(read(&forms).unwrap_or_else(|error| panic!("{error}"))));
        assert!(check::pack(pack).unwrap_err().contains("seconds"));
    }

    /// The second re-check of 11.12, N46: a kept pack made before `work.say.noted` took `{title}` for `{text}` was
    /// refused whole, and its language fell back to English. A kept or a fetched pack loses only the lines that no
    /// longer fit their slots: they take the English words, the rest is its own; a pack file's check still fails.
    #[test]
    fn a_pack_with_a_line_of_old_slots_is_taken_with_that_line_in_english() {
        let mut older: serde_json::Value =
            serde_json::from_str(include_str!("../../../../../gateway/locales/talk/id.json")).expect("id is JSON");
        older["language"] = "zu".into();
        older["version"] = 99.into();
        older["work"]["say"]["noted"] = "Akan kutambahkan: {text}.".into();
        older["work"]["say"]["going_on"] = "Baik, kulanjutkan {who}.".into();
        let text = older.to_string();

        let (pack, unfit) = Pack::fitted(&text).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(unfit.len(), 2, "{unfit:?}");
        assert!(unfit.iter().any(|line| line.starts_with("work.say.going_on")), "{unfit:?}");
        assert!(unfit.iter().any(|line| line.starts_with("work.say.noted") && line.contains("text")), "{unfit:?}");
        let en = of("en");
        assert_eq!(pack.work.say.noted, en.work.say.noted);
        assert_eq!(pack.work.say.going_on, en.work.say.going_on);
        assert_eq!(pack.work.say.extra_what, "Apa yang mau ditambahkan?", "the rest is its own");
        let pack: &'static Pack = Box::leak(Box::new(pack));
        check::pack(pack).unwrap_or_else(|error| panic!("{error}"));

        // Strict where a file or a draft is checked.
        assert!(Pack::read(&text).err().is_some_and(|why| why.contains("work.say.")));
        assert!(matches!(
            crate::language_packs::check(packs::Kind::Talk, "zu", &text),
            Err(packs::Refusal::Check(why)) if why.contains("work.say.")
        ));

        // Taken as a kept pack is: in use for its language, the line in English.
        register();
        packs::global().offer(packs::Kind::Talk, "zu", &text).unwrap_or_else(|refusal| panic!("{refusal}"));
        let taken = of("zu");
        assert_eq!(taken.language, "zu");
        assert_eq!(taken.work.say.noted, en.work.say.noted);
        assert_eq!(taken.work.say.extra_what, "Apa yang mau ditambahkan?");
    }

    /// A kept pack of before 25.12 has one way of each line that has several now, a queue's line of its own for folders
    /// and for the background, and no lines for a question: it is taken whole, with nothing in English.
    #[test]
    fn a_pack_with_one_way_of_a_line_is_taken_as_it_is() {
        let mut older: serde_json::Value =
            serde_json::from_str(include_str!("../../../../../gateway/locales/talk/id.json")).expect("id is JSON");
        older["work"]["say"]["noted"] = "Akan kutambahkan ke «{title}».".into();
        older["work"]["say"]["queued_next"] = "Ini menyusul: {title}.".into();
        older["screen"]["queued"] = "Saya kerjakan setelah ini.".into();
        older["work"]["folder"]["queued"] = "{title}: dalam antrean.".into();
        older["work"]["background"]["queued"] = "{title}: dalam antrean.".into();
        older["work"]["say"].as_object_mut().expect("say").remove("noted_later");
        for key in ["ack_more", "ack_later"] {
            older["work"].as_object_mut().expect("work").remove(key);
        }
        let (pack, unfit) = Pack::fitted(&older.to_string()).unwrap_or_else(|error| panic!("{error}"));
        assert!(unfit.is_empty(), "{unfit:?}");
        assert_eq!(pack.work.say.noted, Ways(&["Akan kutambahkan ke «{title}»."]));
        assert_eq!(pack.work.say.queued_next, Ways(&["Ini menyusul: {title}."]));
        assert_eq!(pack.screen.queued, Ways(&["Saya kerjakan setelah ini."]));
        assert!(pack.work.say.noted_later.is_none() && pack.work.ack_later.is_none() && pack.work.ack_more.is_none());

        let mut empty = older;
        empty["work"]["say"]["noted"] = serde_json::json!([]);
        let (pack, unfit) = Pack::fitted(&empty.to_string()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(pack.work.say.noted, of("en").work.say.noted, "no way at all: the English ones");
        assert_eq!(unfit.len(), 1, "{unfit:?}");
    }

    /// The third start of 11.12: the kept packs of bn, id, tl and tr were refused whole for `work: build: missing`,
    /// a part the talk took after they were made. A kept pack that lacks a line takes the English words for it; a
    /// plural form a language leaves out stays out; a pack file's check still fails.
    #[test]
    fn a_pack_without_a_line_added_later_is_taken_with_that_line_in_english() {
        let mut older: serde_json::Value =
            serde_json::from_str(include_str!("../../../../../gateway/locales/talk/id.json")).expect("id is JSON");
        older["language"] = "zv".into();
        older["version"] = 99.into();
        older["work"].as_object_mut().expect("work").remove("build");
        older["work"]["say"].as_object_mut().expect("say").remove("extra_what");
        let text = older.to_string();

        let (pack, unfit) = Pack::fitted(&text).unwrap_or_else(|error| panic!("{error}"));
        assert!(unfit.iter().any(|line| line.starts_with("work.build: missing")), "{unfit:?}");
        assert!(unfit.iter().any(|line| line.starts_with("work.say.extra_what: missing")), "{unfit:?}");
        assert_eq!(unfit.len(), 2, "only what the shape needs: {unfit:?}");
        let en = of("en");
        assert_eq!(pack.work.say.extra_what, en.work.say.extra_what);
        assert!(pack.work.say.noted.0[0].starts_with("Akan kutambahkan"), "the rest is its own");
        let pack: &'static Pack = Box::leak(Box::new(pack));
        check::pack(pack).unwrap_or_else(|error| panic!("{error}"));

        assert!(Pack::read(&text).err().is_some_and(|why| why.contains("missing")), "a file stays strict");

        register();
        packs::global().offer(packs::Kind::Talk, "zv", &text).unwrap_or_else(|refusal| panic!("{refusal}"));
        assert_eq!(of("zv").work.say.extra_what, en.work.say.extra_what);
    }
}
