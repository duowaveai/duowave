// An opened result (docs/plans/task-threads.md, sections 6–10): the thing takes the room, its talk and its versions
// stand at the right. The line «Что поменять?» writes into the talk of the task that made it, pointing at the version
// on the screen; what the agent changes becomes the next version here. On a phone the talk rises over the line.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { ApiError, api, problemOf, type ResultOpened, type ResultVersion, type ResultView } from '../api';
import { openHomeFile } from '../cards/file-part';
import { useCameFrom, useOpenTask } from '../chat/open';
import { noteTalkChange, useTalkVersion } from '../chat/state';
import { isOver } from '../chat/task';
import { tr } from '../i18n';
import { KApps, KBackIcon, KCheck, KCopy, KDownload, KExternal, KHistory, KPlug, KRefresh, KSpot, type KIcon } from '../kit/icons';
import { Button } from '../kit/parts';
import type { Marking } from '../marks/gather';
import { inPhoneApp } from '../phone-app';
import { usePoll } from '../poll';
import { kindWords } from '../results/kinds';
import { OwnFile, standsAside } from '../results/own-file';
import { PANEL_AT } from '../results/page-frame';
import { saveResult } from '../results/save';
import { Small } from '../results/small';
import { Whole } from '../results/view';
import { usePanel } from '../shell/context';
import { ColumnEdge, type Edge } from '../shell/edge';
import { useLooked } from '../shell/looked';
import { since } from '../time';
import { copyText } from '../ui/copy';
import { NameSheet } from '../ui/name-sheet';
import { MoreMenu, type SheetMenuItem } from '../ui/sheet';
import { gw } from '../via';
import { Conversation, TalkLine } from './chat';
import { useOpenedMarks } from './marks';
import { CheckStrip } from './task-row';

/** While its task goes the place is read this often besides the live channel's word. */
const GOING_MS = 4_000;

/** The edge of the talk at a result's right, dragged as a task's beside its chat is (owner 24.12). */
const SIDE_EDGE: Edge = { key: 'result-width', style: '--k-rs-w', min: 320, max: 960, side: 'right' };

/** When a version was made, in the middle of a sentence. */
const whenOf = (at: number): string => since(new Date(at).toISOString());

export function ResultPlace({ id }: { id: string }) {
    const t = tr.results;
    const panel = usePanel();
    const talk = useTalkVersion();
    const from = useCameFrom(id);
    const asked = Number(panel.link.query.version) || undefined;
    const [view, setView] = useState<ResultOpened | null>(null);
    const [problem, setProblem] = useState<{ text: string; gone: boolean } | null>(null);
    const reread = usePoll({
        version: talk,
        deps: [id, asked],
        every: view?.task && !isOver(view.task) ? GOING_MS : 0,
        settle: 400,
        read: (signal) =>
            api
                .result(id, asked, signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setView(next);
                    setProblem(null);
                })
                .catch((error) => !signal.aborted && setProblem({ text: problemOf(error), gone: error instanceof ApiError && error.status === 404 })),
    });
    const result = view?.result;
    const back = () => {
        if (from) panel.openItem(from.place.section, from.place.tab ?? '', from.place.item ?? null, from.place.query);
        else panel.openItem('tasks', 'results', null);
    };
    const way = (
        <button type="button" class="k-tk-back" onClick={back} aria-label={t.back(from?.title ?? t.backAll)}>
            <KBackIcon size={18} />
            <span>{from?.title ?? t.backAll}</span>
        </button>
    );
    if (!view || (problem?.gone && !result))
        return (
            <div class="k-rs-place">
                <Leaves back={back} />
                <div class="k-rs-stage">
                    <header class="k-rs-head">{way}</header>
                    {problem && (
                        <div class="k-tk-blank" role="alert">
                            <p>{problem.gone ? t.gone : problem.text}</p>
                            {!problem.gone && <Button onClick={reread}>{tr.chat.retry}</Button>}
                        </div>
                    )}
                </div>
            </div>
        );
    return <Opened key={id} view={view} way={way} onBack={back} />;
}

/** Escape takes back the place shown, then ends the marking; false: it had nothing to do there. */
function leave(marking: Marking): boolean {
    if (marking.place) marking.unpick();
    else if (marking.draft || marking.mark) marking.look(null);
    else if (marking.on) marking.stop();
    else return false;
    return true;
}

/** Escape leads back, unless a window or a field is what it closes. `inLine`: what it does in the field of the line. */
function useEscape(back: () => unknown, inLine?: () => unknown): void {
    useEffect(() => {
        const listen = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented) return;
            if ((event.target as Element | null)?.closest?.('.k-line textarea')) return void inLine?.();
            if ((event.target as Element | null)?.closest?.('input, textarea, select, [contenteditable], [role="dialog"], [role="menu"]')) return;
            if (document.querySelector('[role="dialog"], [role="menu"]')) return;
            back();
        };
        window.addEventListener('keydown', listen);
        return () => window.removeEventListener('keydown', listen);
    });
}

