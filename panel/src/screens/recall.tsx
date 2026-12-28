// «Память» (docs/plans/settings-simple.md; `#/settings/memory`): what the characters remember about the home
// (docs/plans/memory.md, «Управление памятью»). In sight: whether memory is on, the pause, what is new, everything
// known and the wishes. In «Дополнительно»: the night (screens/sleep.tsx), how it remembers, how much is kept and what
// the character sees. Everything known, the wishes and the nights are pages of their own behind their rows; a person or
// a thing of the home and a night open as windows. To look
// needs the right memory.view, to change memory.manage; both are the administrator's by default. Here also the
// desk's widget and the line «Запомнено» under an answer (they keep the desk's look, decision 5 of the plan).
// The file is named recall.tsx: memory.tsx is the card of the speaker's resources (its RAM and space).

import { useEffect, useState } from 'preact/hooks';

import {
    api,
    can,
    problemOf,
    MemoryChange,
    MemoryEntityCard,
    MemoryEntityItem,
    MemoryEntityKind,
    MemoryFact,
    MemoryLink,
    MemoryOverview,
    MemoryPause,
} from '../api';
import { IconMemory } from '../icons';
import { formatDate, formatNumber, locale, tr } from '../i18n';
import { KChat, KDown, KGlobe, KLock, KMemory, KPause, KPin, KPlus, KUser } from '../kit/icons';
import {
    Button,
    ChipButton,
    Chips,
    Input,
    Note,
    Progress,
    Row,
    RowGroup,
    SearchField,
    Section,
    Select,
    SkeletonRows,
    Tile,
    Toggle,
} from '../kit/parts';
import { usePoll } from '../poll';
import { useLinkedItem, usePanel } from '../shell/context';
import { timeAgo } from '../time';
import { ask } from '../ui/confirm';
import { More } from '../kit/more';
import { Sheet } from '../ui/sheet';
import { ChoiceGroup, ChoiceRow } from '../kit/areas/set-home';
import { WidgetSkeleton } from '../ui/widget';
import { assistant, byMode } from '../words';
import { KBox, KDoor, KHome, KPaw } from './char-icons';
import { HowExample } from './how-example';
import { MemoryModelSetting, NightTab, SleepSettings } from './sleep';
import '../kit/areas/set-char.css';

export type MemoryTab = 'overview' | 'house' | 'wishes' | 'night' | 'settings';

const kindTitles = (): Record<MemoryEntityKind, string> => ({
    household: tr.recall.kindHousehold,
    person: tr.recall.kindPerson,
    pet: tr.recall.kindPet,
    room: tr.recall.kindRoom,
    thing: tr.recall.kindThing,
    place: tr.recall.kindPlace,
    org: tr.recall.kindOrg,
    character: tr.recall.kindCharacter,
});

/** The groups of the list «Дом», in order. */
const groups = (): Array<{ title: string; kinds: MemoryEntityKind[] }> => [
    { title: tr.recall.groupPeople, kinds: ['person'] },
    { title: tr.recall.groupPets, kinds: ['pet'] },
    { title: tr.recall.groupRooms, kinds: ['room', 'place', 'org'] },
    { title: tr.recall.groupThings, kinds: ['thing'] },
    { title: tr.recall.groupHousehold, kinds: ['household'] },
    { title: tr.recall.groupCharacters, kinds: ['character'] },
];

/** What a person can add by hand. */
const ADDABLE: MemoryEntityKind[] = ['person', 'pet', 'room', 'place', 'thing', 'org'];

function KindIcon({ kind }: { kind: MemoryEntityKind }) {
    switch (kind) {
        case 'household':
            return <KHome size={16} />;
        case 'pet':
            return <KPaw size={16} />;
        case 'room':
            return <KDoor size={16} />;
        case 'place':
        case 'org':
            return <KGlobe size={16} />;
        case 'thing':
            return <KBox size={16} />;
        default:
            return <KUser size={16} />;
    }
}

/** A person's first letter, the others' kind as an icon: in a row's tile and in a window's round head. */
function EntityMark({ kind, name }: { kind: MemoryEntityKind; name: string }) {
    return kind === 'person' || kind === 'character' ? (
        <span class="k-set-char-letter">{(name.trim()[0] ?? '?').toUpperCase()}</span>
    ) : (
        <KindIcon kind={kind} />
    );
}

function EntityTile({ kind, name }: { kind: MemoryEntityKind; name: string }) {
    return (
        <Tile>
            <EntityMark kind={kind} name={name} />
        </Tile>
    );
}

/** «5 КБ», «1,3 МБ», «8 МБ». */
function size(bytes: number): string {
    if (bytes < 1024 * 1024) return tr.recall.kb(Math.max(1, Math.round(bytes / 1024)));
    const mb = bytes / (1024 * 1024);
    return tr.recall.mb(
        Number.isInteger(mb) || mb >= 10
            ? String(Math.round(mb))
            : formatNumber(mb, { minimumFractionDigits: 1, maximumFractionDigits: 1 }),
    );
}

/** «7:00» by the clock of this browser. */
function clock(iso: string): string {
    return formatDate(new Date(iso), { hour: 'numeric', minute: '2-digit' });
}

/** A character by its id: «alice» is the built-in one, «package:character» by the character's name. */
function characterName(id: string | null, known?: { id: string; title: string }): string {
    if (!id) return '';
    if (id === 'alice') return assistant();
    if (known && known.id === id) return known.title;
    const local = id.includes(':') ? (id.split(':').pop() ?? id) : id;
    return local.charAt(0).toUpperCase() + local.slice(1);
}

