//! The kinds of events, one list (docs/architecture/course.md): what each means and which fields it fills. A new kind
//! is one line here, with its meaning, and the part that writes it adds its line to the register «Who writes what».
//! The writer refuses nothing, but a debug build stops at a kind that is not here.
//!
//! Each kind also says, once, whether it is a step of the story people read in «Шаги» (`Shown`) or the system's own
//! (`Hidden`): the story's reader (duowave-brain's courses.rs) leaves the hidden ones out, and the panel's check holds
//! that every shown kind has its people's name in each language (the hand check of 11.12, N40: «Шаги» showed `pick`
//! and `work.plan` as they are written).

/// Whether a kind is a step of the story people read in «Шаги».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Story {
    /// A step from the phrase to the result: the panel names it in the person's language.
    Shown,
    /// The system's own bookkeeping, or a step another one already tells: kept in the log, left out of the story.
    Hidden,
}

macro_rules! kinds {
    ($($(#[$meta:meta])* $name:ident = $kind:literal, $story:ident => $line:literal;)+) => {
        $($(#[$meta])* pub const $name: &str = $kind;)+

        /// Every kind with its one line.
        pub const KINDS: &[(&str, &str)] = &[$(($kind, $line),)+];

        /// Every kind with its place in the story.
        const STORIES: &[(&str, Story)] = &[$(($kind, Story::$story),)+];
    };
}

kinds! {
    PHRASE = "phrase", Shown => "A person's phrase or message came in at a door of the hub (station, panel, Telegram, API). \
        how=said, who=person-…, text: the phrase, data: device, kind, via, activator (word, button, answer, text, call: \
        what opened it; call — a phrase of a call in the panel), why (what opened the window, for an answer), thread, language; ref requests:<id>.";
    ANSWER = "answer", Shown => "The hub's answer to a phrase. how=seen, who=duowave, text: the answer's start, data: request.";
    REQUEST_END = "request.end", Shown => "A request ended. how=seen, data: status, ms, kind; ref requests:<id>.";
    ROUTE = "route", Shown => "«Распределитель» chose who takes a task (the hands, Thinking, an agent, a work system), or \
        a build got its builder. how=guessed, or seen for a name or a rule's choice; data: executor, why; a build \
        also system and text (the builder and its title), data waits, big, kind=build; a task that went past agents \
        away also system and text (the taker and who was away), data skipped, why=away, kind=agent. The hand-over \
        (docs/plans/agent-first.md, §3): system, text (the taker's title), data executor, why (first, named, \
        leader, continues), by (sense, face, named, background, tap: the person gave it by a tap, docs/plans/\
        task-threads.md, section 4), kind=agent; taken back: data why (handback, cancelled), kind=agent.";
    SENSE = "sense", Shown => "«Чутьё» judged a phrase or a message. how=guessed, text: the phrase, data: question, pick, \
        p, by, ms, acted, about, detail; for a phrase also device, lang and top (the option the numbers favour when no \
        pick stood).";
    MODEL = "model", Shown => "A model call ended. how=told (the provider's numbers), data: seat, provider, model, place, \
        tokens in and out, ms, outcome, use (talk or agent: what the call was for, as an account at DuoWave counts it); \
        work when it served a work; ref deals:<id>.";
    BUDGET_STATE = "budget.state", Hidden => "A budget of the home's account at DuoWave crossed a line, or the plan \
        changed (docs/plans/cloud-subscription.md, stage 1). how=told (the cloud hub's numbers), who=duowave, text: the \
        pocket and what happened, data: state (near, last, out, full, added: bought tokens came; plan: the plan \
        changed), pocket, uses, share (percent), resets, plan, plan_state.";
    BUDGET_CHOICE = "budget.choice", Hidden => "What was chosen when a budget of the home's account at DuoWave ended \
        (docs/plans/cloud-subscription.md, stage 3). how=said and who the person for an answer of theirs, how=seen and \
        who=duowave when the home went back by its own rule. text: the use and the choice, data: use, pocket, choice \
        (topup: the cabinet's page was opened; own: the person's own key takes the use; wait; back: the budget has \
        room again and the use returned to DuoWave), until, key (whose key pays, for own).";
    SPEECH_CHANGE = "speech.change", Hidden => "What hears or speaks for the home through the internet was changed \
        (docs/plans/audio-providers.md, stage 2). how=said and who the person, in the panel; how=seen and who=duowave \
        when a part became DuoWave's by itself. data: part (hearing, voice), from, to (a service's id; none: as the \
        .env has it), model, voice.";
    INBOX_IN = "inbox.in", Shown => "An event came into the inbox (a timer, an outside message, a work's result). \
        how=seen, data: key, source, kind.";
    INBOX_TAKEN = "inbox.taken", Shown => "The inbox worker took an event for a turn. how=seen, data: key, executor, tries.";
    OUTBOX_SENT = "outbox.sent", Shown => "The outbox delivered what the home said first. how=seen, data: key, channel.";
    OUTBOX_HELD = "outbox.held", Shown => "The outbox held a message back (quiet hours, a limit, «Чутьё»'s judge). \
        how=seen, data: key, reason.";
    WORK_START = "work.start", Shown => "A work began. how=said (a person's task) or seen, work, system, folder, \
        text: the title, data: from_work, outside.";
    WORK_WAITS = "work.waits", Shown => "A work given with a time to start («через минуту найди …») waits for it \
        (docs/plans/agent-first-decisions.md, stage 2). how=said, work, system, text: the time on the home's clock, \
        data: due_at (ms), from (face, phrase: where the time was read).";
    WORK_DUE = "work.due", Shown => "A waiting work's time came: it starts, or is let go when the gateway was off past it by \
        more than half an hour. how=seen, work, system, data: due_at, late_ms, started (true, false).";
    WORK_STATE = "work.state", Shown => "A work's state changed. how=seen or told, work, data: from, to (from with \
        `:stop` at its end: a pause the gateway made as it stopped, and it goes on by itself after the start; change waits, from with `:agent`: told to go on while its agent \
        was away, it goes on when the agent is there). A \
        person's pause and its end (docs/plans/projects-board.md, §6): how=said, who, to paused, or to the state it had (resumed). A \
        whole task's (docs/plans/task-threads.md, section 1), on its first work: how=said, who, to moved (thread: the \
        chat it went to) or deleted.";
    WORK_MADE = "work.made", Shown => "A work made or changed a thing: a draft at the bench (widget, game, theme, app), an \
        agent's skill written for the task (docs/plans/agent-first-decisions.md, stage 3), or a folder work's branch \
        fetched into the folder (kind branch, docs/plans/projects-board.md, §8). how=seen, work, system, text: the \
        thing's title, data: kind, id.";
    RESULT_CHANGE = "result.change", Hidden => "A result changed (docs/plans/task-threads.md, section 5): what a task made \
        or a person kept. how=said (a person's tap) or seen (the hub: a task's run, a file changed in its folder), \
        who=person-…, agent-… or household, work: the run its newest version is of, text: its title, data: result (its \
        id), kind (file, page, card, window, message, or a thing with a home of its own), version, what (kept, version, \
        restored: an old version made the newest, refreshed, renamed, removed, back: a removed one put back).";
    FILE_STEP = "file.step", Hidden => "A step of the files' history was written (docs/plans/file-marks.md, section 9): what \
        a run changed in its folder, or a change found in a file. how=seen, who=agent-… or household, work for a run, \
        data: what (run, hand, came, restored), files: how many, leftOut: changed too and not kept in it.";
    FILE_PUT = "file.put", Shown => "A person's press sent a changed file into their own folder, or beside it, or put back \
        the one before (docs/plans/file-marks.md, section 10). how=said, who=person-…, work: the run that changed it, \
        text: the first one's title, data: what (put, beside, returned), files: how many went in this press.";
    FILE_HEARD = "file.heard", Hidden => "What is said in a film or a recording was put into words by the home's hearing \
        (docs/plans/chat-attach.md, section 10), for an agent (`hear_file`) or for the chat's model (`look_at`). how=seen, \
        who=agent-… or person-…, work for a run's, data: kind (the file's extension), from, to (its seconds heard), lines: \
        how many, place (home, or cloud: the sound left the home). Never the words, nor the file's name.";
    MARKS_SENT = "marks.sent", Shown => "Marks on files or results went with a phrase (docs/plans/file-marks.md). how=said, \
        who=person-…, data: count, things: on how many, looks: how many on each kind (film, picture, page…), answers: how \
        many of them answer a question. Never the words.";
    MARKS_DONE = "marks.done", Hidden => "A run that got marks ended. how=told (its agent told of them by their numbers), \
        who=agent-…, work, data: of, done, asks: questions left to the person, left: not done.";
    WORK_PLAN = "work.plan", Shown => "The plan of a work was set or changed, whole (docs/plans/projects-board.md, §2). \
        how=seen (the harness's own, carried from the work before, or the hub's entry) or told (the agent's \
        task_plan), work, system, text: the entry that became current; data: from (native, tool, carried, hub), done, \
        total, entries (each cut to 80 characters, with its state).";
    PROJECT_CHANGE = "project.change", Shown => "A field of a project changed: the leader, a rule, the pause, the work \
        folder, the line under the title, shared or one's own (docs/plans/projects-board.md, §11). how=said (a \
        person) or told (an agent), who, data: thread, field, from, to.";
    WORK_PROJECT = "work.project", Shown => "A work was put into a new project by its agent: the task leaves files and \
        was in no project (docs/plans/agent-first.md, §11). how=told, who=agent-…, work, data: project, title.";
    WORK_FILES = "work.files", Hidden => "The files of a task that became a project went to the project's folder \
        (docs/plans/task-threads-fixes.md, item 72). how=seen, who=duowave, work: the task, data: project, from and to: \
        the folders' names, moved: how many things.";
    WORK_RULE = "work.rule", Shown => "A rule of a task's rule line was switched (docs/plans/projects-board.md, §5): \
        ask.send, ask.publish, aloud, or timer (the task's own timer on or off, §9). how=said, who, work, data: rule, \
        on.";
    WORK_QUESTION = "work.question", Shown => "A work asked a person (a limit, a budget, a permission, a choice). \
        how=told, work, text: the question, data: kind, and with a sheet before an action its wants, sum, yes and code \
        (the first 300 characters of a command); a gate of the plan (docs/plans/projects-board.md, §4) its entry and gate.";
    WORK_OUTCOME = "work.outcome", Shown => "How a sheet before an action ended (docs/plans/landing-chat-tasks.md §7): the \
        hub's first word, or the agent's tail. how=seen (the hub's word, who=duowave) or told (the tail, who=the \
        system), work, data: ask, word (allowed, done, failed, declined, none, opened, saved), error, or tail.";
    WORK_ANSWER = "work.answer", Shown => "A person answered a work's question or added words to it (any work, by the \
        layer's one way in since 20.12.2026: docs/plans/continuous-talk-b9-fixes.md, layer 3). how=said, work, \
        text: the words; an answer once per question, as the person gave it (the hand check of 11.12, N40): text the \
        option picked or their words, none for a yes or a no, data change answered, reply (yes, no, choice, words); \
        «Не сейчас» to a gate (docs/plans/projects-board.md, §4): data change later. A yes to a dangerous question \
        (docs/plans/dangerous-yes.md) carries danger (its kind), place (window, phone, phone_page, computer_voice, \
        speaker, outside), way (tap, voice, typed), of a voice's named act by (words, small, model), of a phone \
        unlocked.";
    WORK_ANSWER_REFUSED = "work.answer_refused", Shown => "A yes to a dangerous question that did not count: the \
        question still waits, and it is no answer (docs/plans/dangerous-yes.md). how=said, work (none for a paid run \
        asked in the talk), data: danger, place, way, why (setting, not_seen, noise, must_read, payment, nobody, other_voice, \
        not_named, not_unlocked, closed, always).";
    WORK_END = "work.end", Shown => "A work ended. how=told, work, data: outcome (done, failed, unfinished, stopped, \
        handed), end when a person ended it (handback: given back by «Ответить быстро», a quick answer, not a stop; \
        a thing's desk, fitting, parked, declined, removed), yours when a person added words on the way \
        (docs/plans/continuous-talk-b9.md, step 4: added, placed, done, skipped, open — the words and the «от вас» \
        entries of its plan), text: the result's start.";
    HANDOFF = "handoff", Shown => "A work was handed to another system or resumed. how=seen, work: the one left, \
        data: to_work, to_system, way (resume, brief, bench), bytes.";
    STEP_BEGIN = "step.begin", Shown => "A run of a work began. how=seen, work, system, data: run, model.";
    STEP_SAYS = "step.says", Shown => "A run said something (a line of text). how=told, work, text.";
    STEP_THINKS = "step.thinks", Shown => "A run's retelling of its thinking. how=told, work, text.";
    STEP_TOOL = "step.tool", Shown => "A run used a tool. how=seen, work, data: tool (read, edit, search, execute, \
        fetch, think, other), path, command, title (what it looked for, an address), name (its own name at an agent of \
        its own: web_search), ok; ref steps:….";
    STEP_DENIED = "step.denied", Shown => "A tool call was refused (a permission, a watch rule). how=seen, work, \
        data: tool, why.";
    STEP_RETRY = "step.retry", Shown => "A run retried after an error. how=seen, work, data: why, attempt.";
    STEP_LIMIT = "step.limit", Shown => "A run hit a limit (turns, time, tokens, the provider's). how=told, work, \
        data: limit.";
    STEP_ASKS = "step.asks", Shown => "A run asked a question. how=told, work, text: the question.";
    STEP_CHORE = "step.chore", Shown => "A run's housekeeping step (a commit, a copy, a check). how=seen, work, text.";
    STEP_END = "step.end", Shown => "A run ended. how=seen, work, data: outcome, turns, ms.";
    BUS_CALL = "bus.call", Shown => "An app called another through «Связи». how=seen, who=app-…, data: to, address, \
        outcome; never the letter; ref bus:<seq>.";
    MEMORY_CHANGE = "memory.change", Shown => "A memory record was added, changed or closed. how=the record's own \
        (said, guessed, given), data: id, kind, action.";
    LESSON_PROPOSED = "lesson.proposed", Shown => "A lesson of a folder was proposed (the night, a system). how=guessed, \
        folder, text: the lesson, data: id, kind.";
    LESSON_REVIEW = "lesson.review", Shown => "A person approved or rejected a lesson. how=said, folder, data: id, review.";
    LESSON_USED = "lesson.used", Shown => "Lessons of a folder went into a work's task or brief. how=seen, work, folder, \
        data: ids, where.";
    RULE = "rule", Shown => "A watch rule matched an event. how=seen, work, text: the rule's title, data: rule, action, \
        event.";
    EXPORT_FAILED = "export.failed", Hidden => "The export could not send a batch. how=seen, who=duowave, data: status, \
        error, events.";
    KIT_MISSING = "kit.missing", Shown => "A card named a part the kit does not have: a draft's (the Workshop's check, \
        once a draft and part), an agent's, Thinking's or a tool's server's (format 2, `_meta`). how=seen, \
        who=duowave, work when a work builds or shows it, text: the part and whose card, data: part, and app (its \
        title), draft (its id), card for a draft, or from (agent:<line>, thinking, server:<title>).";
    LOOK_MADE = "look.made", Shown => "A draft's card wore a look at the Workshop's check, or none (in the theme): what \
        the home's things look like, read by the next build so a new one is not their copy. how=seen, who=duowave, \
        work when a work builds it, text: the title and the look in words, data: draft, app (its title), card, look \
        (the card's `look`, null in the theme).";
    LOOK_PICKED = "look.picked", Shown => "A person picked one of a draft's two looks in «Примерка»; the panel no \
        longer offers the pick (docs/plans/desk-widgets.md, decision 8) and the old events stay. how=said, \
        who=person-…, work when a work built it, text: the pick and the app's title, data: app (its title), draft \
        (its id), pick (plain, dressy), use (work: made in a project's chat; home).";
    DESK_CHANGE = "desk.change", Shown => "A desk changed: a widget added, landed, removed, moved, resized (its size on \
        the grid changed by hand), made full width or normal again; an agent's card pinned or unpinned; the desk \
        locked, unlocked, laid out again, put back, or laid on the grid once from its old canvas (what grid, \
        docs/plans/desk-widgets.md). how=said (by hand) or seen (landed, laid on the grid), who=person-… or household, \
        data: desk (gateway, helper or project:<thread>), what, widget; size (small, wide, tall, large) for resized; \
        phone: true for a move in the phone's own order or a size of the phone's own; agent for a pin. A desk widget \
        put on the computer's screen or taken off it, moved under the windows or pinned in place there \
        (crates/duowave-apps/src/screen/floats.rs): desk screen, what (screen, off_screen, layer, lock), widget, via, \
        layer, locked, size (its desk size, its window's box); text: the widget's title.";
    CARD_UPDATED = "card.updated", Shown => "An agent updated its card pinned to a desk (`card_update` on /mcp/home). \
        how=told, who=agent-…, data: card (its id), desk (its row); never the card.";
    HOME_CALL = "home.call", Shown => "An agent called a tool of the home line (/mcp/home) outside a task. how=seen, \
        who=agent-…, data: tool, mark (read, change, outward), ok; why when it was refused. «Всегда можно» given or \
        taken back: data tool, always.";
    HOME_ASKED = "home.asked", Shown => "The home had a question about what an agent asked it for (docs/plans/\
        home-questions.md), and how it ended. how=guessed when «Чутьё» found the answer in what the person had said in \
        the task, said when the person answered it, seen when nobody did; who=person-…, household or duowave, text: the \
        question, data: tool, agent, by (words, person, nobody), answer.";
    AGENT_STATE = "agent.state", Hidden => "An agent of «Кто берёт задачи» became ready or away, or was put in or out of the \
        list (docs/plans/agent-first.md, §4). how=seen, who=duowave, data: agent, ready (true, false) and why; or \
        takes (true, false) when the person changed «Брать задачи».";
    AGENT_MACHINE = "agent.machine", Hidden => "The built-in agent's machine (docs/plans/own-agent/\
        agent-on-windows-linux.md): how=seen, who=duowave or person-… (a set-up step begun), text: why, when it did not \
        go, data: what (setup, setup.end, started, failed, removed), machine (vm, krun, wslc, container), box, and for \
        a start fences (namespace, landlock: what holds its worker on Linux), for a set-up step step (its id) and ok.";
    SENSE_CHECK = "sense.check", Hidden => "A small model was checked for «Чутьё»'s question `agent` (docs/plans/agent-first.md, \
        decision 14), or for `aim` and `act` (docs/plans/continuous-talk-b.md, Б5: data kind aim or act, agent_wrong \
        then its wrong stops); or the seat for `line` (layer 4 of docs/plans/continuous-talk-b9-fixes.md: data kind \
        line, by model, agent_wrong then its pieces of a result said as news). A decision model's check \
        (docs/plans/sense-decision-models.md, stage А4) has decides true, kind agent, screen or act, its bar, one \
        answer's time and how often each phrase was asked. how=seen, who=duowave, data: provider, model, lang, kind, \
        right, total, sure_wrong, agent_wrong, passed, ms.";
    SKILL_CHANGE = "skill.change", Shown => "A skill of the home changed: written, removed, put back, switched on or off \
        (docs/plans/agent-first.md, §8). how=said, who=agent-… or person, data: skill, what (saved, removed, restored, \
        on, off), origin.";
    CONNECTION_CHANGE = "connection.change", Shown => "A connection of the home changed: added, removed, signed in, its \
        «Свой ключ» given or taken away, the person's own address changed, its agent access switched, or its card's \
        newer version taken \
        (docs/plans/connections.md, «Events»). how=said (a person) or seen (a card's update), who=person-… or duowave, \
        data: connection, what (added, removed, signed_in, own_key, own_key_removed, address, agents, updated), card, \
        version, \
        source (built-in, catalog, extra, own, registry), registry (a find's name), way (self, ours, exchange, \
        own_key), agents; never a key or a token. What a set brought is in set.change.";
    SET_CHANGE = "set.change", Shown => "A set of skills changed: installed, updated, removed, switched off or on, \
        or it brought an app or a connection (docs/plans/connections.md, §4). how=said (a person) or seen (a catalog \
        update), who=person-… or duowave, data: set, version, what (installed, updated, removed, switched_on, \
        switched_off, brought), skills, source (catalog, or person with from, repo, path, commit, notTaken), brought \
        ({kind, id}), button (set, set_and_apps) and gone (what was removed with it).";
    CATALOG_REFUSED = "catalog.refused", Hidden => "A file of a packages feed the hub did not take, so the copy before \
        stayed (docs/plans/catalog-pages.md, «Events»). how=seen, who=duowave, data: feed, file (its address), why \
        (too_big, signature, hash, missing, format). Once a feed and reason a day.";
    APP_UPDATE = "app.update", Shown => "An app was installed or got a new version. how=seen, who=person-… or duowave, \
        system: the builder, work when a build installed it, data: app, from (null for a first install), to, by \
        (person, builder, catalog, bundled).";
    APP_TASK = "app.task", Shown => "A long task of an app began or ended (docs/plans/big-apps.md, point 2). how=told (the \
        app's own word), or seen when the hub closed it: the app fell, was silent too long or did not answer a cancel. \
        who=app-… or duowave, text: the task's title, at its end also how it ended, data: app, task, state (running, \
        done, failed, cancelled, interrupted), and ms at its end. Its course is the one of the call it began in.";
    APP_FILLED = "app.filled", Shown => "A person filled in what an app or a draft waits for (keys, fields) from the chat's \
        form. how=said, who=person-…, work when it is a work's thing, data: app, keys (the settings filled in, never \
        their values), waits (how many still wait).";
    APP_OFF_FOR = "app.off_for", Shown => "The hub switched an app off by itself, or it came back: an app that waited \
        for its setting, because a connection of its kind came up (docs/plans/connections.md, «Apps and connections of \
        one kind»); an app with a word of its own, because another word listens (docs/plans/app-windows.md, \
        «Characters»). how=seen (switched off, back with its character) or said (on again by a person), who=duowave or \
        person-…, data: app, what (off, kept, back), kind (the connection's, or word), by (the connection's title, or \
        the word that took its place).";
    APP_ACCOUNT = "app.account", Hidden => "An app that keeps each person's own signed one in to an account of a \
        service, or out of it (docs/plans/duogram-page.md, «Events»). how=told (the app's word), who=person-…, \
        household, or duowave when nobody asked, text: the app's title, data: app, what (in, out), key (ours, own: \
        whose key of the service), why (asked, gone: they left the home, whose: it was not known, ended: by the \
        service). Never a name or a number.";
    APP_AI = "app.ai", Hidden => "A model was let into what an app keeps of a person's, or closed off it. how=told, \
        who=person-…, household or duowave, text: the app's title, data: app, what (on, off), chats (how many; none — \
        all of them).";
    APP_SENT = "app.sent", Hidden => "An app sent something in a person's name. how=told, who=person-… or household, \
        text: the app's title, data: app, by (hand, voice, ai), length (characters). Never the words, nor to whom.";
    APP_OFFER = "app.offer", Shown => "The night offered to fix, restyle or remove a home-made app. how=guessed, \
        who=duowave, data: app, what (fix, look, remove), why, night.";
    LINE_DROPPED = "line.dropped", Shown => "A work's line for a station or the computer's door, not said in time (busy, no \
        callback, cut, waiting in the computer's queue), was not said late either (docs/plans/agent-first-decisions.md, \
        stage 1; layer 5 of docs/plans/continuous-talk-b9-fixes.md). how=seen, who=duowave, work, system, text: the \
        line, data: device, reason (old, newer_work, newer_line, changed, unsaid_again, busy), missed (why it was not \
        said in time).";
    WINDOW_TAKEN = "window.taken", Shown => "The open window took a phrase heard without the wake word or the button \
        (docs/plans/agent-first-decisions.md, stage 4). how=seen (a rule, a word, the brain's question) or guessed (the \
        reader with the device's picture), who=person-…, work: the work whose result was said last there, text: the \
        phrase, data: device, to (rules, close, brain, work, asked, face), act (the reader's), why (what opened the \
        window), voice (same, other, unsure, when voices are told apart).";
    WINDOW_DROPPED = "window.dropped", Shown => "The open window did not take a phrase: not said to the home, or nothing \
        could read it. how=guessed (the reader read noise) or seen, who=person-…, work: the work whose result was said \
        last there, text: the phrase, data: device, why (noise, unread, no_reader), after (what opened the window), voice.";
    PICK = "pick", Hidden => "Where a phrase's words went: a work named, a new task, or nowhere \
        (docs/plans/agent-first-decisions.md, stage 5). how=guessed (a model: «Чутьё», the face, the reader) or seen (a \
        rule), who=person-…, work: the work the words went to, or the one a new task began, text: the phrase, data: by \
        (sense, face, reader, rules, or tap with how=said: «Передать агенту», «Сделать задачей», «Поручить задачу» of \
        docs/plans/task-threads.md), to (new, a work's id, none), work (the work a new task began), p when a model \
        gave one, ids (the works the device's picture showed), why (cut, no_work, unknown_work, no_words, \
        nothing_open, continues; М1 and М2 of docs/plans/continuous-talk-b9-fixes.md: which — «какую?» asked by the \
        code with the act waiting, acted — the phrase's one act was taken by another decider, offer — a yes to the \
        face's offer run in code, mode_end — the act model ended the mode on, talk/modes.rs), device.";
    PICK_MOVED = "pick.moved", Shown => "A phrase's words went to another address soon after: the person corrected where they \
        went («нет, это к …») and the face or the reader sent them there (docs/plans/agent-first-decisions.md, stage \
        7). how=said, who=person-…, work: the work they went to now, text: the phrase first picked, data: device, from \
        and to (new or a work's id), began (the work the first pick's new task began), was (who picked first: sense, \
        rules, face, reader), by (who moved them: face, reader), said (the correction).";
    OFFER_OPEN = "offer.open", Shown => "The face offered to give a task to the home's agent and waits for a yes \
        (docs/plans/agent-first-decisions.md, stage 5). how=seen, who=duowave, text: the offer as said, data: device, \
        task, for_ms (how long a yes answers it), continues (the work it goes on with).";
    OFFER_ANSWERED = "offer.answered", Shown => "A bare yes or no came to the face's offer. how=said, who=person-…, text: \
        the phrase, data: device, answer (yes, no), expired (true: past its time, it answered nothing), age_ms.";
    RECEIPT_MISSING = "receipt.missing", Shown => "The face's answer claimed that something was done just now and no tool \
        call of the turn backs it: «Чутьё»'s check of its receipts (docs/plans/agent-first-decisions.md, stage 6). \
        how=guessed, who=duowave, text: the answer, data: claim, receipts (call, ok, why, result), ms (the check's), \
        mode (live: the face took it back aloud; shadow: only kept), device, said (the sentence said, or null).";
    CARD_CHECK = "card.check", Shown => "An answer came as a list, a table or a few numbers with nothing shown beside it, \
        so once its words were there its card was asked for, once (docs/plans/chat-flow.md, section 2). how=seen, \
        who=duowave, work for an agent's task, text: the phrase or the task, data: form (list, table, numbers), by \
        (agent:<line>, quick), model (an agent's), came (shown: the agent showed it; made: laid out of the answer's own \
        words; left: the words stay), why for left (declined, slow, failed, gone, asked leave, taken, off), ms.";
    ANSWER_EMPTY = "answer.empty", Shown => "The face's turn ended with no words, so it was asked once more, with no tools \
        and the turn's receipts, to say in a sentence what happened: a turn never ends in silence (the hand check of \
        11.12, finding 13). how=seen, who=duowave, text: the phrase, data: receipts (call, ok, why, result), device, \
        said (the sentence said, or null), failed (true: no sentence came, the pack's failure words were said).";
    SENSE_LESSON = "sense.lesson", Hidden => "The night's «Чутьё учится» found what people corrected: an example for «Чутьё» \
        or for the window, or a move of a threshold (docs/plans/agent-first-decisions.md, stage 7). how=guessed, \
        who=duowave, text: the example's phrase, data: night, id, what (example, threshold), part (sense, window), \
        right (self, new, work, take), why (undone, moved, gave_away, asked_agent, again), key (agent, small:<lang>, \
        seat:<lang>), step, from, to, wrong, missed, decisions, state (proposed; applied when «Применять самой» is \
        on).";
    SENSE_LESSON_REVIEW = "sense.lesson.review", Hidden => "What the night's «Чутьё учится» found was accepted, rejected or \
        removed by a person, rolled back with its night, all of it in use put back as the code has it, or an example \
        dropped past the limits by newer ones. how=said (a person) or seen, who=person-… or duowave, data: id (none \
        for all), what (example, threshold, all), review (accepted, rejected, removed, rolled_back, reset, dropped), \
        night.";
    TIMER_SET = "timer.set", Shown => "A countdown timer was set by voice or in the chat (docs/plans/agent-first-decisions.md, \
        stage 6). how=said, who=person-… or household, text: its name, data: device, timer (its id), seconds, name, \
        kept (true: the gateway keeps and rings it, the computer's; false: the station keeps it).";
    TIMER_RUNG = "timer.rung", Shown => "A countdown timer the gateway keeps came due and rang on the computer. how=seen, \
        who=duowave, data: device, timer, seconds, name, late_ms (how late it began to ring: the gateway was down).";
    TIMER_STOPPED = "timer.stopped", Shown => "A ringing countdown timer stopped. how=said (a person: by voice or the pill's \
        button) or seen (by itself after ten minutes), who=person-…, household or duowave, data: device, timer, by \
        (voice, button, cap), rang_ms (how long it rang; none for a station's).";
    TIMER_CANCELLED = "timer.cancelled", Shown => "Countdown timers were cancelled before they rang. how=said, who=person-… or \
        household, data: device, timers (their ids), by (voice, button), kept.";
    TIMER_MISSED = "timer.missed", Shown => "A countdown timer the gateway keeps came due while it was down and is too late to \
        ring: dropped without a word. how=seen, who=duowave, data: device, timer, seconds, name, late_ms.";
    HUB_MOVED = "hub.moved", Hidden => "The hub moved to another device of the home (docs/plans/self-host.md, 2.3). \
        how=seen, who=person-… (the admin who moved it) or duowave, data: from, to (the gateways' ids), to_name, \
        epoch (the home's epoch after the move), bytes (the snapshot's), ms (from the pause to the commit), outcome \
        (installed: written by the new hub at its start; stepped_down: by the old one as it became a device), folders \
        (the home's folders by their names in the snapshot: put in place at an install, set aside at a step-down).";
    HUB_MOVE_FAILED = "hub.move.failed", Hidden => "A move of the hub did not happen and the old hub went on as the \
        hub. how=seen, who=person-… or duowave, data: from, to, epoch (the one it would have been), bytes, ms, \
        outcome (aborted: a person stopped it; refused: the Турбо or the regulator said no; failed: the pieces or the \
        install broke; stayed: after the commit the new hub never took the home and an admin kept the hub here), why.";
    HUB_UPDATE = "hub.update", Hidden => "The hub on a speaker got a new version, or did not \
        (docs/plans/station-update-low-memory.md). Written by the computer that sends it, and by the speaker itself \
        once its trial is over. how=seen, who=person-… or duowave, data: station, from (the computer's), to, way \
        (archive: the speaker took it from the computer; stopped: over SSH with its gateway stopped; trial, beside: \
        the speaker's own word on how it was put in), outcome (done, failed), why.";
    HUB_ENDED = "hub.ended", Hidden => "The hub's program on a speaker ended without being asked to, told at its next \
        start (station-client/gateway.sh `tell_end`). how=seen, who=duowave, data: at, code (128 and the signal: 137 \
        killed, 134 it gave up itself, 139 a bad address), why (memory: the speaker's system killed it for memory; \
        hung: it did not answer and was restarted; fell: anything else), free_mb (the memory available after it).";
    HUB_COPIES_REMOVED = "hub.copies.removed", Hidden => "An admin removed the copies moves of the hub left on this \
        device: the home's database an old hub set aside, a new hub's own data from before (docs/plans/self-host.md, \
        2.3). how=said, who=person-…, data: count, bytes.";
    ACCESS_OUTSIDE = "access.outside", Hidden => "A sign-in from outside the home (docs/plans/self-host-stage3.md, \
        2.5). how=seen, who=person-… when the name is known, else household, data: way (relay, remote), outcome (ok, \
        remembered, recovery, wrong_password, wrong_code, no_factor, locked), new_device, source.";
    ACCESS_FACTOR = "access.factor", Hidden => "A person's codes for the sign-in from outside changed (2.5). how=said, \
        who=person-… (the person or an admin), data: user, change (on, off, recovery_new, reset).";
    OUTSIDE_NAME = "outside.name", Hidden => "The hub's outside name through the relay (2.1). how=told (the relay \
        said it) or seen, who=duowave, data: name, entry, change (given, removed, second_link), why, links.";
    DEVICE_PAIRED = "device.paired", Hidden => "A device dialed the hub and paired with the key of «Подключить \
        снаружи» (docs/plans/self-host-stage3.md, 2.7). how=seen, who=person-… (the admin who showed the key) or \
        duowave, data: device (its entry), name, kind (mac, phone, other), own_home, via (relay, or lan and private \
        straight to the hub, docs/plans/self-host-phone-spec.md, 10.3), again, \
        person (person-…, whose device it is: the person the key was shown for, else for a phone the admin who \
        showed it; none for a computer that names its people itself).";
    DEVICE_REMOVED = "device.removed", Hidden => "A device that dials the hub was removed and its link key taken back \
        (2.7). how=said with who=person-… (the admin, or the phone's own person), else seen with who=duowave, data: \
        device (its entry), why (removed: in the panel; left: the phone said «bye» itself).";
    DEVICE_CHANGED = "device.changed", Hidden => "The home changed a computer's model or voice from the hub \
        (docs/plans/hub-and-devices.md, stage 4). how=said, who=person-…, when it was chosen; how=seen, who=duowave, \
        when a choice kept while the computer was away came to its end. data: device (its entry), what (hearing, \
        voice), from, to (the cards' names), waits (chosen while it was away), outcome (taken, later: the one made on \
        the computer itself after it stays; refused, called_off), why.";
    DEVICE_UPDATED = "device.updated", Hidden => "A device of the home runs another version of DuoWave (stage 4 there): \
        a computer that helps the hub, seen by its status. how=seen, who=duowave, data: device (its entry), from, to, \
        by (hub: the home asked for it; itself: any other way), outcome (done, failed), why.";
    HOME_UPDATE = "home.update", Hidden => "«Обновить всё» on «Обновления» (docs/plans/hub-and-devices.md, stage 6): \
        pressed, how=said, who=person-…, with outcome started; over, how=seen, who=duowave, with outcome done, failed (a \
        device did not get it) or called_off (what waited was called off, or waited a day). data: version, alone (a \
        speaker without its computer), devices (each its id, from, to, asked, tries, outcome: done, failed, latest: \
        nothing newer for it, called_off, left: its computer failed; and why).";
    TOUCH_STEP = "touch.step", Shown => "«Управление экраном» (touch) acted on this computer's \
        screen (docs/plans/touch.md): one step of a command — Dexter-1's actions, the typing, an app opened. how=seen, \
        who=duowave, work, text: the step's words for the person, data: what (act, look, type, open), app \
        (the id of the one in front, or opened), name (that app's name for people), effect (none, send, pay, publish, \
        delete), actions (how many), failed, ms.";
    TOUCH_INSTANT = "touch.instant", Shown => "An instant command of «Управление экраном» (touch) ran with no model \
        (docs/plans/touch-ux.md, item 6): a scroll, keys, an app opened. how=said, who=duowave, text: the command as \
        said, data: app (the id of the one in front or opened), failed, ms.";
    TOUCH_HELD = "touch.held", Shown => "The guard of presses held a press of «Управление экраном» (touch) on a button \
        that cannot be undone, or keys the rules keep (docs/plans/touch-ux.md, item 3). how=seen, who=duowave, work, \
        text: the button's name, data: app, role (empty: nothing says what is under a press there, the planner's own \
        words named the button), why (risky, never, key).";
    TOUCH_ADDED = "touch.added", Shown => "A phrase said while a work of «Управление экраном» (touch) acted went into \
        it (docs/plans/continuous-talk.md, А3): «нет, второе письмо». how=said, who=person-… or household, work, text: \
        the words, data: lang, thinking_cut (the planner was thinking and thought again with them). Written until \
        20.12.2026: the screen's words go through the layer's one way in now, as `work.answer` (layer 3 of \
        docs/plans/continuous-talk-b9-fixes.md).";
    TALK_SESSION = "talk.session", Hidden => "A part's session on this computer's voice began or ended \
        (docs/plans/continuous-talk.md, А1): the microphone listens again after each phrase. how=seen, who=duowave, \
        data: part (touch; talk — the talk's own session of a phone, docs/plans/phone-ear.md, stage 2), phase (began, \
        ended), why (began: button, command, phrase — asked for in words, answer — «Разговор после ответа», \
        docs/plans/continuous-talk-b.md, Б2; ended: quiet, closing, busy, button, key, stop, microphone, silent, \
        moved, muted — the call's microphone left off for half an hour, phrase — ended in words, live — the live \
        model's line broke and nobody of ours hears, long — a live model's call stood for an hour), ms (how long it stood, at its end), device (a phone's, turbo:<entry>; none — this computer's).";
    TALK_LIVE = "talk.live", Hidden => "A live model of a cloud hears and speaks in a call begun on this computer \
        (docs/plans/audio-providers.md, stage 4): its line opened or is over. how=seen, who=duowave, data: phase \
        (opened; failed — it never opened; broke — our own ear and voice went on with the call; left — the call ended \
        or its microphone went off), service (openai, gemini), model, ms (how long it took to open, or how long it \
        stood), why (failed, broke: the error), asks (requests it gave to Thinking), asides (what it answered by \
        itself; the words are the talk's own).";
    TALK_JOINED = "talk.joined", Hidden => "A phrase said while the hub thought, in a session (docs/plans/\
        continuous-talk-b.md, Б1): the turn was stopped. how=seen, who=duowave, data: over (the stopped turn), turn (the new one), how \
        (joined — sent as one with the stopped turn's phrase; alone — that turn had begun a work or said a line; \
        stopped — a stop word, nothing went; another — another's voice, the stopped turn's phrase went again without \
        it), device (a phone's; none — this computer's).";
    TALK_ENDPOINT = "talk.endpoint", Hidden => "Where a thought said to this computer or a phone's ear ended, with Smart \
        Turn (docs/plans/continuous-talk-b9.md, «Along the way»): the model's chance at each pause that the turn was \
        whole, beside «Чутьё»'s verdict on the piece's words. It decides only where the words leave a piece hanging: a \
        chance of 0.85 or more ends it after the plain wait (docs/plans/continuous-talk-b9-fixes.md, layer 7). \
        how=seen, who=duowave, data: pieces ([{n, ms — when the piece was cut, in the thought's sound; chance — 0–1, \
        none when the model failed; end — «Чутьё»'s: short, plain, hanging, wait; sound — true when the sound ended a \
        piece the words left hanging}]), ending (silence, short, cap), request (the thought's), device (a phone's; none \
        — this computer's).";
    TALK_VOICE = "talk.voice", Hidden => "Whose voice a thought said to this computer or a phone's ear was in, with \
        «Различать голоса» on (docs/plans/voices-apart.md). Numbers alone: neither the voice nor the words are kept. \
        how=seen, who=duowave, data: as (own — the person opened the microphone themself, same, other, unsure), like \
        (how alike the two voices are, -1…1; none — nothing to compare), secs (of speech in it; none — too little), \
        sample (seconds of speech it was held against; none — none yet), request (the thought's), device (a phone's; \
        none — this computer's).";
    TALK_WORD = "talk.word", Hidden => "An app's word that woke this computer, heard a second time by the home's own \
        recognition (docs/architecture/talk-by-voice.md). Numbers alone, no words. how=seen, who=duowave, data: as (word — \
        it was the word; other — it was not; unsure — recognition failed, was busy, or wrote in letters the check does \
        not know), like (how like the word the nearest of what was heard is, 0–1), ms (how long the check took), closed \
        (true — the listening the word opened was closed with nothing sent), over (true — heard over an answer, which \
        was paused for the check and went on when closed), device (a phone's; none — this computer's).";
    TALK_OVER = "talk.over", Hidden => "Words heard over what this computer or a phone was saying, and whether they cut \
        it (docs/plans/voices-apart.md, «Over the answer»). Numbers alone, no words. how=seen, who=duowave, data: as \
        (cut — the speech stopped for them; on — it went on), why (stop, wait — a stop or «подожди», anybody's; same, other, unsure — \
        by the voice; short — too little speech to tell; ended — the speech was over first; unknown — no voice to \
        hold it against, or voices are not told apart; echo — our own words; nod — a listener's), like, secs, sample \
        (as in talk.voice, when the voice was read), canceller (who takes our own sound out of the microphone: system, \
        software — docs/plans/echo-canceller.md), taken (by how many dB the software one made it quieter in this \
        answer; none — it took nothing), request (the thought's that was answered), device (a phone's; \
        none — this computer's).";
    WORK_STEERED = "work.steered", Hidden => "A phrase said by voice while one work acted on its device stopped it or \
        asked after it, done by the layer from «Чутьё»'s `aim` with no model (docs/plans/continuous-talk-b.md, Б4). \
        how=said, who=person-… or household, work, text: the words, data: pick (stop, status), by (words), device.";
    WORK_PLACED = "work.placed", Shown => "A person's words placed in a work's plan by its doer \
        (docs/plans/continuous-talk-b9.md, step 4): an entry «от вас» put in after one, at the end, in place of one, \
        or one taken out. how=told (the doer's place or task_place) or seen (the entries new in a work's plan after its \
        doer read the words; or, none new, the words put at the plan's end by the home, data by: home; \
        docs/plans/continuous-talk-b9-fixes.md, layer 3), work, system, text: the entry's words, data: n (its number), \
        way (after, end, change, remove), by (home, when the home placed them).";
    WORK_ACTED = "work.acted", Hidden => "An act on a work done through «записи работ» (docs/plans/continuous-talk-b9.md, \
        step 1): held, gone on, cancelled, asked after, words added or a step corrected — by «Чутьё»'s words or small \
        model, the face's works tools, the work's doer, the person's mouse or a button. The mouse taken from a screen \
        work holds it as a «стоп» does (ScreenWave, docs/plans/screenwave-look.md, decision 2): act pause, by mouse; \
        Dexter's session over with no sign of the mouse holds it by session. Every end of a screen work names its \
        cause (docs/plans/continuous-talk-b9-fixes.md, fix 27): the island's «Стоп» by button, Escape twice by escape, \
        its limit of acts or minutes by limit (text: what the person was told). how=said (seen for the doer, the \
        mouse, the limit and the session), who=person-… or household, work, text: the person's words, data: act, \
        from and to (the work's state), by (words, small, face, doer, mouse, button, escape, limit, session, reader — the act \
        model, М1 of docs/plans/continuous-talk-b9-fixes.md), device, lang.";
    WORK_LATE = "work.late", Hidden => "What a work's doer sent after the work stopped taking it was not taken \
        (docs/plans/continuous-talk-b9-fixes.md, layer 1): a plan, a step, a question or a thing made for a work held \
        or ended. how=seen, who=duowave, work, system, data: what (the event or the tool), state (the work's).";
    TALK_NEWS = "talk.news", Hidden => "A work's news or receipt where its person listens (layer 4 of \
        docs/plans/continuous-talk-b9-fixes.md): a step of its plan done, the person's words placed in it, or its own \
        line as «Чутьё»'s `line` read it — sent to the door, said, shown, or let go, and why. how=seen, who=duowave, \
        work, system, text: the news, data: tell (news, receipt), from (plan, line), what (sent, said, shown, let_go), \
        why (let go: newer — a newer one took its place; ended — its work asks, holds or ended; away — nobody listens \
        there now; late — the door did not say it in time; cut; last — the plan's last step, which the work's end \
        tells: fix 19 of docs/plans/continuous-talk-b9-fixes.md), device.";
    TALK_LINE = "talk.line", Hidden => "A line the voice of this computer or a phone said, written at its end (fix 19 \
        of docs/plans/continuous-talk-b9-fixes.md): an answer's, a notice's (a work's «Готово», question or news), a \
        timer's or the channel's own; said to its end or cut, and by what. Lines go one after another: a line never \
        cuts another, only the person or the channel's stop does. how=seen, who=duowave, work (a notice's), text: the \
        line, data: what (answer; a notice's why: work_ready, work_question, work_step, reminder, schedule, app, \
        other; ring; own; check; live — what a live model said, an answer of ours in its words too), end (said, \
        cut; unsaid — the voice made no sound of it, asked twice, and it never began), by (cut: over — the person spoke over it; key; word — an app's word; session — a part's session began; \
        stop, moved and the other ends of a session; ring — the timer's ring stopped; ear — our own ear opened over a \
        live model; live — its line broke; timeout; gone — the channel closed; voice — the voice did not play it to \
        its end), began \
        (ms since the epoch), ms (how long it sounded), request (an answer's), device (a phone's; none — this \
        computer's).";
    TALK_RETOLD = "talk.retold", Hidden => "A line from outside a work in another language than the work's (layer 6 of \
        docs/plans/continuous-talk-b9-fixes.md): a step of its plan, a receipt, its end, its question, why it failed, or \
        «Чутьё»'s news — said again by the fast model in the work's language, or left out; the card and the journal \
        keep the original. A question is never left out: its work waits for the answer. how=seen, who=duowave, work, \
        system, text: the line as it came, data: what (step, receipt, end, ask, why, line), from (the line's \
        language), to (the work's), said (the line said again; none — left out, or a question said as it came), why \
        (not said again: no_model, late, failed, other — the answer was not a line in the work's language).";
    TALK_MOVED = "talk.moved", Hidden => "A person's talk moved from one device to another (docs/plans/phone-ear.md, \
        decision 1): their phone's talk opened and silenced the computer or another phone, or the computer's key took \
        it back. how=seen, who=person-…, data: from, to (computer, or a phone's turbo:<entry>).";
    TOUCH_SERVER = "touch.server", Hidden => "The model server of «Управление экраном» (touch) on this computer \
        started, fell or went to sleep, or the model was tried on the graphics card at the end of its install. \
        how=seen, who=duowave, data: model (its id), on (mlx, cuda), phase (running, failed, asleep, tried), ms (how \
        long the start took; an answer, when tried), memory_mb and card (when tried), why (a fall's last line; why \
        the card did not answer), paused (three falls in five minutes: it waits for «Повторить»).";
    SETUP_DONE = "setup.done", Hidden => "The first steps ended, finished or skipped (docs/plans/simpler-hub.md, \
        6e). how=said, who=person-… or household, data: branch (computer, speaker, server), outcome (finished, \
        skipped), at (the panel's time), lang, picks (what: hearing, voice, brain, agent, wake, sleep, phone, speaker, \
        tools, turbo; advised and picked: ids), tier, os, laptop (a computer's; none on a station).";
    SETTINGS_YES = "settings.yes", Hidden => "«Кто может разрешать» was changed (docs/plans/dangerous-yes.md): which \
        places may allow a dangerous step. how=said, who=person-…, data: from and to, each the rows whole (phone, \
        computer_voice, speaker, outside: none, but_most or all; desk_by_voice).";
    SETTINGS_DOER = "settings.doer", Hidden => "Who recognises the speech or speaks for all devices of the home was \
        chosen (docs/plans/hub-and-devices.md, stage 5). how=said, who=person-…, data: what (hearing, voice), from and \
        to: self (the hub's own computer), a computer's entry in the hub's list, cloud or yandex (from: none while nobody \
        had chosen), service (the cloud's name, when it is the cloud).";
    LOG_DROPPED = "log.dropped", Hidden => "The writer's queue was full and dropped events (step events first). \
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

/// Whether people read this kind in «Шаги»: a kind not in the list is not.
pub fn in_story(kind: &str) -> bool {
    STORIES.iter().any(|(name, story)| *name == kind && *story == Story::Shown)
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
        assert!(in_story(WORK_PLAN) && !in_story(PICK) && !in_story("nothing"));
    }
}
