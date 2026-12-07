//! The kinds of events, one list (docs/architecture/course.md): what each means and which fields it fills. A new kind
//! is one line here, with its meaning, and the part that writes it adds its line to the register «Who writes what».
//! The writer refuses nothing, but a debug build stops at a kind that is not here.

macro_rules! kinds {
    ($($(#[$meta:meta])* $name:ident = $kind:literal => $line:literal;)+) => {
        $($(#[$meta])* pub const $name: &str = $kind;)+

        /// Every kind with its one line.
        pub const KINDS: &[(&str, &str)] = &[$(($kind, $line),)+];
    };
}

kinds! {
    PHRASE = "phrase" => "A person's phrase or message came in at a door of the hub (station, panel, Telegram, API). \
        how=said, who=person-…, text: the phrase, data: channel, station, request; ref requests:<id>.";
    ANSWER = "answer" => "The hub's answer to a phrase. how=seen, who=duowave, text: the answer's start, data: request.";
    REQUEST_END = "request.end" => "A request ended. how=seen, data: status, ms, kind; ref requests:<id>.";
    ROUTE = "route" => "«Распределитель» chose who takes a task (the hands, Thinking, an agent, a work system), or \
        a build got its builder. how=guessed, or seen for a name or a rule's choice; data: executor, why; a build \
        also system and text (the builder and its title), data waits, big, kind=build.";
    SENSE = "sense" => "«Чутьё» judged a phrase or a message. how=guessed, data: question, verdict, model, ms.";
    MODEL = "model" => "A model call ended. how=told (the provider's numbers), data: seat, provider, model, place, \
        tokens in and out, ms, outcome; work when it served a work; ref deals:<id>.";
    INBOX_IN = "inbox.in" => "An event came into the inbox (a timer, an outside message, a work's result). \
        how=seen, data: key, source, kind.";
    INBOX_TAKEN = "inbox.taken" => "The inbox worker took an event for a turn. how=seen, data: key, executor, tries.";
    OUTBOX_SENT = "outbox.sent" => "The outbox delivered what the home said first. how=seen, data: key, channel.";
    OUTBOX_HELD = "outbox.held" => "The outbox held a message back (quiet hours, a limit, «Чутьё»'s judge). \
        how=seen, data: key, reason.";
    WORK_START = "work.start" => "A work began. how=said (a person's task) or seen, work, system, folder, \
        text: the title, data: from_work, outside.";
    WORK_STATE = "work.state" => "A work's state changed. how=seen or told, work, data: from, to.";
    WORK_QUESTION = "work.question" => "A work asked a person (a limit, a budget, a permission, a choice). \
        how=told, work, text: the question, data: kind.";
    WORK_ANSWER = "work.answer" => "A person answered a work's question or added words to it. how=said, work, \
        text: the words.";
    WORK_END = "work.end" => "A work ended. how=told, work, data: outcome (done, failed, unfinished, stopped, \
        handed), text: the result's start.";
    HANDOFF = "handoff" => "A work was handed to another system or resumed. how=seen, work: the one left, \
        data: to_work, to_system, way (resume, brief, bench), bytes.";
    STEP_BEGIN = "step.begin" => "A run of a work began. how=seen, work, system, data: run, model.";
    STEP_SAYS = "step.says" => "A run said something (a line of text). how=told, work, text.";
    STEP_THINKS = "step.thinks" => "A run's retelling of its thinking. how=told, work, text.";
    STEP_TOOL = "step.tool" => "A run used a tool. how=seen, work, data: tool, path, command, ok; ref steps:….";
    STEP_DENIED = "step.denied" => "A tool call was refused (a permission, a watch rule). how=seen, work, \
        data: tool, why.";
    STEP_RETRY = "step.retry" => "A run retried after an error. how=seen, work, data: why, attempt.";
    STEP_LIMIT = "step.limit" => "A run hit a limit (turns, time, tokens, the provider's). how=told, work, \
        data: limit.";
    STEP_ASKS = "step.asks" => "A run asked a question. how=told, work, text: the question.";
    STEP_CHORE = "step.chore" => "A run's housekeeping step (a commit, a copy, a check). how=seen, work, text.";
    STEP_END = "step.end" => "A run ended. how=seen, work, data: outcome, turns, ms.";
    BUS_CALL = "bus.call" => "An app called another through «Связи». how=seen, who=app-…, data: to, address, \
        outcome; never the letter; ref bus:<seq>.";
    MEMORY_CHANGE = "memory.change" => "A memory record was added, changed or closed. how=the record's own \
        (said, guessed, given), data: id, kind, action.";
    LESSON_PROPOSED = "lesson.proposed" => "A lesson of a folder was proposed (the night, a system). how=guessed, \
        folder, text: the lesson, data: id, kind.";
    LESSON_REVIEW = "lesson.review" => "A person approved or rejected a lesson. how=said, folder, data: id, review.";
    LESSON_USED = "lesson.used" => "Lessons of a folder went into a work's task or brief. how=seen, work, folder, \
        data: ids, where.";
    RULE = "rule" => "A watch rule matched an event. how=seen, work, text: the rule's title, data: rule, action, \
        event.";
    EXPORT_FAILED = "export.failed" => "The export could not send a batch. how=seen, who=duowave, data: status, \
        error, events.";
    KIT_MISSING = "kit.missing" => "A draft's card named a part the kit does not have (the Workshop's check), once \
        a draft and part. how=seen, who=duowave, work when a work builds it, text: the part and the app's title, \
        data: part, app (its title), draft (its id), card.";
    LOOK_PICKED = "look.picked" => "A person picked one of a draft's two looks in «Примерка». how=said, \
        who=person-…, work when a work built it, text: the pick and the app's title, data: app (its title), draft \
        (its id), pick (plain, dressy), use (work: made in a project's chat; home).";
    DESK_CHANGE = "desk.change" => "A desk changed: a widget added, landed, removed, moved, made full width or \
        normal again; an agent's card pinned or unpinned; the desk locked, unlocked, laid out again or put back. \
        how=said (by hand) or seen (landed), who=person-… or household, data: desk (gateway, helper or \
        project:<thread>), what, widget; agent for a pin.";
    CARD_UPDATED = "card.updated" => "An agent updated its card pinned to a desk (`card_update` on /mcp/home). \
        how=told, who=agent-…, data: card (its id), desk (its row); never the card.";
    APP_UPDATE = "app.update" => "An app was installed or got a new version. how=seen, who=person-… or duowave, \
        system: the builder, work when a build installed it, data: app, from (null for a first install), to, by \
        (person, builder, catalog, bundled).";
    APP_OFFER = "app.offer" => "The night offered to fix, restyle or remove a home-made app. how=guessed, \
        who=duowave, data: app, what (fix, look, remove), why, night.";
    LOG_DROPPED = "log.dropped" => "The writer's queue was full and dropped events (step events first). \
        how=seen, who=duowave, data: count.";
}

/// Whether `kind` is in the list.
pub fn known(kind: &str) -> bool {
    KINDS.iter().any(|(name, _)| *name == kind)
}

/// The kind's line.
pub fn line(kind: &str) -> Option<&'static str> {
    KINDS.iter().find(|(name, _)| *name == kind).map(|(_, line)| *line)
}

/// A step of a run: the writer drops these first when its queue is full, and the night thins them after a week.
pub fn is_step(kind: &str) -> bool {
    kind.starts_with("step.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_line_and_one_name() {
        let mut seen = std::collections::HashSet::new();
        for (kind, line) in KINDS {
            assert!(seen.insert(*kind), "{kind} twice");
            assert!(
                kind.chars().all(|c| c.is_ascii_lowercase() || c == '.' || c == '_'),
                "{kind}: lower case words with dots"
            );
            assert!(line.len() > 20 && line.ends_with('.'), "{kind}: one line saying what it means");
            assert!(line.contains("how="), "{kind}: the line says how it is known");
        }
        assert!(known(STEP_TOOL) && is_step(STEP_TOOL) && !is_step(WORK_START));
        assert_eq!(line("nothing"), None);
    }
}