/** Where a record came from, in words: «сказано голосом у колонки», «добавлено в пульте». */
function originOf(fact: MemoryFact, stationName: (device: string) => string | null): string {
    const t = tr.recall;
    if (fact.source === 'panel') return t.howPanel;
    if (fact.source === 'reflection') return t.howReflection;
    if (fact.source === 'package') return t.howPackage;
    const how = fact.source === 'voice' ? t.howVoice : fact.source === 'model' ? t.howModel : t.howConversation;
    const station = fact.origin.station ? stationName(fact.origin.station) : null;
    const where =
        fact.origin.channel === 'station'
            ? station
                ? t.whereStationNamed(station)
                : byMode(t.whereStation, '')
            : fact.origin.channel === 'panel'
              ? t.wherePanel
              : fact.origin.channel === 'telegram'
                ? t.whereTelegram
                : '';
    return `${how}${where}`;
}

function whoKnows(fact: MemoryFact): string {
    switch (fact.visibility) {
        case 'person':
            return tr.recall.knowsPerson;
        case 'people':
            return tr.recall.knowsPeople;
        case 'character':
            return tr.recall.knowsCharacter;
        case 'world':
            return tr.recall.knowsWorld;
        default:
            return tr.recall.knowsHouse;
    }
}

function certainty(confidence: number): string {
    return confidence >= 0.95 ? tr.recall.certain : confidence >= 0.7 ? tr.recall.likely : tr.recall.guess;
}

/** The name of a speaker by its device tag, if the panel knows it. */
function useStationName(): (device: string) => string | null {
    const panel = usePanel();
    return (device) => (panel.current?.device === device ? (panel.current?.name ?? null) : null);
}

/** The line under the main switch. */
function stateLine(overview: MemoryOverview | null): string {
    if (!overview) return tr.recall.reading;
    const { state, counts, bytes } = overview;
    if (!state.enabled) return tr.recall.stateOff;
    return [tr.recall.homeRecords(counts.home), tr.recall.aboutSize(size(bytes))].join(' · ');
}

/** The page shown, the person or thing open and the night open, in the address: `#/settings/memory/<page>?e=<id>`, `…/night?n=<id>`. */
function useMemoryPlace(): {
    tab: MemoryTab;
    entity: string | null;
    night: string | null;
    go: (tab: MemoryTab, entity?: string) => void;
    openNight: (id?: string) => void;
} {
    const linked = useLinkedItem('character', 'memory');
    const tab: MemoryTab = linked.item === 'house' || linked.item === 'wishes' || linked.item === 'night' || linked.item === 'settings' ? linked.item : 'overview';
    return {
        tab,
        entity: linked.query.e || null,
        night: linked.query.n || null,
        go: (next, entity) => (next === 'overview' ? linked.close() : linked.open(next, entity ? { e: entity } : {})),
        openNight: (id) => linked.open('night', id ? { n: id } : {}),
    };
}

/** What a page inside «Память» is called; the page itself has none. */
export function memoryInner(item: string | null | undefined): { title: string; lead?: string } | null {
    if (item === 'house') return { title: tr.setPages.known, lead: tr.setPages.knownSub };
    if (item === 'wishes') return { title: tr.recall.tabWishes, lead: tr.recall.wishesLead };
    if (item === 'night') return { title: tr.setPages.nights };
    return null;
}

/** «Память» below its title: the page, or one of the pages behind its rows, with their windows. */
export function MemoryScreen() {
    const panel = usePanel();
    const place = useMemoryPlace();
    const [overview, setOverview] = useState<MemoryOverview | null>(null);
    const [error, setError] = useState<string | null>(null);
    const reread = usePoll({
        every: 30_000,
        version: panel.version,
        read: (signal) =>
            api
                .memory(signal)
                .then((fresh) => {
                    if (signal.aborted) return;
                    setOverview(fresh);
                    setError(null);
                })
                .catch((e) => {
                    if (!signal.aborted) setError(problemOf(e));
                }),
    });
    if (place.tab === 'house')
        return (
            <>
                <EntityList onOpen={(id) => place.go('house', id)} />
                {place.entity && (
                    <EntityWindow key={place.entity} id={place.entity} onClose={() => place.go('house')} onOpen={(id) => place.go('house', id)} />
                )}
            </>
        );
    if (place.tab === 'wishes') return <WishesTab />;
    if (place.tab === 'night')
        return <NightTab night={place.night} onOpen={(id) => place.openNight(id)} onBack={() => place.openNight()} onSettings={() => place.go('settings')} />;
    return (
        <>
            <HowExample kind="memory" />
            <MemoryState overview={overview} error={error} onChanged={reread} />
            {overview ? <RecentSection overview={overview} onChanged={reread} /> : <SkeletonRows rows={4} icon label={tr.recall.reading} />}
            <Section group label={tr.setPages.known}>
                <Row
                    icon={<Tile><KHome size={16} /></Tile>}
                    title={tr.setPages.known}
                    sub={tr.setPages.knownKinds}
                    value={overview ? <span class="k-num">{overview.counts.home}</span> : undefined}
                    onClick={() => place.go('house')}
                />
                <WishesRow onOpen={() => place.go('wishes')} />
            </Section>
            <More id="memory" inside={tr.setPages.moreMemory} open={place.tab === 'settings'}>
                <MemoryMore overview={overview} onChanged={reread} onNights={() => place.openNight()} onNight={(id) => place.openNight(id)} />
            </More>
        </>
    );
}

