//! Who builds at the Workshop's bench (docs/plans/widgets-apps.md, §10): the Workshop's own agent, «Агент», and the
//! harnesses and systems that take a build. A source of builders the gateway puts together elsewhere (the computer's
//! harness runs, crates/duowave-pc/src/works/bench.rs) stands behind `BenchSource`.
//!
//! `Builders` puts the list together in the automatic order: «Агент» first, then the harnesses (`claude-code` first,
//! the rest by title), then the systems by title. The Workshop itself is the talk layer's, added last there. A builder
//! that could not start is not ready for 10 minutes, with its reason; one its plan's limit holds is not ready until
//! the limit passes or its run ends.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::router::who::{BuilderKind, BuilderNow, BuildersNow, AGENT_BUILDER};
use crate::talk::system::{SystemListener, WorkSystem, DUOWAVE};
use crate::talk::systems::Systems;

/// Builders that live outside this crate: each a work system that can `build`, and their events.
pub trait BenchSource: Send + Sync {
    /// The builders now.
    fn builders(&self) -> Vec<Arc<dyn WorkSystem>>;
    /// Where their events go; once.
    fn listen(&self, listener: SystemListener);
}

/// How long a builder that could not start is not ready.
pub const FAILED_FOR: Duration = Duration::from_secs(10 * 60);
/// How long a limit with no time said holds a builder, unless its run ends before.
const LIMIT_FOR: Duration = Duration::from_secs(6 * 60 * 60);
/// The plug of an agent link: the own one is «Агент».
const AGENT_PLUG: &str = "agent-link";
/// The harness every Mac has first.
const CLAUDE_CODE: &str = "claude-code";

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Why a builder is not ready, and until when.
struct Mark {
    until: Instant,
    why: String,
    /// A plan's limit, which the run's end lets go; else a failed start.
    limit: bool,
}

/// The builders outside the Workshop: the registry's systems that build, and the bench's harnesses.
#[derive(Default)]
pub struct Builders {
    systems: OnceLock<Arc<Systems>>,
    bench: OnceLock<Arc<dyn BenchSource>>,
    marks: Mutex<HashMap<String, Mark>>,
}

/// One builder as the list has it: what it is, and the system behind it.
#[derive(Clone)]
pub struct Builder {
    pub id: String,
    pub kind: BuilderKind,
    pub system: Arc<dyn WorkSystem>,
}

impl Builders {
    pub fn set_systems(&self, systems: Arc<Systems>) {
        let _ = self.systems.set(systems);
    }

    pub fn set_bench(&self, bench: Arc<dyn BenchSource>) {
        let _ = self.bench.set(bench);
    }

    pub fn bench(&self) -> Option<&Arc<dyn BenchSource>> {
        self.bench.get()
    }

    /// Every builder outside the Workshop, in the automatic order.
    pub fn list(&self) -> Vec<Builder> {
        let mut found = Vec::new();
        if let Some(systems) = self.systems.get() {
            for system in systems.all() {
                let id = system.id();
                if id == DUOWAVE || id.contains('@') || !system.can().build || !system.can().start {
                    continue;
                }
                let own = system.about().plug == AGENT_PLUG;
                let (id, kind) =
                    if own { (AGENT_BUILDER.to_string(), BuilderKind::Agent) } else { (id, BuilderKind::System) };
                if !found.iter().any(|known: &Builder| known.id == id) {
                    found.push(Builder { id, kind, system });
                }
            }
        }
        if let Some(bench) = self.bench.get() {
            for system in bench.builders() {
                let id = system.id();
                if !found.iter().any(|known| known.id == id) {
                    found.push(Builder { id, kind: BuilderKind::Harness, system });
                }
            }
        }
        let titles: HashMap<String, String> =
            found.iter().map(|builder| (builder.id.clone(), builder.system.about().title)).collect();
        found.sort_by_key(|builder| order_key(&builder.id, builder.kind, &titles[&builder.id]));
        found
    }

    /// A builder by its id.
    pub fn get(&self, id: &str) -> Option<Builder> {
        self.list().into_iter().find(|builder| builder.id == id)
    }

    /// The list as the talk layer counts it: ready when the program is there and nothing holds it.
    pub fn now(&self) -> BuildersNow {
        let mut marks = locked(&self.marks);
        marks.retain(|_, mark| mark.until > Instant::now());
        let list = self
            .list()
            .into_iter()
            .map(|builder| {
                let about = builder.system.about();
                let mut names = about.names.clone();
                // «Агент» is said by its registry id too: a project whose system is the agent builds there.
                if builder.id != about.id {
                    names.push(about.id.clone());
                }
                let (ready, why) = match marks.get(&builder.id) {
                    Some(mark) => (false, Some(mark.why.clone())),
                    None if !builder.system.present() => (false, Some(crate::tr!("сейчас недоступен"))),
                    None => (true, None),
                };
                BuilderNow { id: builder.id, title: about.title, names, kind: builder.kind, ready, why }
            })
            .collect();
        BuildersNow { loaded: self.systems.get().is_some(), list }
    }

