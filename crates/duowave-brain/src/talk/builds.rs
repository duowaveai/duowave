//! Who builds a thing (docs/plans/widgets-apps.md, §10, «One bench, many builders»). The Workshop's own agent, «Агент»
//! and the computer's harnesses all build at the same bench; the layer picks one for each build and keeps the count.
//!
//! - The choice is `router::who::who_builds`: the name said, the project's own system, «Кто строит», then the first
//!   free builder that takes it («Что поручать …?»), the Workshop last. None free: the queue.
//! - A builder is free when it is ready and has a place: the Workshop `Works::workshop_places`, the others their
//!   «Сколько строек сразу». A build's `system` is its builder: none while it waits as automatic.
//! - A started build never moves by itself: a limit asks (`build_waits`), the person may hand it on (`hand_build`).
//! - Each choice and each hand-over is a `route` event (kind `build`); a hand-over is a `handoff` with way `bench`.

use serde::Serialize;
use serde_json::json;

use super::asked::Kind;
use super::layer::{AgentReach, TalkLayer};
use super::origin::Origin;
use super::pack::{self, fill};
use super::work_tools::Refusal;
use super::works::{Offer, Question, Work, WorkState, APP, WORKSHOP};
use crate::course::{self, kinds, Event, How};
use crate::router::who::{
    self, BuildMode, BuildTo, BuildWhy, BuilderKind, BuilderNow, BuildersNow, GoneBuilder, WorkSystemsSetup,
    AGENT_BUILDER, PLACES_MOST, WORKSHOP_BUILDER,
};
use crate::utils::time::now_ms;

/// How long a limit's question waits for an answer.
const ASK_FOR_MS: u64 = 30 * 60_000;

/// A builder as `GET /api/v1/builders` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuilderView {
    pub id: String,
    pub title: String,
    pub kind: BuilderKind,
    /// `all`, `big` or `named`.
    pub mode: &'static str,
    pub places: usize,
    pub going: usize,
    pub ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Its places and answer are not the person's to change: the Workshop.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// «Кто строит» and the builders, in the automatic order, the Workshop last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildersView {
    pub builds: Option<String>,
    pub gone: Option<GoneBuilder>,
    pub loaded: bool,
    pub builders: Vec<BuilderView>,
}

/// Why a builder's setting was not changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSet {
    /// No such builder.
    Unknown,
    /// A value that cannot be: the Workshop's own, a mode or places out of range.
    Bad(String),
    /// The settings did not keep it.
    Failed(String),
}

fn normalized(text: &str) -> String {
    crate::memory::text::normalize(text).trim().to_string()
}

impl TalkLayer {
    /// The home's «who gets a work», with the builds' part.
    pub fn build_setup(&self) -> WorkSystemsSetup {
        self.settings.get().and_then(|settings| settings.get(&who::WORK_SYSTEMS, None)).unwrap_or_default()
    }

    fn keep_setup(&self, setup: &WorkSystemsSetup, actor: Option<crate::core::events::Actor>) -> Result<(), String> {
        let Some(settings) = self.settings.get() else { return Err("no settings here".into()) };
        settings.set(&who::WORK_SYSTEMS, setup, actor).map(|_| ()).map_err(|error| error.message)
    }

    /// The Workshop's own builder, as the language of these words names it.
    fn workshop_builder(&self, lang: &str) -> BuilderNow {
        let words = &pack::of(lang).work.build;
        BuilderNow {
            id: WORKSHOP_BUILDER.into(),
            title: words.workshop_to.to_string(),
            names: words.workshop_names.iter().map(|name| name.to_string()).collect(),
            kind: BuilderKind::Workshop,
            ready: true,
            why: None,
        }
    }

    /// The builders now, the Workshop last and always there.
    pub fn builders_now(&self) -> BuildersNow {
        let mut now = self.executor(WORKSHOP).map(|executor| executor.builders()).unwrap_or_default();
        now.list.retain(|builder| builder.id != WORKSHOP_BUILDER);
        now.list.push(self.workshop_builder(self.lang(super::COMPUTER)));
        if self.executor(WORKSHOP).is_none() {
            now.loaded = true;
        }
        now
    }

    /// A builder's title as said in this language: the Workshop's from the pack.
    pub(super) fn builder_title(&self, id: &str, now: &BuildersNow, lang: &str) -> String {
        if id == WORKSHOP_BUILDER {
            return pack::of(lang).work.build.workshop_to.to_string();
        }
        now.get(id).map(|builder| builder.title.clone()).unwrap_or_else(|| id.to_string())
    }

    /// How many builds a builder takes at once.
    pub fn builder_places(&self, setup: &WorkSystemsSetup, id: &str) -> usize {
        if id == WORKSHOP_BUILDER {
            return self.works.workshop_places();
        }
        who::places_of(setup, id)
    }

