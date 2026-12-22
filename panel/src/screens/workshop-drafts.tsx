// «Мастерская»'s left column (owner 19.12, sketch design-drafts/workshop-side-sketch, variant Б): with a draft open, the
// draft is a button on top and its files under it; the button opens all the drafts in place of the files — a search,
// «Новый черновик», the groups of workshop-groups.ts by four with «Ещё N». Without a draft open, the column is the list.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import type { DraftView } from '../api';
import { locale, tr } from '../i18n';
import { KChevronDown, KPlus, KSearch } from '../kit/icons';
import { clock } from '../time';
import { type DraftGroupId, draftGroups } from './workshop-groups';
import '../ui/workshop-drafts.css';

/** Rows shown in a group before «Ещё N». */
const FIRST = 4;

/** Where the draft is, as a word and a tone of its dot. */
export function draftStage(draft: DraftView): { word: string; tone: 'work' | 'ready' | 'done' | 'quiet' | 'bad' } {
    const w = tr.workshop;
    switch (draft.meta.stage) {
        case 'working':
            return { word: w.stageWorking, tone: 'work' };
        case 'ready':
            return { word: w.stageReady, tone: 'ready' };
        case 'installed':
            return { word: w.stageInstalled, tone: 'done' };
        case 'failed':
            return { word: w.stageFailed, tone: 'bad' };
        case 'stopped':
            return { word: w.stageStopped, tone: 'quiet' };
        case 'unfinished':
            return { word: w.stageUnfinished, tone: 'bad' };
        case 'interrupted':
            return { word: w.stageInterrupted, tone: 'bad' };
        default:
            return { word: w.stageParked, tone: 'quiet' };
    }
}

/** What the draft is for people: a widget, a skill, a game, a theme. */
function faceWord(draft: DraftView): string {
    if (draft.kind === 'theme' || draft.meta.kind === 'theme') return tr.drafts.faceTheme;
    if (draft.meta.kind === 'game') return tr.drafts.faceGame;
    if (draft.meta.kind === 'skill') return tr.drafts.faceSkill;
    if (draft.meta.kind === 'widget') return tr.drafts.faceWidget;
    return tr.workshop.kindPlugin;
}

/** When the draft was last touched, short for a narrow column: «14:32» today, «вчера», else «16 дек.». */
function when(at: number): string {
    const day = new Date(at);
    if (day.toDateString() === new Date().toDateString()) return clock(day.toISOString());
    if (day.toDateString() === new Date(Date.now() - 86_400_000).toDateString()) return tr.workshop.pick.yesterday;
    return day.toLocaleDateString(locale(), { day: 'numeric', month: 'short' });
}

function Dot({ draft }: { draft: DraftView }) {
    const stage = draftStage(draft);
    return (
        <span class={`k-workshop-stage is-${stage.tone}`} title={stage.word}>
            <i aria-hidden="true" />
        </span>
    );
}

function groupTitle(id: DraftGroupId): string {
    const t = tr.workshop.pick;
    return id === 'now' ? t.now : id === 'installed' ? t.installed : t.parked;
}