/** Escape on a place with nothing in it yet. */
function Leaves({ back }: { back: () => void }) {
    useEscape(back);
    return null;
}

type Side = 'talk' | 'marks' | 'versions';

function Opened({ view, way, onBack }: { view: ResultOpened; way: ComponentChildren; onBack: () => void }) {
    const t = tr.results;
    const panel = usePanel();
    const { result, versions, task } = view;
    const [side, setSide] = useState<Side>('talk');
    // On a narrow window the talk stands folded into the line until it is asked for.
    const [up, setUp] = useState(false);
    const [word, setWord] = useState<string | null>(null);
    const old = result.version < result.newest;
    // Its newest version is looked at when it is the one on the screen; the thing takes the window, so any act there counts.
    useLooked(!!result.fresh && !old, `${result.newest}`, () => {
        void api
            .resultSeen(result.id)
            .then(() => noteTalkChange('talk.changed'))
            .catch(() => undefined);
    });
    const open = (version: number) => panel.openItem('tasks', 'results', result.id, version === result.newest ? {} : { version: String(version) }, true);
    const { marking, line, list, count } = useOpenedMarks({
        view,
        open,
        listed: side === 'marks',
        onList: () => {
            setUp(side !== 'marks' || !up);
            setSide('marks');
        },
        onSent: () => {
            setSide('talk');
            setUp(true);
        },
    });
    const showsMarks = marking.on || count > 0;
    useEscape(
        () => leave(marking) || onBack(),
        () => leave(marking),
    );
    // Marking begins with its list, and a mark looked at stands in it; on a narrow window the thing is what is seen.
    const begun = marking.on || !!marking.mark;
    useEffect(() => {
        if (!begun) return;
        setSide('marks');
        setUp(false);
    }, [begun]);
    useEffect(() => {
        if (marking.layer.now) setUp(false);
    }, [marking.layer.now, marking.layer.looked]);
    useEffect(() => {
        if (!showsMarks) setSide((now) => (now === 'marks' ? 'talk' : now));
    }, [showsMarks]);
    const how = useHow(view, setWord);
    const menu = useResultMenu(view, how, setWord);
    const talkId = result.project?.id ?? 'main';
    const tab = (id: Side, title: string, count?: number) => (
        <button
            type="button"
            role="tab"
            class="k-tk-tab"
            aria-selected={side === id}
            onClick={() => {
                setUp(side !== id || !up);
                setSide(id);
            }}
        >
            {title}
            {count !== undefined && count > 1 && <em class="k-num">{count}</em>}
        </button>
    );
    return (
        <div class="k-rs-place">
            <div class={`k-rs is-${result.kind}${up ? ' is-up' : ''}`}>
                <section class="k-rs-stage" aria-label={result.title}>
                    <header class="k-rs-head">
                        {way}
                        <h1 class="k-rs-t">
                            <b>{result.title}</b>
                            <small>{kindWords(result)}</small>
                        </h1>
                        <span class="k-tk-gap" />
                        {how && (
                            <Button size="sm" class="k-rs-how" busy={how.busy} icon={<how.icon size={16} />} aria-label={how.label} title={how.label} onClick={how.act}>
                                <span>{how.label}</span>
                            </Button>
                        )}
                        <MoreMenu title={t.more} items={menu.items} />
                    </header>
                    {result.removed ? (
                        <p class="k-rs-old" role="status">
                            <span>{result.file?.address ? t.removedStays : t.removed}</span>
                            {view.can.change && (
                                <button type="button" class="k-tk-go is-seen" onClick={menu.bringBack}>
                                    {t.bringBack}
                                </button>
                            )}
                        </p>
                    ) : old ? (
                        <p class="k-rs-old">
                            <KHistory size={16} />
                            <span>{t.old(result.version, whenOf(result.at))}</span>
                            {view.can.restore && (
                                <button type="button" class="k-tk-go is-seen" onClick={() => menu.restore(() => open(result.newest))}>
                                    {t.restore}
                                </button>
                            )}
                            <button type="button" class="k-tk-go is-seen" onClick={() => open(result.newest)}>
                                {t.toNewest}
                            </button>
                        </p>
                    ) : (
                        (result.kind === 'window' || result.kind === 'card') && (
                            <p class="k-rs-note">
                                <KPlug size={14} />
                                <span>{(view.can.refresh ? t.windowKept : t.windowOnly)(whenOf(result.window?.at ?? result.at))}</span>
                            </p>
                        )
                    )}
                    {!old && !result.removed && standsAside(result) && <OwnFile key={`${result.id}/${result.version}`} view={view} all={false} />}
                    {word && (
                        <p class="k-rs-note" role="status">
                            <span>{word}</span>
                        </p>
                    )}
                    <div class={`k-rs-sheet is-${result.file?.look ?? result.kind}`}>
                        <Whole
                            key={`${result.id}/${result.version}`}
                            result={result}
                            version={result.version}
                            opens={view.can.open}
                            layer={marking.layer}
                            onEscape={() => leave(marking) || onBack()}
                        />
                    </div>
                </section>
                <aside class="k-rs-side" aria-label={t.side}>
                    <ColumnEdge edge={SIDE_EDGE} label={t.sideWidth} />
                    <div class="k-rs-tabs">
                        <div class="k-tk-tabs" role="tablist" aria-label={t.side}>
                            {tab('talk', t.talk)}
                            {showsMarks && tab('marks', tr.marks.title, count)}
                            {tab('versions', t.versions, versions.length)}
                        </div>
                        <span class="k-tk-gap" />
                        {view.can.mark && (
                            <button
                                type="button"
                                class={`k-tk-chip${marking.on ? ' is-on' : ''}`}
                                aria-pressed={marking.on}
                                aria-label={marking.on ? tr.marks.ready : tr.marks.start}
                                onClick={() => {
                                    if (marking.on) marking.stop();
                                    else marking.start();
                                    setUp(false);
                                }}
                            >
                                {marking.on ? <KCheck size={14} /> : <KSpot size={14} />}
                                <span>{marking.on ? tr.marks.ready : tr.marks.start}</span>
                            </button>
                        )}
                    </div>
                    <div class="k-rs-said" role="tabpanel">
                        {side === 'talk' ? (
                            <Conversation key={`${talkId}/${task?.id}`} thread={talkId} task={task?.id} about={result.id} title={result.title} empty={<p class="k-chat-system">{t.changeEmpty}</p>} />
                        ) : side === 'marks' ? (
                            list
                        ) : (
                            <Versions result={result} versions={versions} open={open} />
                        )}
                    </div>
                    {task && !old && <CheckStrip row={task} />}
                    <TalkLine
                        thread={result.project?.id}
                        task={task?.id}
                        about={{ result: result.id, version: result.version }}
                        named={{ title: result.title, kind: result.kind }}
                        words={{ placeholder: t.change, label: t.changeLabel(result.title) }}
                        marks={line}
                        onSent={() => {
                            setSide('talk');
                            setUp(true);
                        }}
                    />
                </aside>
            </div>
            {menu.sheet}
        </div>
    );
}