    /// Whether a builder takes a build now: ready, and a place left.
    pub(super) fn builder_free(&self, setup: &WorkSystemsSetup, now: &BuildersNow, id: &str) -> bool {
        now.get(id).is_some_and(|builder| builder.ready) && self.works.builds_going(id) < self.builder_places(setup, id)
    }

    /// A builder said by its id, title or a name (the Workshop by the pack's words too). None: not a builder.
    pub fn builder_named(&self, said: &str, device: &str) -> Option<String> {
        let said = normalized(said);
        if said.is_empty() {
            return None;
        }
        let now = self.builders_now();
        let workshop_words = [self.lang(device), "ru", "en"]
            .into_iter()
            .flat_map(|lang| {
                pack::of(lang).work.build.workshop_names.iter().chain([&pack::of(lang).work.build.workshop_to])
            })
            .map(|name| normalized(name))
            .collect::<Vec<_>>();
        if said == WORKSHOP_BUILDER || workshop_words.contains(&said) {
            return Some(WORKSHOP_BUILDER.into());
        }
        let said_stems = super::work_tools::stems(&said);
        now.list.iter().find_map(|builder| {
            let names = std::iter::once(&builder.id).chain(std::iter::once(&builder.title)).chain(builder.names.iter());
            let fits = names.map(|name| normalized(name)).filter(|name| name.chars().count() > 1).any(|name| {
                let stems = super::work_tools::stems(&name);
                name == said || (!stems.is_empty() && stems == said_stems)
            });
            fits.then(|| builder.id.clone())
        })
    }

    /// The builder of the project a work was asked in: the project's work folder's own system, when it builds. The own
    /// agent's system counts as `agent`.
    fn project_builder(&self, work: &Work, setup: &WorkSystemsSetup, now: &BuildersNow) -> Option<String> {
        let thread = work.origin.thread.as_deref()?;
        let chat = self.chat()?;
        let project = super::threads::thread(chat.db(), thread).ok().flatten()?;
        if project.kind != super::threads::ThreadKind::Project {
            return None;
        }
        let folder = project.folder?;
        let name = folder.rsplit(['/', '\\']).next().unwrap_or(&folder).to_lowercase();
        let system = setup.folders.get(&folder).cloned().or_else(|| {
            let port = self.folders().and_then(|executor| executor.giving().or_else(|| executor.port()))?;
            let (id, _) =
                port.folders().into_iter().find(|(id, title)| title.to_lowercase() == name || *id == folder)?;
            setup.folders.get(&id).cloned()
        })?;
        if now.get(&system).is_some() {
            return Some(system);
        }
        now.list
            .iter()
            .find(|builder| builder.kind == BuilderKind::Agent && builder.names.contains(&system))
            .map(|builder| builder.id.clone())
    }

    /// Whether a work's thing is big: what «Чутьё» `shape` decided for it, kept under its brief.
    pub fn build_is_big(work: &Work) -> bool {
        let (_, shaped) = super::shape::note_of(&work.brief);
        shaped.is_some_and(|shaped| who::is_big(Some(shaped.shape.as_str()), !shaped.set.is_empty()))
    }

    /// Who builds this work: the choice of `who_builds`, after a builder that went away is let go.
    pub(super) fn choose_build(&self, work: &Work, named: Option<&str>) -> BuildTo {
        self.reconcile_builders();
        let setup = self.build_setup();
        let now = self.builders_now();
        let project = self.project_builder(work, &setup, &now);
        let free: Vec<(String, bool)> =
            now.list.iter().map(|builder| (builder.id.clone(), self.builder_free(&setup, &now, &builder.id))).collect();
        let free: Vec<(&str, bool)> = free.iter().map(|(id, free)| (id.as_str(), *free)).collect();
        who::who_builds(&setup, named, project.as_deref(), Self::build_is_big(work), &free)
    }

    /// A picked builder no longer in the list (its card removed, the own link gone) is let go: «Кто строит» is
    /// automatic again, its answers go, the builds waiting for it wait for anyone, and its title is said once. Only
    /// once every source answered: a builder whose computer is off stays, not ready.
    pub fn reconcile_builders(&self) {
        let now = self.builders_now();
        if !now.loaded {
            return;
        }
        let mut setup = self.build_setup();
        let Some(picked) = setup.builds.clone() else { return };
        if now.get(&picked).is_some() {
            return;
        }
        let title = self.gone_title(&picked);
        setup.builds = None;
        setup.build_modes.remove(&picked);
        setup.build_places.remove(&picked);
        setup.builds_gone = Some(GoneBuilder { id: picked.clone(), title });
        if let Err(error) = self.keep_setup(&setup, None) {
            tracing::warn!(target: "talk", "the builder {picked} is gone, but the setup is not kept: {error}");
            return;
        }
        for work in self.works.all(None, Some(WorkState::Queued)) {
            if work.kind == APP && work.system.as_deref() == Some(picked.as_str()) {
                self.works.update(&work.id, |work| work.system = None);
            }
        }
        tracing::info!(target: "talk", "the builder {picked} is gone: builds are automatic again");
    }