/** «Пожелания» as a row: how many there are, and the page behind it. */
function WishesRow({ onOpen }: { onOpen: () => void }) {
    const [count, setCount] = useState<number | null>(null);
    useEffect(() => {
        let alive = true;
        api.memoryWishes().then(
            (wishes) => alive && setCount(wishes.length),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, []);
    return (
        <Row
            icon={<Tile><KChat size={16} /></Tile>}
            title={tr.recall.tabWishes}
            sub={tr.setPages.wishesSub}
            value={count === null ? undefined : <span class="k-num">{count}</span>}
            onClick={onOpen}
        />
    );
}

/** On top of every part: whether memory is on, what is in it, the pause. */
function MemoryState({ overview, error, onChanged }: { overview: MemoryOverview | null; error: string | null; onChanged: () => void }) {
    const t = tr.recall;
    const manage = can('memory.manage');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const state = overview?.state;
    const run = (job: () => Promise<unknown>) => {
        setBusy(true);
        setProblem(null);
        job()
            .then(onChanged)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const toggle = async (on: boolean) => {
        if (!on && !(await ask({ title: t.turnOffTitle, text: t.turnOffText, ok: t.turnOffOk }))) return;
        run(() => api.setMemoryState({ enabled: on }));
    };
    const paused = !!state?.paused;
    return (
        <>
            <Section label={t.headLabel} group>
                <Row
                    icon={
                        <Tile>
                            <KMemory size={16} />
                        </Tile>
                    }
                    title={!state ? t.headTitle : state.enabled ? t.headOn : t.headOff}
                    sub={stateLine(overview)}
                    end={
                        // Until the state comes, no switch: it would show «off» for a moment.
                        state ? (
                            <Toggle
                                checked={state.enabled}
                                label={t.headTitle}
                                busy={busy}
                                disabled={!manage}
                                onChange={(on) => void toggle(on)}
                            />
                        ) : undefined
                    }
                />
                {state?.enabled && (
                    <Row
                        icon={
                            <Tile>
                                <KPause size={16} />
                            </Tile>
                        }
                        title={paused ? (state.pausedUntil ? t.pausedUntil(clock(state.pausedUntil)) : t.pausedManual) : t.pause}
                        sub={t.pauseNote}
                        end={
                            manage ? (
                                paused ? (
                                    <Button size="sm" disabled={busy} onClick={() => run(() => api.resumeMemory())}>
                                        {t.resume}
                                    </Button>
                                ) : (
                                    <PauseMenu busy={busy} onPick={(span) => run(() => api.pauseMemory(span))} />
                                )
                            ) : undefined
                        }
                    />
                )}
            </Section>
            {(problem ?? error) && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem ?? error}
                </p>
            )}
        </>
    );
}

/**
 * «Пауза»: for an hour, until the morning or until turned on, the same as «не запоминай» by voice. A small window in
 * the middle with the three spans, like the other questions of the panel, not a list dropped under the button.
 */
function PauseMenu({ busy, onPick }: { busy: boolean; onPick: (span: MemoryPause) => void }) {
    const t = tr.recall;
    const [open, setOpen] = useState(false);
    const [span, setSpan] = useState<MemoryPause>('hour');
    const spans: { id: MemoryPause; title: string }[] = [
        { id: 'hour', title: t.forHour },
        { id: 'morning', title: t.untilMorning },
        { id: 'manual', title: t.untilOn },
    ];
    return (
        <>
            <Button size="sm" disabled={busy} onClick={() => setOpen(true)}>
                {t.pauseButton}
            </Button>
            {open && (
                <Sheet
                    layer="confirm"
                    shape="dialog"
                    title={t.dontRemember}
                    onClose={() => setOpen(false)}
                    footer={
                        <>
                            <Button onClick={() => setOpen(false)}>{t.cancel}</Button>
                            <Button
                                kind="dark"
                                onClick={() => {
                                    setOpen(false);
                                    onPick(span);
                                }}
                            >
                                {t.pauseButton}
                            </Button>
                        </>
                    }
                >
                    <ChoiceGroup label={t.dontRemember}>
                        {spans.map((entry) => (
                            <ChoiceRow key={entry.id} checked={span === entry.id} title={entry.title} onPick={() => setSpan(entry.id)} />
                        ))}
                    </ChoiceGroup>
                </Sheet>
            )}
        </>
    );
}

/** «Новое» shows this many; «Показать все» opens the rest right there. */
const NEW_SHOWN = 3;

/** «Новое»: the latest records, what and who said it, where and when; each has «Отменить». */
function RecentSection({ overview, onChanged }: { overview: MemoryOverview; onChanged: () => void }) {
    const t = tr.recall;
    const stationName = useStationName();
    const manage = can('memory.manage');
    const [problem, setProblem] = useState<string | null>(null);
    const [all, setAll] = useState(false);
    const undo = (changeId: string) => {
        setProblem(null);
        api.undoMemoryChange(changeId)
            .then(onChanged)
            .catch((e) => setProblem(problemOf(e)));
    };
    return (
        <Section
            title={t.newTitle}
            aside={
                overview.recent.length > NEW_SHOWN && !all ? (
                    <button type="button" class="k-set-char-link" onClick={() => setAll(true)}>
                        {tr.setPages.showAll(overview.recent.length)}
                    </button>
                ) : undefined
            }
        >
            {overview.recent.length === 0 ? (
                <Note>{byMode(t.emptyStation, t.emptyComputer)}</Note>
            ) : (
                <RowGroup>
                    {overview.recent.slice(0, all ? undefined : NEW_SHOWN).map((item) => {
                        const about =
                            item.layer === 'personal'
                                ? t.personal(characterName(item.visibilityOwner))
                                : item.subjectKind === 'household'
                                  ? t.house
                                  : item.subjectName;
                        const meta = [about, originOf(item, stationName), timeAgo(item.createdAt), item.validTo ? t.closed : null]
                            .filter(Boolean)
                            .join(' · ');
                        return (
                            <Row
                                key={item.id}
                                title={<span class={item.validTo ? 'k-set-char-closed' : undefined}>{item.text}</span>}
                                sub={meta}
                                end={
                                    manage && item.changeId && !item.validTo ? (
                                        <Button size="sm" kind="ghost" onClick={() => undo(item.changeId!)}>
                                            {t.undo}
                                        </Button>
                                    ) : undefined
                                }
                            />
                        );
                    })}
                </RowGroup>
            )}
            {problem && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem}
                </p>
            )}
        </Section>
    );
}