/** All the drafts: a search, «Новый черновик», the groups by four with «Ещё N»; a search shows all it finds. */
export function DraftRows({
    drafts,
    open,
    onOpen,
    onNew,
    focus,
}: {
    drafts: DraftView[];
    open: string | null;
    onOpen: (id: string) => void;
    onNew: () => void;
    focus?: boolean;
}) {
    const t = tr.workshop.pick;
    const [query, setQuery] = useState('');
    const [more, setMore] = useState<Set<DraftGroupId>>(new Set());
    const search = useRef<HTMLInputElement>(null);
    useEffect(() => {
        if (focus) search.current?.focus();
    }, [focus]);
    const groups = draftGroups(drafts, query);
    return (
        <div class="wd-list">
            <label class="wd-search">
                <KSearch size={14} />
                <input
                    ref={search}
                    type="search"
                    placeholder={t.search}
                    aria-label={t.search}
                    value={query}
                    onInput={(event) => setQuery(event.currentTarget.value)}
                />
            </label>
            {/* Without a draft open, the middle holds the new draft's buttons. */}
            {open && (
                <button type="button" class="wd-new" onClick={onNew}>
                    <KPlus size={14} />
                    <span>{tr.workshop.ideNew}</span>
                </button>
            )}
            {groups.length === 0 && query && <p class="wd-nothing">{t.nothing}</p>}
            {groups.map((group) => {
                const all = !!query || more.has(group.id);
                const rows = all ? group.drafts : group.drafts.slice(0, FIRST);
                return (
                    <div key={group.id} class="wd-group" role="group" aria-label={groupTitle(group.id)}>
                        <div class="k-ide-cap">
                            <span>
                                {groupTitle(group.id)} <span class="wd-count">{group.drafts.length}</span>
                            </span>
                        </div>
                        {rows.map((draft) => (
                            <button
                                key={draft.id}
                                type="button"
                                class={`wd-row${draft.id === open ? ' is-on' : ''}`}
                                aria-current={draft.id === open ? 'true' : undefined}
                                title={draft.meta.asked || undefined}
                                onClick={() => onOpen(draft.id)}
                            >
                                <Dot draft={draft} />
                                <span class="wd-t">{draft.title ?? draft.id}</span>
                                <span class="wd-when">{when(draft.meta.updated)}</span>
                            </button>
                        ))}
                        {!all && group.drafts.length > FIRST && (
                            <button type="button" class="wd-more" onClick={() => setMore(new Set([...more, group.id]))}>
                                {t.more(group.drafts.length - FIRST)}
                            </button>
                        )}
                    </div>
                );
            })}
        </div>
    );
}

/** The open draft as a button on top; pressed, all the drafts take the place of `children` (its files) until a pick. */
export function DraftPicker({
    drafts,
    open,
    onOpen,
    onNew,
    children,
}: {
    drafts: DraftView[];
    open: string;
    onOpen: (id: string) => void;
    onNew: () => void;
    children: ComponentChildren;
}) {
    const t = tr.workshop.pick;
    const [picking, setPicking] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    const button = useRef<HTMLButtonElement>(null);
    const draft = drafts.find((entry) => entry.id === open);

    // Shut by a press outside the column's list or by Escape, back on the button.
    useEffect(() => {
        if (!picking) return;
        const away = (event: PointerEvent) => {
            if (box.current && !box.current.contains(event.target as Node)) setPicking(false);
        };
        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape') return;
            event.stopPropagation();
            setPicking(false);
            button.current?.focus();
        };
        document.addEventListener('pointerdown', away);
        document.addEventListener('keydown', key, true);
        return () => {
            document.removeEventListener('pointerdown', away);
            document.removeEventListener('keydown', key, true);
        };
    }, [picking]);

    return (
        <div class="wd" ref={box}>
            <button
                ref={button}
                type="button"
                class={`wd-pick${picking ? ' is-open' : ''}`}
                aria-expanded={picking}
                aria-label={t.other}
                title={draft ? `${draft.title ?? draft.id} · ${faceWord(draft)} · ${draftStage(draft).word}` : undefined}
                onClick={() => setPicking(!picking)}
            >
                {draft && <Dot draft={draft} />}
                <span class="wd-pick-t">
                    <b>{draft?.title ?? open}</b>
                    {draft && (
                        <small>
                            {faceWord(draft)} · {draftStage(draft).word}
                        </small>
                    )}
                </span>
                <KChevronDown size={14} />
            </button>
            {picking ? (
                <DraftRows
                    focus
                    drafts={drafts}
                    open={open}
                    onOpen={(id) => {
                        setPicking(false);
                        onOpen(id);
                    }}
                    onNew={() => {
                        setPicking(false);
                        onNew();
                    }}
                />
            ) : (
                children
            )}
        </div>
    );
}