    /// The last title a builder had, as the event log knows it from its last `route`; its id when none.
    fn gone_title(&self, id: &str) -> String {
        let read = self.works.db().and_then(|db| {
            let filter = course::Filter {
                kinds: vec![kinds::ROUTE.to_string()],
                limit: 200,
                newest: true,
                ..course::Filter::default()
            };
            course::read(db, &filter).ok()
        });
        read.unwrap_or_default()
            .into_iter()
            .find(|stored| stored.event.system.as_deref() == Some(id))
            .and_then(|stored| stored.event.text)
            .unwrap_or_else(|| id.to_string())
    }

    /// The line said once after a picked builder went away, before a build's words; cleared once said.
    pub(super) fn gone_line(&self, lang: &str) -> Option<String> {
        let mut setup = self.build_setup();
        let gone = setup.builds_gone.take()?;
        let _ = self.keep_setup(&setup, None);
        Some(fill(pack::of(lang).work.build.gone, &[("builder", &gone.title)]))
    }

    /// The build is bound to its builder (none: it waits as automatic).
    pub(super) fn bind_build(&self, work: &Work, builder: Option<&str>) -> Work {
        self.works.update(&work.id, |work| work.system = builder.map(str::to_string)).unwrap_or_else(|| work.clone())
    }

    /// The `route` event of a build: who builds it and why.
    pub(super) fn route_build(&self, work: &Work, builder: &str, why: BuildWhy, waits: bool) {
        let Some(db) = self.works.db() else { return };
        let now = self.builders_now();
        let title = self.builder_title(builder, &now, self.lang(super::COMPUTER));
        let course = work.course.clone().unwrap_or_else(|| course::NONE.to_string());
        let event = Event::new(course, kinds::ROUTE, course::DUOWAVE, How::Seen)
            .work(work.id.clone())
            .system(builder.to_string())
            .text(title)
            .data(json!({
                "executor": WORKSHOP,
                "why": why.as_str(),
                "waits": waits,
                "big": Self::build_is_big(work),
                "kind": "build",
            }));
        db.course().write(event);
    }

    /// Whether the home has more than the Workshop to build: then a build's start says who builds it.
    pub(super) fn many_builders(&self) -> bool {
        self.builders_now().list.len() > 1
    }

    /// A new build placed by the choice: started, bound and waiting, or in the queue. The words said, after the line
    /// of a builder gone, if any. `wait` is the two minutes' wait by voice, when the limits hold it.
    pub(super) fn place_build(
        &self,
        work: Work,
        named: Option<&str>,
        wait: Option<u64>,
    ) -> Result<(Work, String, bool), Refusal> {
        let lang = self.lang(work.device());
        let say = &pack::of(lang).work.say;
        let words = &pack::of(lang).work.build;
        let gone = self.gone_line(lang);
        let with_gone = |said: String| match &gone {
            Some(gone) => format!("{gone} {said}"),
            None => said,
        };
        let title = super::work_tools::in_sentence(&work.title);
        // Not going until it starts: a new record would hold a place of its own.
        let work = self.works.update(&work.id, |work| work.state = WorkState::Queued).unwrap_or(work);
        if let Some(wait) = wait {
            // The two minutes by voice: a named builder keeps the build, any other waits as automatic.
            let work = match named {
                Some(named) => self.bind_build(&work, Some(named)),
                None => work,
            };
            self.enqueue(&work, Some(wait));
            let said = fill(say.queued_in, &[("in", &say.duration(wait)), ("title", &title)]);
            return Ok((work, with_gone(said), false));
        }
        match self.choose_build(&work, named) {
            BuildTo::Start(builder, why) => {
                let work = self.bind_build(&work, Some(&builder));
                self.route_build(&work, &builder, why, false);
                let work = self.launch(work)?;
                let said = if self.many_builders() {
                    let now = self.builders_now();
                    fill(
                        words.started,
                        &[("title", &work.title), ("builder", &self.builder_title(&builder, &now, lang))],
                    )
                } else {
                    fill(self.started_words(work.device()), &[("title", &in_sentence_of(&work))])
                };
                Ok((work, with_gone(said), true))
            }
            BuildTo::Wait(builder, why) => {
                let work = self.bind_build(&work, Some(&builder));
                self.route_build(&work, &builder, why, true);
                let now = self.builders_now();
                let name = self.builder_title(&builder, &now, lang);
                let ready = now.get(&builder).is_some_and(|builder| builder.ready);
                let after = self.works.oldest_build(&builder).filter(|_| ready);
                self.enqueue(&work, None);
                let said = match after {
                    Some(after) => {
                        fill(words.busy, &[("builder", &name), ("title", &work.title), ("after", &after.title)])
                    }
                    None => fill(words.later, &[("builder", &name), ("title", &work.title)]),
                };
                Ok((work, with_gone(said), false))
            }
            BuildTo::Queue => {
                self.enqueue(&work, None);
                Ok((work, with_gone(fill(say.queued_next, &[("title", &title)])), false))
            }
        }
    }