/** «Глазами персонажа»: exactly what always stands in the prompt of the one who answers. */
function EyesSection({ overview }: { overview: MemoryOverview }) {
    const t = tr.recall;
    const { eyes } = overview;
    const share = Math.min(100, Math.round((eyes.tokens / Math.max(1, eyes.maxTokens)) * 100));
    return (
        <Section title={t.eyesTitle} aside={characterName(eyes.character.id, eyes.character)}>
            <p class="k-sub k-set-char-hint">{t.eyesAbout}</p>
            {eyes.items.length === 0 ? (
                <Note>{t.eyesEmpty}</Note>
            ) : (
                <RowGroup>
                    {eyes.items.map((item) => (
                        <Row
                            key={item.id}
                            compact
                            icon={<Tile>{item.pinned ? <KPin size={16} /> : <span class="k-set-char-mark" aria-hidden="true" />}</Tile>}
                            title={item.text}
                            sub={item.pinned ? t.eyesPinned : item.layer === 'personal' ? t.layerPersonal : undefined}
                        />
                    ))}
                </RowGroup>
            )}
            <Progress value={share} label={t.eyesPercent(share)} />
            <p class="k-small k-set-char-hint">{t.eyesCount(eyes.items.length, eyes.maxItems, eyes.tokens, eyes.maxTokens)}</p>
        </Section>
    );
}

/** «Дом»: people, pets, rooms and places; a press opens the card. */
function EntityList({ onOpen }: { onOpen: (id: string) => void }) {
    const t = tr.recall;
    const panel = usePanel();
    const manage = can('memory.manage');
    const [list, setList] = useState<MemoryEntityItem[] | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [query, setQuery] = useState('');
    const [adding, setAdding] = useState(false);
    const reread = usePoll({
        every: 60_000,
        version: panel.version,
        read: (signal) =>
            api
                .memoryEntities(signal)
                .then((fresh) => {
                    if (!signal.aborted) {
                        setList(fresh);
                        setError(null);
                    }
                })
                .catch((e) => {
                    if (!signal.aborted) setError(problemOf(e));
                }),
    });
    const q = query.trim().toLowerCase().replace(/ё/g, 'е');
    const found = (list ?? []).filter(
        (entity) =>
            !q || [entity.name, ...entity.aliases, entity.note ?? ''].some((text) => text.toLowerCase().replace(/ё/g, 'е').includes(q)),
    );
    const empty = !!list && (list.length === 0 || (list.length === 1 && list[0].kind === 'household' && list[0].facts === 0));
    const shown = groups()
        .map((group) => ({
            group,
            members: found.filter((entity) => group.kinds.includes(entity.kind) && (entity.kind !== 'household' || entity.facts > 0)),
        }))
        .filter((entry) => entry.members.length > 0);
    return (
        <>
            <Section
                title={t.houseTitle}
                aside={
                    manage &&
                    !adding && (
                        <Button size="sm" kind="ghost" icon={<KPlus size={16} />} onClick={() => setAdding(true)}>
                            {t.add}
                        </Button>
                    )
                }
            >
                {adding && (
                    <AddEntity
                        onDone={(id) => {
                            setAdding(false);
                            reread();
                            if (id) onOpen(id);
                        }}
                    />
                )}
                {!empty && <SearchField value={query} onInput={setQuery} placeholder={t.searchHouse} />}
                {error && (
                    <p class="k-small k-set-char-error" role="alert">
                        {error}
                    </p>
                )}
                {!list ? (
                    <SkeletonRows rows={3} icon label={t.reading} />
                ) : empty ? (
                    <Note>{byMode(t.houseEmptyStation, t.houseEmptyComputer)}</Note>
                ) : null}
                {list && !empty && q && shown.length === 0 && <p class="k-sub k-set-char-hint">{t.nothingFound}</p>}
            </Section>
            {!empty &&
                shown.map(({ group, members }) => (
                    <Section key={group.title} title={group.title}>
                        <RowGroup>
                            {members.map((entity) => (
                                <Row
                                    key={entity.id}
                                    icon={<EntityTile kind={entity.kind} name={entity.name} />}
                                    title={entity.name}
                                    sub={entity.aliases.length ? entity.aliases.join(', ') : (entity.note ?? kindTitles()[entity.kind])}
                                    value={<span class="k-num">{entity.facts}</span>}
                                    onClick={() => onOpen(entity.id)}
                                />
                            ))}
                        </RowGroup>
                    </Section>
                ))}
        </>
    );
}

function AddEntity({ onDone }: { onDone: (id?: string) => void }) {
    const t = tr.recall;
    const [kind, setKind] = useState<MemoryEntityKind>('person');
    const [name, setName] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const add = (event: Event) => {
        event.preventDefault();
        if (!name.trim()) return;
        setBusy(true);
        api.addMemoryEntity(kind, name.trim())
            .then((entity) => onDone(entity.id))
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <form class="k-set-char-form" onSubmit={add}>
            <div class="k-set-char-fields">
                <Select
                    class="k-set-char-kind"
                    aria-label={t.whoIsIt}
                    value={kind}
                    onChange={(event) => setKind((event.currentTarget as HTMLSelectElement).value as MemoryEntityKind)}
                >
                    {ADDABLE.map((value) => (
                        <option key={value} value={value}>
                            {kindTitles()[value]}
                        </option>
                    ))}
                </Select>
                <Input
                    placeholder={t.namePlaceholder}
                    aria-label={t.nameLabel}
                    value={name}
                    autoFocus
                    onInput={(event) => setName(event.currentTarget.value)}
                />
            </div>
            <div class="k-set-char-actions">
                <Button kind="dark" type="submit" busy={busy} disabled={!name.trim()}>
                    {t.add}
                </Button>
                <Button kind="ghost" onClick={() => onDone()}>
                    {t.cancel}
                </Button>
            </div>
            {problem && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem}
                </p>
            )}
        </form>
    );
}

