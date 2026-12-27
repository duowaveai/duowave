// «Поручить задачу» (docs/plans/task-threads.md, section 10): a new task in place, on the page «Задачи». One line until
// somebody comes to it. Then under its words stands a row of pictures, each with a menu: the chat it belongs to, the
// work folder it is done in, who does it, and in a work folder how. «+» adds files.
//
// It is open by its own state, not by the field's focus. A button takes no focus from a press in the app's engine on a
// Mac: a row shown by the focus alone was gone before the press came to it.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, problemOf, type ListedAgent, type WorkFolderView, type WorkWay } from '../api';
import { addDropped, addFiles, chipsReady, heldFiles, letGoShown, onDropped, pickFiles, readyToPick, takeChips, useChips } from '../chat/attach';
import { noteTalkChange } from '../chat/state';
import { agentCalled, agentStands, type Doer } from '../chat/who';
import { tr } from '../i18n';
import { LineInput, useFileDrop } from '../kit/frame';
import { KChat, KFolder, KList, KModel, KPlay, KPlus, KSend, KSettings, KShieldCheck, KSliders, KSparkle, type KIcon } from '../kit/icons';
import { IconButton } from '../kit/parts';
import { Pick, Picks, type PickItem } from '../kit/pick';
import { usePanel } from '../shell/context';
import { ProjectTile } from '../shell/project-tile';
import { FileChip, useThreads } from './chat';
import { LeaderMark } from './project-card';
import { setTitle, useHarnesses, useWorkFolders, useWorkSets, shortPath } from './work-folders';

/** Where its files wait to go (chat/attach.ts). */
const PLACE = 'new-task';

/** What was typed and not given yet: the page may be left and come back to. */
let unsent = '';

/** The usual choices: no folder, whoever takes tasks; in a folder its own agent and models, at once. */
const USUAL = { agent: '', folder: '', coder: '', set: '', way: '' as '' | WorkWay };