    /// A build waiting in the queue starts when it can (`run_queue`): a bound one when its builder is free, an
    /// automatic one when the choice made again starts it. False: it waits on.
    pub(super) fn build_leaves_queue(&self, work: &Work) -> Option<Work> {
        let setup = self.build_setup();
        let now = self.builders_now();
        match work.system.as_deref() {
            // Bound to a builder that is gone for good: it waits for anyone.
            Some(builder) if now.loaded && now.get(builder).is_none() => {
                let work = self.bind_build(work, None);
                self.build_leaves_queue(&work)
            }
            Some(builder) => self.builder_free(&setup, &now, builder).then(|| work.clone()),
            None => match self.choose_build(work, None) {
                BuildTo::Start(builder, why) => {
                    let work = self.bind_build(work, Some(&builder));
                    self.route_build(&work, &builder, why, false);
                    Some(work)
                }
                _ => None,
            },
        }
    }

    /// Whether a build waiting in the queue could start now (the page «Работы»: `busy` or `next`).
    pub fn build_could_start(&self, work: &Work) -> bool {
        let setup = self.build_setup();
        let now = self.builders_now();
        match work.system.as_deref() {
            Some(builder) => self.builder_free(&setup, &now, builder),
            None => now.list.iter().any(|builder| {
                let takes = builder.id == WORKSHOP_BUILDER || setup.build_modes.contains_key(&builder.id);
                takes && self.builder_free(&setup, &now, &builder.id)
            }),
        }
    }

    /// A plan's limit holds a build (the executor heard `Limit`): «Лимит Codex кончился. Подождать, остановить или
    /// передать …?» — the first other free builder offered, else the Workshop. The build does not move by itself.
    pub fn build_waits(&self, draft: &str, until: Option<u64>, builder_title: &str) {
        let Some(work) = self.works.going_on(WORKSHOP, draft) else { return };
        let words = &pack::of(self.lang_of_work(&work)).work.folder;
        let setup = self.build_setup();
        let now = self.builders_now();
        let own = work.system.clone().unwrap_or_else(|| WORKSHOP_BUILDER.into());
        let other = now
            .list
            .iter()
            .filter(|builder| builder.id != own)
            .find(|builder| self.builder_free(&setup, &now, &builder.id))
            .or_else(|| now.get(WORKSHOP_BUILDER).filter(|_| own != WORKSHOP_BUILDER));
        let lang = self.lang_of_work(&work);
        let mut all = vec![words.choice_wait.to_string(), words.choice_stop.to_string()];
        let mut offers = Vec::new();
        if let Some(other) = other {
            let title = self.builder_title(&other.id, &now, lang);
            all.push(fill(words.choice_hand, &[("system", &title)]));
            offers.push(Offer { kind: "hand".into(), id: other.id.clone(), title });
        }
        let until_said =
            until.map(|until| fill(words.limit_until, &[("until", &super::folder::clock(until))])).unwrap_or_default();
        let text = fill(
            words.limit_q_choices,
            &[("agent", builder_title), ("until", &until_said), ("choices", &super::folder::choices(words, all))],
        );
        let changed = self.works.update(&work.id, |work| {
            let mut question = Question::new(text.clone(), now_ms() + ASK_FOR_MS, Kind::Wait);
            question.offers = offers.clone();
            work.question = Some(question);
        });
        if let Some(work) = changed {
            self.told(&work, "asks");
        }
    }

    /// What a failed build offers: the first other builder free now, in the automatic order. None in a home with the
    /// Workshop alone.
    pub(super) fn build_offer(&self, work: &Work) -> Option<Offer> {
        if work.kind != APP || work.executor != WORKSHOP {
            return None;
        }
        let setup = self.build_setup();
        let now = self.builders_now();
        let own = work.system.clone().unwrap_or_else(|| WORKSHOP_BUILDER.into());
        let other = now
            .list
            .iter()
            .filter(|builder| builder.id != own)
            .find(|builder| self.builder_free(&setup, &now, &builder.id))?;
        let title = self.builder_title(&other.id, &now, self.lang_of_work(work));
        Some(Offer { kind: "hand".into(), id: other.id.clone(), title })
    }