/** The card of a person or a thing as a window: other names, what is true now, the links «who with whom», the history. */
function EntityWindow({ id, onClose, onOpen }: { id: string; onClose: () => void; onOpen: (id: string) => void }) {
    const t = tr.recall;
    const panel = usePanel();
    const manage = can('memory.manage');
    const [card, setCard] = useState<MemoryEntityCard | null>(null);
    const [others, setOthers] = useState<MemoryEntityItem[]>([]);
    const [error, setError] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const [merging, setMerging] = useState(false);
    const reread = usePoll({
        deps: [id],
        every: 60_000,
        version: panel.version,
        read: (signal) =>
            api
                .memoryEntity(id, signal)
                .then((fresh) => {
                    if (!signal.aborted) {
                        setCard(fresh);
                        setError(null);
                    }
                })
                .catch((e) => {
                    if (!signal.aborted) setError(problemOf(e));
                }),
    });
    useEffect(() => {
        if (!merging) return;
        const control = new AbortController();
        api.memoryEntities(control.signal)
            .then(setOthers)
            .catch(() => setOthers([]));
        return () => control.abort();
    }, [merging]);
    const act = (job: () => Promise<unknown>, after?: () => void) => {
        setError(null);
        job()
            .then(() => (after ? after() : reread()))
            .catch((e) => setError(problemOf(e)));
    };
    const entity = card?.entity;
    const household = entity?.kind === 'household';
    const remove = async () => {
        if (!entity) return;
        if (await ask({ title: t.eraseTitle(entity.name), text: t.eraseText, ok: t.eraseOk, danger: true }))
            act(() => api.deleteMemoryEntity(entity.id), onClose);
    };
    const merge = async (other: MemoryEntityItem) => {
        if (!entity) return;
        if (await ask({ title: t.mergeTitle(other.name, entity.name), text: t.mergeText(other.name), ok: t.mergeOk }))
            act(
                () => api.mergeMemoryEntity(other.id, entity.id),
                () => {
                    setMerging(false);
                    reread();
                },
            );
    };
    return (
        <Sheet
            title={entity?.name ?? t.entityTitle}
            about={entity ? kindTitles()[entity.kind] : undefined}
            icon={entity ? <EntityMark kind={entity.kind} name={entity.name} /> : undefined}
            menu={
                manage && entity && !household
                    ? [
                          { label: merging ? t.mergeCancel : t.mergeWith, act: () => setMerging(!merging) },
                          { label: t.eraseOk, danger: true, act: () => void remove() },
                      ]
                    : undefined
            }
            onClose={onClose}
        >
            {!card || !entity ? (
                error ? (
                    <Note tone="danger">{error}</Note>
                ) : (
                    <SkeletonRows rows={3} label={t.reading} />
                )
            ) : (
                <>
                    {!household && <Aliases card={card} manage={manage} onChanged={reread} />}
                    {merging && (
                        <Section title={t.mergeAsk}>
                            <Chips label={t.mergeAsk}>
                                {others
                                    .filter((other) => other.id !== entity.id && other.kind !== 'household')
                                    .map((other) => (
                                        <ChipButton key={other.id} onClick={() => void merge(other)}>
                                            {other.name}
                                        </ChipButton>
                                    ))}
                            </Chips>
                        </Section>
                    )}
                    {error && (
                        <p class="k-small k-set-char-error" role="alert">
                            {error}
                        </p>
                    )}
                    <Section
                        title={t.now}
                        aside={
                            manage &&
                            !adding && (
                                <Button size="sm" kind="ghost" icon={<KPlus size={16} />} onClick={() => setAdding(true)}>
                                    {t.fact}
                                </Button>
                            )
                        }
                    >
                        {adding && (
                            <AddFact
                                subjectId={entity.id}
                                onDone={() => {
                                    setAdding(false);
                                    reread();
                                }}
                            />
                        )}
                        {card.current.length === 0 ? (
                            <Note>{t.nothingKnown}</Note>
                        ) : (
                            <div class="k-group">
                                {card.current.map((fact) => (
                                    <FactRow key={fact.id} fact={fact} manage={manage} onAct={act} />
                                ))}
                            </div>
                        )}
                    </Section>
                    {card.links.length > 0 && (
                        <Section title={t.links}>
                            <LinksGraph name={entity.name} links={card.links} onOpen={onOpen} />
                            <Chips label={t.links}>
                                {card.links.map((link) => (
                                    <ChipButton key={link.factId} onClick={() => onOpen(link.otherId)}>
                                        <span class={link.closed ? 'k-set-char-closed' : undefined}>
                                            {link.relation ? t.linkTo(link.relation, link.otherName) : link.otherName}
                                        </span>
                                    </ChipButton>
                                ))}
                            </Chips>
                        </Section>
                    )}
                    {card.closed.length > 0 && (
                        <Section title={t.history} group>
                            {card.closed.map((fact) => (
                                <Row
                                    key={fact.id}
                                    title={<span class="k-set-char-closed">{fact.text}</span>}
                                    sub={[
                                        t.until(fact.validTo ? new Date(fact.validTo).toLocaleDateString(locale()) : t.unknownDate),
                                        fact.closedReason,
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                    end={
                                        manage ? (
                                            <Button size="sm" kind="ghost" onClick={() => act(() => api.reopenMemoryFact(fact.id))}>
                                                {t.restore}
                                            </Button>
                                        ) : undefined
                                    }
                                />
                            ))}
                        </Section>
                    )}
                </>
            )}
        </Sheet>
    );
}

/** Other names: «Мария», «сестра Пети»; by them a character knows who is meant. */
function Aliases({ card, manage, onChanged }: { card: MemoryEntityCard; manage: boolean; onChanged: () => void }) {
    const t = tr.recall;
    const [adding, setAdding] = useState(false);
    const [name, setName] = useState('');
    const [problem, setProblem] = useState<string | null>(null);
    const save = (aliases: string[]) => {
        setProblem(null);
        api.updateMemoryEntity(card.entity.id, { aliases })
            .then(() => {
                setAdding(false);
                setName('');
                onChanged();
            })
            .catch((e) => setProblem(problemOf(e)));
    };
    const { aliases } = card.entity;
    if (!manage && aliases.length === 0) return null;
    return (
        <Section title={t.otherNames}>
            <div class="k-chips" role="group" aria-label={t.otherNames}>
                {aliases.map((alias) => (
                    <span key={alias} class="k-set-char-alias">
                        {alias}
                        {manage && (
                            <button
                                type="button"
                                aria-label={t.removeName(alias)}
                                onClick={() => save(aliases.filter((other) => other !== alias))}
                            >
                                ×
                            </button>
                        )}
                    </span>
                ))}
                {manage && !adding && (
                    <ChipButton onClick={() => setAdding(true)} icon={<KPlus size={16} />}>
                        {t.plusName}
                    </ChipButton>
                )}
            </div>
            {manage && adding && (
                <form
                    class="k-set-char-inline"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (name.trim()) save([...aliases, name.trim()]);
                    }}
                >
                    <Input
                        placeholder={t.otherName}
                        aria-label={t.otherName}
                        value={name}
                        autoFocus
                        onInput={(event) => setName(event.currentTarget.value)}
                    />
                    <Button type="submit" disabled={!name.trim()}>
                        {t.add}
                    </Button>
                    <Button kind="ghost" onClick={() => setAdding(false)}>
                        {t.cancel}
                    </Button>
                </form>
            )}
            {problem && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem}
                </p>
            )}
        </Section>
    );
}

