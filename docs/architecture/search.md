# Search in the home

Status: stage 1 of the plan is in `main`: the floor, the index, the sources «works», «chat»
and «journal», the model's `find` and `open_found`, the reader's way out. The source «results» came with
task-threads. This page is the contract the code follows.

The model searches the home's past with two tools: `find` (what was there, by words and dates) and `open_found` (one
found thing whole; not `open`, the name of Thinking's card's own tool). Behind them stand **sources**: the works, the
chat, the journal of requests, the results, later the memory, files and apps. A source is a small module on the floor that owns its
data; the search itself is a floor of its own.

## The floor

«Поиск», `crates/duowave-search`, module `search`, between «Права» and «Голос» (see [the floors](../ARCHITECTURE.md)).

- It uses only «Основание»: the SQLite `storage`, and the people and roles of `core::identity` for who may see what.
  Nothing from above.
- Every floor above may bring a source. The search knows a source only by its contract, the way the brain knows an
  ear only by `ear`. «Мозг» brings the works, the chat and the results (`talk/search_sources.rs`), «Журнал запросов» its
  requests (`requests/search_source.rs`).
- The program (`app.rs`) builds the registry (`search::Search`), adds each floor's source, registers the model's tools
  (`SearchConnector`, a connector of kind `Lookup`, as the memory gives `recall`) and fills the index in the background
  at the start. A build without some source has fewer sources, nothing else.

## The contract

```rust
/// One kind of the home's things that can be searched.
pub trait SearchSource: Send + Sync {
    /// Its kind as the model names it: one English word («works», «chat», «journal»).
    fn kind(&self) -> &'static str;
    /// What it holds, for the tools' description.
    fn about(&self) -> &'static str;
    /// One thing whole, by the id of its hit; None — gone, or not `who`'s to see.
    fn open(&self, id: &str, who: &Seeker) -> Option<Found>;
    /// Its things already there, `count` from the `from`th on: the index's first filling.
    fn rows(&self, from: usize, count: usize) -> Vec<Row>;
    /// Things of a store of its own (a source that keeps no rows in the index); empty by default.
    fn search(&self, query: &Query, who: &Seeker) -> Vec<Hit> { Vec::new() }
}

pub struct Query { pub words: Vec<String>, pub since: Option<u64>, pub until: Option<u64>, pub kinds: Vec<String>, pub limit: usize }
pub struct Hit { pub reference: String, pub kind: String, pub title: String, pub at: u64, pub state: Option<String>, pub snippet: String, pub score: f64 }
pub struct Found { pub kind: String, pub title: String, pub at: u64, pub state: Option<String>, pub text: String }
pub enum Seeker { Person(String), Household }
```

Most sources need no search code of their own: they write their rows to the shared index where their data changes,
on the same connection (in the same transaction where there is one), and let it answer.

```rust
search::index::put(conn, &Row { kind, id, owner, at, title, body, state })?;   // written or changed; same row — no work
search::index::remove(conn, "works", id)?;                                      // erased
search::index::keep_only(conn, "works", "SELECT id FROM works")?;               // erased in bulk: what the source still has
```

A reference is `<kind>:<id>` (`works:17`, `chat:342`, `journal:<request id>`); `open_found` takes it back.

## The index