    /// The builders a build can be handed to: every other builder, by id and title.
    pub fn build_takers(&self, work: &Work) -> Vec<super::handoff::TakerItem> {
        let own = work.system.clone().unwrap_or_else(|| WORKSHOP_BUILDER.into());
        let now = self.builders_now();
        let lang = self.lang_of_work(work);
        now.list
            .iter()
            .filter(|builder| builder.id != own)
            .map(|builder| super::handoff::TakerItem {
                id: builder.id.clone(),
                title: self.builder_title(&builder.id, &now, lang),
            })
            .collect()
    }

    /// A build handed to another builder (by voice, from its page, as a limit's answer): a queued one is bound to it;
    /// a going one stops where it is and goes on there, the same work and the same draft. The words said.
    pub(super) async fn hand_build(&self, origin: Origin, work: &Work, to: Option<&str>) -> Result<String, Refusal> {
        let pack = pack::of(self.lang_of_origin(&origin));
        let words = &pack.work.build;
        if let Some(refused) = self.agent_refused(&origin, AgentReach::NoFolder, pack.work.system.agent_admin_only) {
            return Err(Refusal::Said(refused));
        }
        let to = to.ok_or_else(|| Refusal::Said(pack.work.handoff.nothing.to_string()))?;
        let builder = self
            .builder_named(to, &origin.device)
            .ok_or_else(|| Refusal::Said(fill(words.no_builder, &[("name", to)])))?;
        let now = self.builders_now();
        let title = self.builder_title(&builder, &now, self.lang_of_origin(&origin));
        let from = work.system.clone().unwrap_or_else(|| WORKSHOP_BUILDER.into());
        if from == builder {
            return Err(Refusal::Said(fill(words.same, &[("builder", &title), ("title", &work.title)])));
        }
        // A build that ended without its thing (failed, not finished, stopped) is begun again by the other builder.
        let ended = matches!(
            work.state,
            WorkState::Failed | WorkState::Unfinished | WorkState::Stopped | WorkState::Interrupted
        );
        if !work.going() && !work.state.queued() && !ended {
            return Err(Refusal::Said(pack.work.handoff.nothing.to_string()));
        }
        let setup = self.build_setup();
        if work.state.queued() {
            let work = self.bind_build(work, Some(&builder));
            self.handed_build(&origin, &work, &from, &builder);
            self.run_queue();
        } else {
            let executor =
                self.executor(&work.executor).ok_or_else(|| Refusal::Failed("its executor is gone".into()))?;
            if !ended {
                executor.pass(work).await.map_err(Refusal::Failed)?;
            }
            let free = self.builder_free(&setup, &now, &builder);
            let work = self.bind_build(work, Some(&builder));
            let work = match ended {
                true => self
                    .works
                    .update(&work.id, |work| {
                        work.state = WorkState::Working;
                        work.ended_at = None;
                        work.result = None;
                    })
                    .unwrap_or(work),
                false => work,
            };
            self.handed_build(&origin, &work, &from, &builder);
            if free {
                // Not `launch`: the work goes on, no second start of it.
                if let Err(why) = executor.start(&work) {
                    let failed = self.works.update(&work.id, |work| work.state = WorkState::Failed);
                    if let Some(failed) = failed {
                        self.told(&failed, "failed");
                    }
                    return Err(Refusal::Failed(why));
                }
                if let Some(work) = self.works.update(&work.id, |work| work.question = None) {
                    self.told(&work, "working");
                }
            } else {
                self.enqueue(&work, None);
            }
        }
        Ok(fill(words.handed, &[("builder", &title), ("title", &work.title)]))
    }

    /// A build's hand-over in the log: a `handoff` of the same work, way `bench`, and its `route`.
    fn handed_build(&self, origin: &Origin, work: &Work, from: &str, to: &str) {
        self.route_build(work, to, BuildWhy::Named, work.state.queued());
        let Some(db) = self.works.db() else { return };
        let who = origin.who.as_deref().map(course::person).unwrap_or_else(|| course::HOUSEHOLD.to_string());
        let course = work.course.clone().unwrap_or_else(|| course::NONE.to_string());
        let event = Event::new(course, kinds::HANDOFF, who, How::Seen)
            .work(work.id.clone())
            .system(from.to_string())
            .text(work.title.clone())
            .data(json!({ "to_work": work.id, "to_system": to, "from_system": from, "way": "bench", "bytes": 0 }));
        db.course().write(event);
        tracing::info!(target: "talk", "work {}: the build goes from {from} to {to}", work.id);
    }