function AddFact({ subjectId, onDone }: { subjectId: string; onDone: () => void }) {
    const t = tr.recall;
    const [text, setText] = useState('');
    const [pinned, setPinned] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const add = (event: Event) => {
        event.preventDefault();
        if (!text.trim()) return;
        setBusy(true);
        api.addMemoryFact(subjectId, text.trim(), pinned)
            .then(onDone)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <form class="k-set-char-form" onSubmit={add}>
            <Input
                placeholder={t.factPlaceholder}
                aria-label={t.fact}
                value={text}
                autoFocus
                onInput={(event) => setText(event.currentTarget.value)}
            />
            <div class="k-set-char-toggle-line">
                <span class="k-sub">{t.alwaysInPrompt}</span>
                <Toggle checked={pinned} label={t.alwaysInPrompt} onChange={setPinned} />
            </div>
            <div class="k-set-char-actions">
                <Button kind="dark" type="submit" busy={busy} disabled={!text.trim()}>
                    {t.remember}
                </Button>
                <Button kind="ghost" onClick={onDone}>
                    {t.cancel}
                </Button>
            </div>
            {problem && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem}
                </p>
            )}
        </form>
    );
}

/**
 * «Пожелания» (docs/plans/always-on.md, section 9): what the person wants of the home's helpers, how and when to tell
 * them things. Read at every background wake: a timer, a watch, an agent's own task. Said by voice («Запомни, что я
 * хочу, чтобы…») or written here. A wish is a record of memory like any other: a press shows where it came from.
 */