Migration 0022: a table `search_rows` (the kind, the id, whose it is, when, the title and the body as they are, the
state, and the normalized words twice: `head`, of the thing's start — its title and the first 400 characters of its
body — and `terms`, of all of it) and an FTS5 table `search_index` over the two, its content in `search_rows`, kept by
triggers. A query matches any of its terms and ranks by BM25, a word at a thing's start weighing twice (an agent's
answer six thousand characters long is not drowned by its length), a quarter of the weight going to freshness; a
query without words gives the newest things in its dates. Each source is asked on its own, and each that has a match
keeps its best one among the hits (8 by default, 10 at most): the phrases that asked about an agent's work, said again
and again, would otherwise push the work out (the copy of the home's database, 01.12). `search_filled` notes which
sources are in, by the version of the terms: at the first start after the update, and after a new version of
`text.rs`, a source's rows are written anew from its own data, 200 at a time, on a thread of its own.

Erasing a thing erases its row: a chat line forgotten («Забудь совсем»), folded into its day, moved, or deleted with
its project; a work dropped a month after its end; a request the journal let go.

## Words of any language

`search::text::terms(text)` gives the same terms for a thing and for a question:

- **charabia** (Meilisearch's tokenizer) splits by script and normalizes case, diacritics and letter forms; it is
  taken without the scripts that need dictionaries (Chinese, Japanese, Korean, Thai, Khmer).
- The letters charabia leaves apart are put together again (Unicode NFC: «й» stays «й»), and Cyrillic «ё» is «е».
- **rust-stemmers** (Snowball) stems each word by its own letters: Cyrillic with Russian stems; Latin with English
  stems always, and with the stems of the Latin language charabia tells (German, French…); Greek, Arabic, Tamil with
  theirs. «Лазаде» and «Лазада» meet, «boards» and «board» meet.
- A script without a stemmer keeps the word and its first five letters.
- Every word keeps its normalized form too, so a name meets itself in any language. No household language is asked:
  a thing written before the household switched its language is found after.

The hub parses no words for meaning: the model turns «yesterday» into dates and gives the words, in several forms and
languages when unsure. Meaning across languages comes with stage 5.

## Who may see what

`Seeker::of(principal)`, as the chat sees it (`talk/chat.rs`, `owner_of`): a person signed in sees their own things
and the home's shared ones; the household's voice at a speaker (anyone in the room), a key, the gateway itself see
the shared ones. The index keeps the owner of every row; opening checks it before asking the source.

- A work is the home's, as the page «Работы» shows it to everyone.
- A chat line is whose its chat is: a person's general chat and projects are theirs, the home's shared chat is the
  home's. A line said inside a task is found too, and opens among the task's lines, not the chat's: the chat's column
  does not show it.
- A result is whose its chat is. It is found by its name, by the words that asked for each of its versions and by what
  the newest one says; one taken out of the list is not found.
- A request of the journal is whose the chat its phrase was said in is (`origin.thread`), the home's when it named
  none. Its words go to the index only while the memory keeps words (not while it is off or paused), as the chat; the
  first filling cannot tell a pause's words and writes what the journal keeps.

The tools need the memory's right (`use:memory`): a guest at a speaker does not search the home's past. They are not
offered after a text from outside the home (a page, a mail), as `remember` is not.

## The way out of the reader

The reader (`talk/reader.rs`) reads a phrase about the works into an act. When the act needs a work — show, the desk,
what was done, how a named thing goes — and no work of the device fits, the phrase goes to the conversation, where the
model has `find`, instead of «Сейчас в работе ничего нет». A bare «как там?» with nothing in work keeps that answer.

## Adding a source

1. Pick the floor that owns the data, and a kind name (one English word: «notes», «files»).
2. Write its rows to the index where the data changes, and erase them where it is erased.
3. Implement `SearchSource` (`open` whole, `rows` for the first filling) and add it in `app.rs` (or, for an app,
   declare `contributes.search` in its manifest: stage 3).
4. A test: a row written, found by a word in another form, not found by a seeker who may not see it, gone after erase.

The tools' description names the kinds the registry has, so the model learns of a new source without a change to the
prompt.

## Size

charabia (without dictionaries), rust-stemmers and the Unicode tables add about 0.75 MB to a program built as the
speaker's is (`-Os`, fat LTO), measured 01.12 on a probe: 0.33 MB the stemmers and Unicode, 0.43 MB charabia with its
language detection. If the speaker's flash calls for less, its build can keep the stemmers and split words by Unicode
alone.