/** Its versions, the newest first: a press shows one, and «Вернуть эту» stands over it. */
function Versions({ result, versions, open }: { result: ResultView; versions: ResultVersion[]; open: (version: number) => void }) {
    const t = tr.results;
    return (
        <div class="k-chat-scroll">
            <ol class="k-rs-vers">
                {versions.map((one) => (
                    <li key={one.version} aria-current={one.version === result.version ? 'true' : undefined}>
                        <button type="button" onClick={() => open(one.version)}>
                            <span class="k-rs-thumb" aria-hidden="true">
                                <Small result={smallOf(result, one)} place="thumb" />
                            </span>
                            <span class="k-rs-words">
                                <b>{one.version === result.newest ? t.now : t.nth(one.version)}</b>
                                <small>{[whenOf(one.at), one.words ?? (one.version === 1 ? t.firstVersion : '')].filter(Boolean).join(' · ')}</small>
                            </span>
                        </button>
                    </li>
                ))}
            </ol>
        </div>
    );
}

/** A version as a small view needs it: what is known of the open one only (a card's parts, a draft) is not another's. */
function smallOf(result: ResultView, one: ResultVersion): ResultView {
    if (one.version === result.version) return result;
    const file = result.file && { ...result.file, there: !!one.name || one.version === result.newest };
    return { ...result, version: one.version, at: one.at, file, card: undefined, text: undefined, draft: undefined };
}

interface How {
    /** Which of the ways it is, so «⋯» does not name it once more. */
    id: 'browser' | 'open' | 'save' | 'refresh' | 'copy' | 'desk' | 'thing';
    icon: KIcon;
    label: string;
    busy?: boolean;
    act: () => void;
}