function WishesTab() {
    const t = tr.recall;
    const manage = can('memory.manage');
    const [wishes, setWishes] = useState<MemoryFact[] | null>(null);
    const [adding, setAdding] = useState(false);
    const [text, setText] = useState('');
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const reread = () => {
        api.memoryWishes()
            .then(setWishes)
            .catch((e) => setError(problemOf(e)));
    };
    useEffect(reread, []);
    const act = (job: () => Promise<unknown>) => {
        setError(null);
        job()
            .then(reread)
            .catch((e) => setError(problemOf(e)));
    };
    const add = (event: Event) => {
        event.preventDefault();
        if (!text.trim()) return;
        setBusy(true);
        setError(null);
        api.addMemoryWish(text.trim())
            .then(() => {
                setText('');
                setAdding(false);
                reread();
            })
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    return (
        <Section
            aside={
                manage &&
                !adding && (
                    <Button size="sm" kind="ghost" icon={<KPlus size={16} />} onClick={() => setAdding(true)}>
                        {t.wish}
                    </Button>
                )
            }
        >
            {adding && (
                <form class="k-set-char-form" onSubmit={add}>
                    <Input placeholder={t.wishPlaceholder} aria-label={t.wish} value={text} autoFocus onInput={(event) => setText(event.currentTarget.value)} />
                    <div class="k-set-char-actions">
                        <Button kind="dark" type="submit" busy={busy} disabled={!text.trim()}>
                            {t.wishAdd}
                        </Button>
                        <Button kind="ghost" onClick={() => setAdding(false)}>
                            {t.cancel}
                        </Button>
                    </div>
                </form>
            )}
            {wishes === null && !error && <SkeletonRows rows={2} label={t.reading} />}
            {wishes !== null && wishes.length === 0 && <Note>{t.wishesEmpty}</Note>}
            {wishes !== null && wishes.length > 0 && (
                <div class="k-group">
                    {wishes.map((wish) => (
                        <FactRow key={wish.id} fact={wish} manage={manage} onAct={act} />
                    ))}
                </div>
            )}
            {error && (
                <p class="k-small k-set-char-error" role="alert">
                    {error}
                </p>
            )}
        </Section>
    );
}

/** A fact: a press shows where it came from, who knows it, and what to do with it. */
function FactRow({ fact, manage, onAct }: { fact: MemoryFact; manage: boolean; onAct: (job: () => Promise<unknown>) => void }) {
    const t = tr.recall;
    const stationName = useStationName();
    const [open, setOpen] = useState(false);
    const [editing, setEditing] = useState(false);
    const [text, setText] = useState(fact.text);
    const erase = async () => {
        if (await ask({ title: t.eraseFactTitle, text: t.eraseFactText(fact.text), ok: t.eraseOk, danger: true }))
            onAct(() => api.eraseMemoryFact(fact.id));
    };
    if (editing)
        return (
            <div class="k-set-char-fact">
                <form
                    class="k-set-char-form is-flat"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (!text.trim()) return;
                        setEditing(false);
                        onAct(() => api.updateMemoryFact(fact.id, { text: text.trim() }));
                    }}
                >
                    <Input aria-label={t.fact} value={text} autoFocus onInput={(event) => setText(event.currentTarget.value)} />
                    <div class="k-set-char-actions">
                        <Button kind="dark" type="submit" disabled={!text.trim()}>
                            {t.save}
                        </Button>
                        <Button
                            kind="ghost"
                            onClick={() => {
                                setEditing(false);
                                setText(fact.text);
                            }}
                        >
                            {t.cancel}
                        </Button>
                    </div>
                </form>
            </div>
        );
    const said =
        fact.origin.saidByKind === 'household'
            ? byMode(t.saidHouseStation, t.saidHouseComputer)
            : fact.origin.saidByKind === 'user'
              ? t.saidUser
              : fact.origin.saidByKind === 'contact'
                ? t.saidContact
                : t.saidGateway;
    return (
        <div class="k-set-char-fact">
            <button type="button" class="k-row k-row-link" aria-expanded={open} onClick={() => setOpen(!open)}>
                <span class="k-row-main">
                    <span class="k-row-t">
                        {fact.pinned && <KPin size={14} class="k-set-char-pin" />}
                        {fact.text}
                    </span>
                    <span class="k-row-s">
                        {[
                            originOf(fact, stationName),
                            timeAgo(fact.createdAt),
                            fact.kind === 'insight' ? t.insight : null,
                            fact.how === 'guessed' ? t.guessMark : null,
                        ]
                            .filter(Boolean)
                            .join(' · ')}
                    </span>
                </span>
                <KDown size={16} class="k-row-chev k-set-char-disc" />
            </button>
            {open && (
                <div class="k-set-char-more">
                    <dl class="k-set-char-kv">
                        <dt>{t.certainty}</dt>
                        <dd>{certainty(fact.confidence)}</dd>
                        <dt>{t.whoKnows}</dt>
                        <dd>
                            {whoKnows(fact)}
                            {fact.origin.heardBy ? t.heardBy(characterName(fact.origin.heardBy)) : ''}
                        </dd>
                        <dt>{t.whoSaid}</dt>
                        <dd>{said}</dd>
                        <dt>{t.inPrompt}</dt>
                        <dd>{fact.pinned ? t.pinnedAlways : t.byImportance}</dd>
                    </dl>
                    {manage && (
                        <div class="k-chips">
                            {fact.how === 'guessed' && (
                                <Button size="sm" title={t.confirmAbout} onClick={() => onAct(() => api.confirmMemoryFact(fact.id))}>
                                    {t.confirm}
                                </Button>
                            )}
                            <Button size="sm" onClick={() => setEditing(true)}>
                                {t.fix}
                            </Button>
                            <Button
                                size="sm"
                                icon={<KPin size={14} />}
                                onClick={() => onAct(() => api.updateMemoryFact(fact.id, { pinned: !fact.pinned }))}
                            >
                                {fact.pinned ? t.unpin : t.pin}
                            </Button>
                            <Button size="sm" onClick={() => onAct(() => api.closeMemoryFact(fact.id))}>
                                {t.noLongerTrue}
                            </Button>
                            <Button size="sm" kind="ghost" class="k-set-char-red" onClick={() => void erase()}>
                                {t.eraseOk}
                            </Button>
                        </div>
                    )}
                </div>
            )}
        </div>
    );
}

/** «Кто с кем»: the person in the middle, the linked ones around; a link no longer true is dashed. */
function LinksGraph({ name, links, onOpen }: { name: string; links: MemoryLink[]; onOpen: (id: string) => void }) {
    const shown = links.slice(0, 8);
    const width = 360;
    const height = 220;
    const [cx, cy] = [width / 2, height / 2];
    const nodes = shown.map((link, at) => {
        const angle = (2 * Math.PI * at) / shown.length - Math.PI / 2;
        return { link, x: cx + 128 * Math.cos(angle), y: cy + 76 * Math.sin(angle) };
    });
    const pill = (text: string) => Math.min(120, 18 + text.length * 7);
    return (
        <svg class="k-set-char-graph" viewBox={`0 0 ${width} ${height}`} aria-hidden="true">
            {nodes.map(({ link, x, y }) => (
                <line key={`l-${link.factId}`} x1={cx} y1={cy} x2={x} y2={y} class={link.closed ? 'is-line is-closed' : 'is-line'} />
            ))}
            {nodes.map(({ link, x, y }) =>
                link.relation ? (
                    <text key={`r-${link.factId}`} x={(cx + x) / 2} y={(cy + y) / 2 - 3} class="is-rel" text-anchor="middle">
                        {link.relation.length > 14 ? `${link.relation.slice(0, 13)}…` : link.relation}
                    </text>
                ) : null,
            )}
            {nodes.map(({ link, x, y }) => {
                const label = link.otherName.length > 15 ? `${link.otherName.slice(0, 14)}…` : link.otherName;
                const w = pill(label);
                return (
                    <g key={`n-${link.factId}`} class={link.closed ? 'is-node is-closed' : 'is-node'} onClick={() => onOpen(link.otherId)}>
                        <rect x={x - w / 2} y={y - 12} width={w} height={24} rx={12} />
                        <text x={x} y={y + 4} text-anchor="middle">
                            {label}
                        </text>
                    </g>
                );
            })}
            <circle cx={cx} cy={cy} r={28} class="is-center" />
            <text x={cx} y={cy + 4} text-anchor="middle" class="is-center-text">
                {name.length > 9 ? `${name.slice(0, 8)}…` : name}
            </text>
        </svg>
    );
}