/** `asked`: the person came here to give a task (`#/tasks?give`), so the line stands open. */
export function GiveTask({ project, asked, onBegun }: { project: string | null; asked: boolean; onBegun: (task: string) => void }) {
    const t = tr.tasks;
    const panel = usePanel();
    const { projects } = useThreads();
    const { folders } = useWorkFolders();
    const agents = useTakers();
    const chips = useChips(PLACE);
    const [open, setOpen] = useState(false);
    const [text, setText] = useState(unsent);
    const [thread, setThread] = useState(project ?? '');
    const [chosen, setChosen] = useState(USUAL);
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<string | null>(null);
    const box = useRef<HTMLFormElement>(null);
    const field = useRef<HTMLTextAreaElement>(null);
    const picker = useRef<HTMLInputElement>(null);
    useEffect(() => setThread(project ?? ''), [project]);
    useEffect(() => {
        if (asked) field.current?.focus();
    }, [asked]);
    useEffect(() => void (unsent = text), [text]);

    const choose = (change: Partial<typeof USUAL>) => setChosen((now) => ({ ...now, ...change }));
    const folder = folders?.find((one) => one.id === chosen.folder);
    const unfolded = open || text.trim().length > 0 || chips.length > 0;
    // The agent of a work folder takes the words alone.
    const filesLeft = !!folder && chips.length > 0;
    const ready = text.trim().length > 0 && !busy && !filesLeft && chipsReady(PLACE);

    // A press elsewhere folds it again, unless something is typed or added.
    useEffect(() => {
        if (!open) return;
        const away = (event: PointerEvent) => {
            if (!box.current?.contains(event.target as Node)) setOpen(false);
        };
        window.addEventListener('pointerdown', away, true);
        return () => window.removeEventListener('pointerdown', away, true);
    }, [open]);

    const add = (files: File[]) => setNote(addFiles(PLACE, files));
    useEffect(readyToPick, []);
    const pick = () => {
        pickFiles(PLACE, () => picker.current?.click())
            .then(setNote)
            .catch((error) => setNote(problemOf(error)));
    };
    const drop = useFileDrop(folder ? undefined : add);
    // While it is open, files dropped on the app's window come here.
    useEffect(() => {
        if (!open || folder) return;
        return onDropped((ids) => {
            addDropped(PLACE, ids)
                .then(setNote)
                .catch((error) => setNote(problemOf(error)));
        });
    }, [open, folder]);

    const give = () => {
        const words = text.trim();
        if (!ready) {
            if (words && !chipsReady(PLACE)) setNote(chips.some((chip) => chip.part !== undefined) ? tr.chat.filesGoing : tr.chat.filesAsk);
            return;
        }
        setBusy(true);
        setNote(null);
        const { agent, coder, set, way } = chosen;
        const begun = folder
            ? api.startFolderWork(folder.id, { task: words, thread: thread || undefined, agent: coder || undefined, set: set || undefined, way: way || undefined }).then(({ work }) => work.id)
            : api.newTask({ text: words, thread: thread || undefined, agent: agent || undefined, ...heldFiles(PLACE) }).then(({ work }) => work);
        begun
            .then((task) => {
                letGoShown(takeChips(PLACE).shown);
                setText('');
                setChosen(USUAL);
                setOpen(false);
                field.current?.blur();
                noteTalkChange('talk.changed');
                onBegun(task);
            })
            .catch((error) => setNote(problemOf(error)))
            .finally(() => setBusy(false));
    };

    const place = projects?.find((one) => one.id === thread);
    const who = agents.find((one) => one.id === chosen.agent);
    const doerOf = (one: ListedAgent): Doer => ({ title: one.title, place: one.kind });
    const nameOf = (one: ListedAgent) => agentCalled(doerOf(one));
    // Two of one name are told apart by where they stand.
    const noteOf = (one: ListedAgent) => {
        if (!one.ready) return t.notReady;
        return agents.some((other) => other !== one && nameOf(other) === nameOf(one)) ? agentStands(doerOf(one)) : undefined;
    };
    const chats: PickItem[] = (projects ?? []).filter((one) => !one.archived).map((one) => ({ id: one.id, icon: <ProjectTile id={one.id} title={one.title} size={20} />, title: one.title }));
    const said = filesLeft ? t.addNoFiles : note;
    return (
        <form
            class={`k-tk-add${unfolded ? ' is-open' : ''}${drop.over ? ' is-drop' : ''}`}
            ref={box}
            {...drop.on}
            onFocusIn={() => setOpen(true)}
            onFocusOut={(event) => {
                // By the keys to another place; a press gives no place here and is seen above.
                const to = event.relatedTarget as Node | null;
                if (to && !box.current?.contains(to)) setOpen(false);
            }}
            onKeyDown={(event) => {
                if (event.key !== 'Escape' || event.defaultPrevented || text.trim() || chips.length > 0) return;
                event.preventDefault();
                field.current?.blur();
                setOpen(false);
            }}
            onSubmit={(event) => {
                event.preventDefault();
                give();
            }}
        >
            {unfolded ? (
                <IconButton label={folder ? t.addNoFiles : tr.chat.attach} icon={KPlus} kind="plain" disabled={!!folder} onMouseDown={(event) => event.preventDefault()} onClick={pick} />
            ) : (
                <span class="k-tk-add-sign" onClick={() => field.current?.focus()}>
                    <KPlus size={18} />
                </span>
            )}
            <input
                ref={picker}
                type="file"
                multiple
                hidden
                onChange={(event) => {
                    const node = event.currentTarget;
                    add([...(node.files ?? [])]);
                    node.value = '';
                }}
            />
            <LineInput inputRef={field} value={text} onInput={setText} onEnter={give} onPasteFiles={folder ? undefined : add} placeholder={t.add} label={t.add} disabled={busy} />
            {chips.length > 0 && (
                <div class="k-tk-add-files">
                    {chips.map((chip) => (
                        <FileChip key={chip.key} chip={chip} place={PLACE} />
                    ))}
                </div>
            )}
            {unfolded && (
                <div class="k-tk-with">
                    <Picks tight={!!folder || !!place}>
                        <Pick
                            label={t.addWhere}
                            icon={place ? <ProjectTile id={place.id} title={place.title} size={16} /> : <KChat size={16} />}
                            words={place?.title ?? tr.one.generalChat}
                            chosen={!!place}
                            parts={[
                                { value: thread, items: [{ id: '', icon: <KChat size={18} />, title: tr.one.generalChat }], onPick: setThread },
                                { title: tr.one.projects, value: thread, items: chats, onPick: setThread },
                            ]}
                        />
                        {folders && (
                            <Pick
                                label={t.addFolder}
                                icon={<KFolder size={16} />}
                                words={folder?.name ?? t.addNoFolder}
                                chosen={!!folder}
                                bare
                                parts={[
                                    {
                                        title: tr.router.foldersTitle,
                                        note: t.addFolderNote,
                                        value: folder?.id ?? '',
                                        items: folders.length > 0 ? [{ id: '', title: t.addNoFolder }, ...folderItems(folders)] : [],
                                        onPick: (id) => choose({ folder: id, coder: '', set: '', way: '' }),
                                    },
                                ]}
                                foot={{
                                    icon: folders.length > 0 ? <KSettings size={18} /> : <KPlus size={18} />,
                                    title: folders.length > 0 ? t.addFolders : tr.router.folderAdd,
                                    act: () => panel.go('works', 'folders'),
                                }}
                            />
                        )}
                        {folder ? (
                            <InFolder folder={folder} chosen={chosen} choose={choose} />
                        ) : (
                            agents.length > 1 && (
                                <Pick
                                    label={t.addWho}
                                    icon={who ? agentMark(who.id, who.title, 18) : <KSparkle size={16} />}
                                    words={who ? nameOf(who) : t.addAnyone}
                                    chosen={!!who}
                                    parts={[
                                        { value: chosen.agent, items: [{ id: '', icon: <KSparkle size={18} />, title: t.addAnyone, sub: t.addAnyoneNote }], onPick: (agent) => choose({ agent }) },
                                        {
                                            value: chosen.agent,
                                            items: agents.map((one) => ({ id: one.id, icon: agentMark(one.id, one.title), title: nameOf(one), sub: noteOf(one), disabled: !one.ready })),
                                            onPick: (agent) => choose({ agent }),
                                        },
                                    ]}
                                />
                            )
                        )}
                    </Picks>
                    <button type="submit" class="k-send" aria-label={t.addDo} title={t.addDo} aria-disabled={!ready || undefined} onMouseDown={(event) => event.preventDefault()}>
                        <KSend size={16} />
                    </button>
                </div>
            )}
            {said && (
                <p class="k-small k-tk-add-said" role="alert">
                    {said}
                </p>
            )}
        </form>
    );
}