    /// «Кто строит» and the builders as the panel shows them; a builder gone is let go first.
    pub fn builders_view(&self) -> BuildersView {
        self.reconcile_builders();
        let setup = self.build_setup();
        let now = self.builders_now();
        let builders = now
            .list
            .iter()
            .map(|builder| {
                let workshop = builder.id == WORKSHOP_BUILDER;
                let mode = match setup.build_modes.get(&builder.id) {
                    _ if workshop => "all",
                    Some(BuildMode::All) => "all",
                    Some(BuildMode::Big) => "big",
                    None => "named",
                };
                BuilderView {
                    id: builder.id.clone(),
                    title: builder.title.clone(),
                    kind: builder.kind,
                    mode,
                    places: self.builder_places(&setup, &builder.id),
                    going: self.works.builds_going(&builder.id),
                    ready: builder.ready,
                    why: builder.why.clone(),
                    fixed: workshop,
                }
            })
            .collect();
        BuildersView { builds: setup.builds.clone(), gone: setup.builds_gone.clone(), loaded: now.loaded, builders }
    }

    /// «Кто строит»: a builder of the list, or none for «Автоматически». The line of a builder gone is cleared.
    pub fn set_builds(&self, builds: Option<&str>, actor: Option<crate::core::events::Actor>) -> Result<(), NotSet> {
        let builds = builds.map(str::trim).filter(|id| !id.is_empty());
        if let Some(id) = builds {
            if self.builders_now().get(id).is_none() {
                return Err(NotSet::Unknown);
            }
        }
        let mut setup = self.build_setup();
        setup.builds = builds.map(str::to_string);
        setup.builds_gone = None;
        self.keep_setup(&setup, actor).map_err(NotSet::Failed)?;
        self.run_queue();
        Ok(())
    }

    /// «Что поручать …?» and «Сколько строек сразу» of a builder other than the Workshop.
    pub fn set_builder(
        &self,
        id: &str,
        mode: Option<&str>,
        places: Option<u64>,
        actor: Option<crate::core::events::Actor>,
    ) -> Result<(), NotSet> {
        if id == WORKSHOP_BUILDER {
            return Err(NotSet::Bad(crate::tr!("У Мастерской это не меняется.")));
        }
        if self.builders_now().get(id).is_none() {
            return Err(NotSet::Unknown);
        }
        let mode = match mode {
            None => None,
            Some("all") => Some(Some(BuildMode::All)),
            Some("big") => Some(Some(BuildMode::Big)),
            Some("named") => Some(None),
            Some(_) => return Err(NotSet::Bad(crate::tr!("Что поручать: all, big или named."))),
        };
        let places = match places {
            None => None,
            Some(places) if (1..=u64::from(PLACES_MOST)).contains(&places) => Some(places as u8),
            Some(_) => return Err(NotSet::Bad(crate::tr!("Строек сразу: от 1 до 4."))),
        };
        let mut setup = self.build_setup();
        match mode {
            Some(Some(mode)) => {
                setup.build_modes.insert(id.to_string(), mode);
            }
            Some(None) => {
                setup.build_modes.remove(id);
            }
            None => {}
        }
        match places {
            Some(1) => {
                setup.build_places.remove(id);
            }
            Some(places) => {
                setup.build_places.insert(id.to_string(), places);
            }
            None => {}
        }
        self.keep_setup(&setup, actor).map_err(NotSet::Failed)?;
        self.run_queue();
        Ok(())
    }

    /// The agent builder's id when this system is the own agent's link: `agent`.
    pub fn builder_of_system(&self, system: &str) -> Option<String> {
        let now = self.builders_now();
        if now.get(system).is_some() {
            return Some(system.to_string());
        }
        now.list
            .iter()
            .find(|builder| builder.id == AGENT_BUILDER && builder.names.iter().any(|name| name == system))
            .map(|builder| builder.id.clone())
    }
}