    /// A start that failed: the builder is not ready for a while, with why.
    pub fn failed_start(&self, id: &str, why: &str) {
        locked(&self.marks)
            .insert(id.to_string(), Mark { until: Instant::now() + FAILED_FOR, why: why.to_string(), limit: false });
    }

    /// A plan's limit holds the builder: until `until` (ms since the epoch), else until its run ends.
    pub fn limited(&self, id: &str, until: Option<u64>) {
        let left = until
            .map(|until| Duration::from_millis(until.saturating_sub(crate::utils::time::now_ms())))
            .unwrap_or(LIMIT_FOR);
        let why = crate::tr!("упёрся в лимит своего плана");
        locked(&self.marks).insert(id.to_string(), Mark { until: Instant::now() + left, why, limit: true });
    }

    /// Its run ended: a limit no longer holds it.
    pub fn freed(&self, id: &str) {
        let mut marks = locked(&self.marks);
        if marks.get(id).is_some_and(|mark| mark.limit) {
            marks.remove(id);
        }
    }
}

/// Where a builder stands in the automatic order: «Агент», the harnesses (`claude-code` first), the systems, each
/// group by title.
fn order_key(id: &str, kind: BuilderKind, title: &str) -> (u8, u8, String) {
    let group = match kind {
        BuilderKind::Agent => 0,
        BuilderKind::Harness => 1,
        BuilderKind::System => 2,
        BuilderKind::Workshop => 3,
    };
    (group, u8::from(id != CLAUDE_CODE), title.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::system::{About, Can, SystemReady};

    struct Fake {
        id: &'static str,
        title: &'static str,
        plug: &'static str,
        build: bool,
        present: bool,
    }

    #[async_trait::async_trait]
    impl WorkSystem for Fake {
        fn id(&self) -> String {
            self.id.into()
        }
        fn about(&self) -> About {
            About { id: self.id.into(), title: self.title.into(), plug: self.plug.into(), ..About::default() }
        }
        async fn ready(&self) -> SystemReady {
            SystemReady::yes()
        }
        fn present(&self) -> bool {
            self.present
        }
        fn can(&self) -> Can {
            Can { start: true, build: self.build, ..Can::default() }
        }
    }

    struct Bench(Vec<Arc<dyn WorkSystem>>);

    impl BenchSource for Bench {
        fn builders(&self) -> Vec<Arc<dyn WorkSystem>> {
            self.0.clone()
        }
        fn listen(&self, _listener: SystemListener) {}
    }

    fn fake(id: &'static str, title: &'static str, plug: &'static str, build: bool) -> Arc<dyn WorkSystem> {
        Arc::new(Fake { id, title, plug, build, present: true })
    }

    #[test]
    fn the_agent_then_harnesses_then_systems_and_a_failed_start_waits() {
        let builders = Builders::default();
        assert!(!builders.now().loaded, "no sources yet");
        let systems = Systems::new();
        systems.add(fake("bb", "bb", "command", true));
        systems.add(fake("t3", "T3 Code", "command", false));
        systems.add(fake("agent-k1", "Агент", AGENT_PLUG, true));
        systems.add(fake("agent-k2", "Чужой агент", AGENT_PLUG, false));
        systems.add(fake("codex@mac", "Codex", "command", true));
        systems.add(fake("alpha", "Alpha", "command", true));
        builders.set_systems(systems);
        builders.set_bench(Arc::new(Bench(vec![
            fake("gemini", "Gemini", "bench", true),
            fake("claude-code", "Claude Code", "bench", true),
            fake("codex", "Codex", "bench", true),
        ])));
        let now = builders.now();
        assert!(now.loaded);
        let ids: Vec<&str> = now.list.iter().map(|builder| builder.id.as_str()).collect();
        assert_eq!(ids, ["agent", "claude-code", "codex", "gemini", "alpha", "bb"]);
        let agent = now.get("agent").unwrap();
        assert_eq!((agent.kind, agent.names.clone()), (BuilderKind::Agent, vec!["agent-k1".to_string()]));
        assert_eq!(now.get("codex").unwrap().kind, BuilderKind::Harness);
        assert_eq!(now.get("bb").unwrap().kind, BuilderKind::System);

        builders.failed_start("codex", "нет ключа");
        let codex = builders.now().get("codex").cloned().unwrap();
        assert_eq!((codex.ready, codex.why.as_deref()), (false, Some("нет ключа")));
        // A run's end frees a limit, not a failed start.
        builders.freed("codex");
        assert!(!builders.now().get("codex").unwrap().ready);
        builders.limited("bb", None);
        assert!(!builders.now().get("bb").unwrap().ready);
        builders.freed("bb");
        assert!(builders.now().get("bb").unwrap().ready);
    }
}