/** The one thing most often done with a result of its kind, and what it said. */
function useHow({ result, can: may }: ResultOpened, say: (words: string | null) => void): How | null {
    const t = tr.results;
    const panel = usePanel();
    const [busy, setBusy] = useState(false);
    const run = (what: () => Promise<string | null>) => () => {
        if (busy) return;
        setBusy(true);
        say(null);
        what()
            .then(say)
            .catch((error: unknown) => say(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const save: How | null = may.save ? { id: 'save', icon: KDownload, label: t.save, busy, act: run(() => saveResult(result)) } : null;
    switch (result.kind) {
        case 'page':
            // A browser elsewhere cannot reach the address the panel stands at in the phone's app.
            if (inPhoneApp()) return save;
            return { id: 'browser', icon: KExternal, label: t.openBrowser, busy, act: () => openInBrowser(result, run) };
        case 'window':
        case 'card':
            return may.refresh
                ? {
                      id: 'refresh',
                      icon: KRefresh,
                      label: t.refresh,
                      busy,
                      act: run(async () => {
                          await api.resultRefresh(result.id);
                          noteTalkChange('talk.changed');
                          return t.refreshed;
                      }),
                  }
                : null;
        case 'message':
            return { id: 'copy', icon: KCopy, label: t.copy, busy, act: run(async () => ((await copyText(await wholeText(result))) ? t.copied : null)) };
        case 'widget':
        case 'game':
            return result.work ? { id: 'desk', icon: KApps, label: t.toDesk, busy, act: run(async () => (await api.workDo(result.work!, 'desk')).said) } : null;
        case 'app':
        case 'draft':
        case 'theme':
            return result.draft ? { id: 'thing', icon: KExternal, label: t.openThing, act: () => panel.go('fitting', result.draft!) } : null;
        case 'file': {
            const file = result.file;
            if (!may.open || !file?.address || file.look === 'picture' || file.look === 'sound' || file.look === 'film') return save;
            const label = file.look === 'table' ? t.openTables : ['document', 'text', 'markdown'].includes(file.look) ? t.openEditor : t.openProgram;
            return { id: 'open', icon: KExternal, label, busy, act: run(() => openHomeFile(file.address!, result.title)) };
        }
        default:
            return null;
    }
}

/** The window opens at the press, before the address is known: a browser stops one that opens later by itself. */
function openInBrowser(result: ResultView, run: (what: () => Promise<string | null>) => () => void): void {
    const tab = window.open('', '_blank');
    run(async () => {
        try {
            const { address } = await api.resultPage(result.id, result.version, PANEL_AT(), true);
            const whole = new URL(gw(address), location.href).href;
            if (tab) {
                tab.opener = null;
                tab.location.replace(whole);
            } else window.open(whole, '_blank', 'noopener,noreferrer');
            return null;
        } catch (error) {
            tab?.close();
            throw error;
        }
    })();
}

async function wholeText(result: ResultView): Promise<string> {
    const read = await api.resultText(result.id, result.version, false);
    return 'text' in read ? read.text : (result.text ?? '');
}

/** «⋯»: what is done with it besides, and the window that asks its name. */
function useResultMenu(view: ResultOpened, how: How | null, say: (words: string | null) => void) {
    const t = tr.results;
    const openTask = useOpenTask();
    const [naming, setNaming] = useState(false);
    const { result, task, can: may } = view;
    const file = result.file;
    const run = (what: Promise<unknown>, then: () => void = () => undefined) => {
        say(null);
        what
            .then(() => {
                noteTalkChange('talk.changed');
                then();
            })
            .catch((error) => say(problemOf(error)));
    };
    const saying = (what: Promise<string | null>) => void what.then(say).catch((error: unknown) => say(problemOf(error)));
    const items: SheetMenuItem[] = [];
    if (may.open && file?.address && how?.id !== 'open') items.push({ label: t.openProgram, act: () => saying(openHomeFile(file.address!, result.title)) });
    if (may.save && how?.id !== 'save') items.push({ label: t.save, act: () => saying(saveResult(result)) });
    // Only the computer the file is on has its own window for a folder: the hub says so.
    if (may.reveal && file?.address) items.push({ label: t.reveal, act: () => saying(api.folderReveal(file.address!).then(() => null)) });
    // Right after the press the same stands over the thing.
    if (may.unput && !standsAside(result)) items.push({ label: t.own.back(1), act: () => run(api.resultUnput(result.id), () => say(t.own.didBack(1))) });
    if (task) items.push({ label: t.openTask, act: () => openTask(task.id) });
    if (result.shown && !result.removed) items.push({ label: t.keep, act: () => run(api.keepShown(result.id), () => say(t.kept)) });
    if (may.change) items.push({ label: t.rename, act: () => setNaming(true) });
    if (may.change && !result.removed) items.push({ label: t.remove, danger: true, act: () => run(api.resultRemove(result.id)) });
    const sheet = naming && (
        <NameSheet
            title={t.rename}
            ok={tr.chat.save}
            initial={result.title}
            label={t.name}
            onName={async (title) => {
                await api.resultRename(result.id, title);
                setNaming(false);
                noteTalkChange('talk.changed');
            }}
            onClose={() => setNaming(false)}
        />
    );
    return {
        items,
        sheet,
        bringBack: () => run(api.resultBack(result.id)),
        restore: (then: () => void) => run(api.resultRestore(result.id, result.version), then),
    };
}