/** Who may be given a task of the home; nobody while it is not known. */
function useTakers(): ListedAgent[] {
    const panel = usePanel();
    const [agents, setAgents] = useState<ListedAgent[]>([]);
    useEffect(() => {
        const abort = new AbortController();
        api.takers(abort.signal)
            .then((answer) => setAgents(answer.agents))
            .catch(() => undefined);
        return () => abort.abort();
    }, [panel.version]);
    return agents;
}

/** The mark an agent has everywhere: Claude's, Codex's, an agent's own. */
const agentMark = (id: string, title: string, size = 22, kind: 'agent' | 'system' = 'agent') => <LeaderMark leader={{ id, kind, title, mark: id }} size={size} />;

/** The work folders, those used last first; one the person said «нет» to is not offered. */
const folderItems = (folders: WorkFolderView[]): PickItem[] =>
    folders
        .filter((one) => !one.hidden)
        .sort((a, b) => (b.usedAt ?? 0) - (a.usedAt ?? 0) || a.name.localeCompare(b.name))
        .map((one) => ({ id: one.id, icon: <KFolder size={18} />, title: one.name, sub: shortPath(one.path) }));

const WAYS: { id: '' | WorkWay; icon: KIcon }[] = [
    { id: '', icon: KPlay },
    { id: 'review', icon: KShieldCheck },
    { id: 'plan', icon: KList },
];

/** The choices of a work folder: which of its agents, how it is done and by which models. */
function InFolder({ folder, chosen, choose }: { folder: WorkFolderView; chosen: typeof USUAL; choose: (change: Partial<typeof USUAL>) => void }) {
    const t = tr.tasks;
    const r = tr.router;
    const { harnesses } = useHarnesses();
    const sets = useWorkSets();
    const own = folder.agent ?? harnesses?.find((one) => one.builtin)?.id ?? '';
    const coder = chosen.coder || own;
    const title = harnesses?.find((one) => one.id === coder)?.title ?? coder;
    const usual = folder.set ?? sets?.default ?? '';
    const words = { '': r.wayAtOnce, review: r.wayReview, plan: r.wayPlan };
    const notes = { '': t.addAtOnceNote, review: t.addReviewNote, plan: t.addPlanNote };
    const now = WAYS.find((one) => one.id === chosen.way) ?? WAYS[0];
    return (
        <>
            {coder && (
                <Pick
                    label={t.addWho}
                    icon={agentMark(coder, title, 18, 'system')}
                    words={title}
                    chosen={!!chosen.coder}
                    parts={[
                        {
                            value: coder,
                            items: (harnesses ?? []).map((one) => ({ id: one.id, icon: agentMark(one.id, one.title, 22, 'system'), title: one.title, sub: one.ready.not ? t.notReady : undefined, disabled: !!one.ready.not })),
                            onPick: (id) => choose({ coder: id === own ? '' : id }),
                        },
                    ]}
                />
            )}
            <Pick
                label={r.wayLabel}
                icon={chosen.way ? <now.icon size={16} /> : <KSliders size={16} />}
                words={[words[chosen.way], chosen.set && sets && setTitle(sets, chosen.set)].filter(Boolean).join(', ')}
                chosen={!!chosen.way || !!chosen.set}
                parts={[
                    {
                        title: r.wayLabel,
                        value: chosen.way,
                        items: WAYS.map(({ id, icon: Icon }) => ({ id, icon: <Icon size={18} />, title: words[id], sub: notes[id] })),
                        onPick: (way) => choose({ way: way as '' | WorkWay }),
                    },
                    ...(sets && sets.sets.length > 0
                        ? [
                              {
                                  title: r.setLabel,
                                  value: chosen.set || usual,
                                  items: [...(usual ? [] : [{ id: '', icon: <KModel size={18} />, title: setTitle(sets, undefined) }]), ...sets.sets.map((one) => ({ id: one.id, icon: <KModel size={18} />, title: setTitle(sets, one.id) }))],
                                  onPick: (id: string) => choose({ set: id === usual ? '' : id }),
                              },
                          ]
                        : []),
                ]}
            />
        </>
    );
}