/** «Дополнительно»: the night, how it remembers, how much is kept, what always stands in the prompt and what leaves the home. */
function MemoryMore({
    overview,
    onChanged,
    onNights,
    onNight,
}: {
    overview: MemoryOverview | null;
    onChanged: () => void;
    onNights: () => void;
    onNight: (id: string) => void;
}) {
    const t = tr.recall;
    const manage = can('memory.manage');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const state = overview?.state;
    const set = (change: { inPassing?: boolean }) => {
        setBusy(true);
        setProblem(null);
        api.setMemoryState(change)
            .then(onChanged)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };
    const share = overview ? Math.min(100, Math.round((overview.bytes / Math.max(1, overview.limitBytes)) * 1000) / 10) : 0;
    return (
        <>
            <SleepSettings onNight={onNight}>
                <Row title={tr.setPages.nights} sub={tr.setPages.nightsSub} onClick={onNights} />
            </SleepSettings>
            <Section title={t.howTitle} group>
                <Row
                    title={t.inPassing}
                    sub={t.inPassingAbout}
                    end={
                        <Toggle
                            checked={!!state?.inPassing}
                            label={t.inPassing}
                            busy={busy}
                            disabled={!manage || !state || !state.enabled}
                            onChange={(on) => set({ inPassing: on })}
                        />
                    }
                />
                <MemoryModelSetting />
            </Section>
            {problem && (
                <p class="k-small k-set-char-error" role="alert">
                    {problem}
                </p>
            )}
            {!manage && <p class="k-small k-set-char-hint">{t.needRight}</p>}
            <Section title={t.keepTitle} group>
                <Row title={t.keepTalks} sub={t.keepTalksAbout} value={overview ? <span class="k-num">{overview.counts.episodes}</span> : undefined} />
                <Row title={t.statPersonal} sub={t.statPersonalAbout} value={overview ? <span class="k-num">{overview.counts.personal}</span> : undefined} />
                <div class="k-set-char-stack">
                    <span class="k-set-char-line">
                        <span class="k-row-t">{t.keepSpace}</span>
                        {overview && <span class="k-row-value">{t.usedOf(size(overview.bytes), size(overview.limitBytes))}</span>}
                    </span>
                    {overview && <Progress value={Math.max(share, overview.bytes > 0 ? 1 : 0)} label={t.usedPercent(formatNumber(share))} />}
                    <span class="k-row-s">{t.keepSpaceAbout(overview ? size(overview.limitBytes) : t.mb('8'))}</span>
                </div>
                <Row title={t.keepWho} sub={t.keepWhoAbout} />
            </Section>
            {overview && <EyesSection overview={overview} />}
            <Section title={t.outTitle}>
                <Note>{t.outText}</Note>
                <Note icon={<KLock size={16} />}>{t.voiceLock}</Note>
            </Section>
        </>
    );
}

/** The desk's widget: whether memory works and what is new in it. A press opens «Память». People put it on the desk themselves. */
export function MemoryWidget() {
    const panel = usePanel();
    const [overview, setOverview] = useState<MemoryOverview | null>(null);
    usePoll({
        every: 60_000,
        version: panel.version,
        read: (signal) =>
            api
                .memory(signal)
                .then((fresh) => {
                    if (!signal.aborted) setOverview(fresh);
                })
                .catch(() => {}),
    });
    if (!overview) return <WidgetSkeleton parts={['rows']} />;
    const { state, counts, recent } = overview;
    const latest = recent.find((item) => !item.validTo);
    return (
        <div class="w-rows">
            <button class="w-row w-row-btn" onClick={() => panel.go('character', 'memory', 'overview')}>
                <span class={`w-dot ${state.enabled && !state.paused ? 'w-dot-own' : 'w-dot-off'}`} aria-hidden="true" />
                <span class="w-text">
                    {!state.enabled
                        ? tr.recall.widgetOff
                        : state.paused
                          ? state.pausedUntil
                              ? tr.recall.widgetPausedUntil(clock(state.pausedUntil))
                              : tr.recall.widgetPaused
                          : tr.recall.widgetOn}
                </span>
                <span class="w-cap">{tr.recall.widgetRecords(counts.home)}</span>
            </button>
            {latest && (
                <button class="w-row w-row-btn w-row-col" onClick={() => panel.go('character', 'memory', 'overview')}>
                    <span class="w-cap">{tr.recall.widgetNew(timeAgo(latest.createdAt))}</span>
                    <span class="w-text">{latest.text}</span>
                </button>
            )}
        </div>
    );
}

/**
 * Under the speaker's answer on the desk: «Запомнено: … · Отменить», two minutes after a character remembered
 * something by voice or in passing. A mistake is seen at once, without going to the page; what was added in the panel
 * the person sees anyway. It keeps the desk's look (decision 5 of the plan).
 */
export function RememberedLine() {
    const panel = usePanel();
    const [change, setChange] = useState<MemoryChange | null>(null);
    const [gone, setGone] = useState<string | null>(null);
    const [now, setNow] = useState(() => Date.now());
    const allowed = can('memory.view');
    useEffect(() => {
        if (!allowed) return;
        const control = new AbortController();
        api.memoryChanges(1, control.signal)
            .then((list) => setChange(list[0] ?? null))
            .catch(() => {});
        return () => control.abort();
    }, [panel.version, allowed]);
    useEffect(() => {
        const timer = window.setInterval(() => setNow(Date.now()), 15_000);
        return () => window.clearInterval(timer);
    }, []);
    if (!change || change.action !== 'add' || change.target !== 'fact' || change.undoneAt || change.actorKind === 'user') return null;
    if (gone === change.id || !change.summary || now - Date.parse(change.at) > 120_000) return null;
    const undo = () =>
        api
            .undoMemoryChange(change.id)
            .then(() => setGone(change.id))
            .catch(() => setGone(change.id));
    return (
        <div class="rc-remembered" role="status">
            <IconMemory size={14} />
            <span class="min-w-0 rc-ellipsis">{tr.recall.remembered(change.summary)}</span>
            {can('memory.manage') && (
                <button class="rc-link" onClick={() => void undo()}>
                    {tr.recall.undo}
                </button>
            )}
        </div>
    );
}