/// A work's title in a sentence.
fn in_sentence_of(work: &Work) -> String {
    super::work_tools::in_sentence(&work.title)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::core::events::EventBus;
    use crate::core::identity::Role;
    use crate::settings::SettingsService;
    use crate::talk::executor::fake::Shelf;
    use crate::talk::executor::Report;
    use crate::talk::origin::Activator;
    use crate::talk::works::Face;

    fn builder(id: &str, title: &str, ready: bool) -> BuilderNow {
        BuilderNow {
            id: id.into(),
            title: title.into(),
            names: vec![id.into()],
            kind: BuilderKind::Harness,
            ready,
            why: None,
        }
    }

    /// A home with Codex and the Workshop, its settings in memory.
    fn home() -> (Arc<TalkLayer>, Arc<Shelf>, Arc<crate::storage::Db>) {
        let db = Arc::new(crate::storage::Db::memory());
        let layer = TalkLayer::new(Some(db.clone()), EventBus::new());
        layer.keep_words_in(Arc::new(SettingsService::new(db.clone(), EventBus::new())));
        let shelf = Shelf::with(&[]);
        *shelf.builders.lock().unwrap() =
            Some(BuildersNow { loaded: true, list: vec![builder("codex", "Codex", true)] });
        layer.add_executor(shelf.clone());
        (layer, shelf, db)
    }

    fn admin() -> Origin {
        Origin { role: Some(Role::Admin), ..Origin::computer(Activator::Text) }
    }

    fn start(layer: &TalkLayer, title: &str, builder: Option<&str>) -> (Work, String) {
        layer.start_built(admin(), &format!("сделай {title}"), Some(Face::Widget), Some(title), true, builder).unwrap()
    }

    fn system_of(layer: &TalkLayer, work: &Work) -> Option<String> {
        layer.works().get(&work.id).and_then(|work| work.system)
    }

    /// Check 4 of the plan's stage 5: Codex with «Все приложения» and one place, the Workshop with two. Three builds go
    /// to Codex, the Workshop, the Workshop; the fourth waits and goes to whoever frees first.
    #[tokio::test]
    async fn builds_fill_codex_then_the_workshop_and_the_fourth_waits_for_a_place() {
        let (layer, _shelf, _db) = home();
        layer.set_builder("codex", Some("all"), Some(1), None).unwrap();
        let first = start(&layer, "Курс", None).0;
        let second = start(&layer, "Погода", None).0;
        let (third, said) = start(&layer, "Часы", None);
        assert!(said.starts_with("«Часы»: строит Мастерская."), "{said}");
        let (fourth, said) = start(&layer, "Выручка", None);
        assert_eq!(system_of(&layer, &first).as_deref(), Some("codex"));
        assert_eq!(system_of(&layer, &second).as_deref(), Some("workshop"));
        assert_eq!(system_of(&layer, &third).as_deref(), Some("workshop"));
        assert_eq!(layer.works().get(&fourth.id).unwrap().state, WorkState::Queued, "{said}");
        assert_eq!(system_of(&layer, &fourth), None, "it waits as automatic");
        // Codex frees first: the fourth goes there.
        let target = layer.works().get(&first.id).unwrap().target.unwrap();
        layer.heard(WORKSHOP, Report::Ended { target, state: WorkState::Ready, line: None, title: None });
        let fourth = layer.works().get(&fourth.id).unwrap();
        assert_eq!((fourth.state, fourth.system.as_deref()), (WorkState::Working, Some("codex")));
    }

    /// Check 5: «пусть Codex сделает курс» waits for Codex while the Workshop is free; a limit asks, and the build stays.
    #[tokio::test]
    async fn a_named_builder_is_waited_for_and_a_limit_asks_without_moving_the_build() {
        let (layer, _shelf, _db) = home();
        let busy = start(&layer, "Погода", Some("codex")).0;
        assert_eq!(system_of(&layer, &busy).as_deref(), Some("codex"));
        let (waiting, said) = start(&layer, "Курс", layer.builder_named("Codex", COMPUTER_DEVICE).as_deref());
        assert_eq!(layer.works().get(&waiting.id).unwrap().state, WorkState::Queued);
        assert_eq!(system_of(&layer, &waiting).as_deref(), Some("codex"));
        assert!(said.contains("Codex") && said.contains("«Погода»"), "{said}");
        assert_eq!(layer.works().builds_going(WORKSHOP_BUILDER), 0, "the Workshop stays free");
        let draft = layer.works().get(&busy.id).unwrap().target.unwrap();
        layer.build_waits(&draft, None, "Codex");
        let work = layer.works().get(&busy.id).unwrap();
        let question = work.question.expect("the limit's question");
        assert_eq!(question.kind, Some(Kind::Wait));
        assert_eq!(question.offers.first().map(|offer| offer.id.as_str()), Some("workshop"));
        assert_eq!((work.state, work.system.as_deref()), (WorkState::Working, Some("codex")), "it did not move");
    }

    /// Check 6: a picked builder takes every build with no name; «Мастерская» named goes there at once; a removed pick
    /// is let go, said once, and the route events say why.
    #[tokio::test]
    async fn the_pick_takes_builds_a_name_goes_over_it_and_a_removed_pick_is_said_once() {
        let (layer, shelf, db) = home();
        layer.set_builds(Some("codex"), None).unwrap();
        let picked = start(&layer, "Курс", None).0;
        assert_eq!(system_of(&layer, &picked).as_deref(), Some("codex"));
        let named = layer.builder_named("Мастерской", COMPUTER_DEVICE);
        assert_eq!(named.as_deref(), Some("workshop"));
        let own = start(&layer, "Погода", named.as_deref()).0;
        assert_eq!(system_of(&layer, &own).as_deref(), Some("workshop"));
        // Codex's card goes away.
        *shelf.builders.lock().unwrap() = Some(BuildersNow { loaded: true, list: Vec::new() });
        let view = layer.builders_view();
        assert_eq!(view.builds, None);
        assert_eq!(view.gone.as_ref().map(|gone| gone.id.as_str()), Some("codex"));
        assert_eq!(view.gone.as_ref().map(|gone| gone.title.as_str()), Some("Codex"), "its title from the log");
        let (_, said) = start(&layer, "Часы", None);
        assert!(said.starts_with("Codex отключён. Теперь строит автоматически."), "{said}");
        assert_eq!(layer.builders_view().gone, None, "said once");
        crate::course::flush(&db);
        let filter = crate::course::Filter { kinds: vec![kinds::ROUTE.into()], limit: 10, ..Default::default() };
        let whys: Vec<String> = crate::course::read(&db, &filter)
            .unwrap()
            .into_iter()
            .filter_map(|stored| stored.event.field("why").map(str::to_string))
            .collect();
        assert!(whys.contains(&"setting".to_string()) && whys.contains(&"named".to_string()), "{whys:?}");
    }

    /// A going build handed to another builder: passed, bound there, the same work goes on; a member is refused.
    #[tokio::test]
    async fn a_going_build_is_handed_on_as_the_same_work() {
        let (layer, shelf, db) = home();
        let work = start(&layer, "Курс", None).0;
        assert_eq!(system_of(&layer, &work).as_deref(), Some("workshop"));
        let member = Origin { role: Some(Role::Member), household: false, ..Origin::computer(Activator::Text) };
        assert!(layer.hand(member, &work.id, Some("Codex"), false).await.is_err());
        let said = layer.hand(admin(), &work.id, Some("Codex"), false).await.unwrap();
        assert_eq!(said, "«Курс» теперь строит Codex.");
        assert_eq!(*shelf.passed.lock().unwrap(), vec![work.id.clone()]);
        let handed = layer.works().get(&work.id).unwrap();
        assert_eq!((handed.state, handed.system.as_deref()), (WorkState::Working, Some("codex")));
        let same = layer.hand(admin(), &work.id, Some("codex"), false).await.unwrap_err();
        assert_eq!(same, Refusal::Said("«Курс» и так строит Codex.".into()));
        assert_eq!(layer.takers_of(&handed).iter().map(|taker| taker.id.as_str()).collect::<Vec<_>>(), ["workshop"]);
        crate::course::flush(&db);
        let filter = crate::course::Filter { kinds: vec![kinds::HANDOFF.into()], limit: 5, ..Default::default() };
        let way = crate::course::read(&db, &filter)
            .unwrap()
            .pop()
            .and_then(|stored| stored.event.field("way").map(str::to_string));
        assert_eq!(way.as_deref(), Some("bench"));
    }

    /// Check 8, the layer's side: a build the full mode put on the desk at once ends done with one line and asks
    /// nothing. A failed build offers another builder, and «да» begins it there as the same work.
    #[tokio::test]
    async fn an_update_put_at_once_asks_nothing_and_a_failed_build_offers_another_builder() {
        let (layer, _shelf, _db) = home();
        let work = start(&layer, "Курс", None).0;
        let target = layer.works().get(&work.id).unwrap().target.unwrap();
        layer
            .heard(WORKSHOP, Report::Ended { target: target.clone(), state: WorkState::Done, line: None, title: None });
        let done = layer.works().get(&work.id).unwrap();
        assert_eq!(done.state, WorkState::Done);
        assert_eq!(done.result.map(|result| result.line).as_deref(), Some("«Курс»: новая версия уже на столе."));
        assert_eq!(done.question, None, "nothing asked");
        layer.heard(WORKSHOP, Report::Decided { target, end: crate::talk::works::End::Desk });
        assert_eq!(layer.works().get(&work.id).unwrap().state, WorkState::Done);

        let work = start(&layer, "Погода", None).0;
        let target = layer.works().get(&work.id).unwrap().target.unwrap();
        let line = Some("Мастерская не начала: нет модели".to_string());
        layer.heard(WORKSHOP, Report::Ended { target, state: WorkState::Failed, line, title: None });
        let mut question = None;
        for _ in 0..50 {
            question = layer.works().get(&work.id).and_then(|work| work.question);
            if question.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let question = question.expect("the hand-over is offered");
        assert_eq!(question.kind, Some(Kind::Hand));
        assert!(question.text.contains("нет модели") && question.text.contains("Codex"), "{}", question.text);
        let said = layer.hand(admin(), &work.id, Some("codex"), false).await.unwrap();
        assert_eq!(said, "«Погода» теперь строит Codex.");
        let handed = layer.works().get(&work.id).unwrap();
        assert_eq!((handed.state, handed.system.as_deref()), (WorkState::Working, Some("codex")));
    }

    const COMPUTER_DEVICE: &str = crate::talk::origin::COMPUTER;
}
