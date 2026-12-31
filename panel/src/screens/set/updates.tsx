// «Обновления» (docs/plans/hub-and-devices.md, stage 6; boards `Upd`, `UpdGo`, `UpdOk`, `UpdBad`, `PhUpd`): the card says
// what there is and has the one button, the list has every device with DuoWave in the order they are updated. A home with
// one device has the card alone. Which card it is and the list for an older hub: home-updates.ts.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, can } from '../../api';
import type { HomeUpdateDevice, HomeUpdates } from '../../api';
import { useNarrow } from '../../chat/state';
import { pairOf } from '../../device-word';
import { useHome } from '../../home-devices';
import { type UpdatesCard, cardOf, giverOf, inTurn, leftOf, sleeperOf } from '../../home-updates';
import { formatDate, tr } from '../../i18n';
import { KSpeakerPill } from '../../kit/areas/set-home';
import { KCheck, KChevron, KComputer, KRefresh, KWarn } from '../../kit/icons';
import { More } from '../../kit/more';
import { Button, Note, Progress, Row, Section, SkeletonRows, Tile, Toggle } from '../../kit/parts';
import { inPhoneApp } from '../../phone-app';
import { usePanel } from '../../shell/context';
import { clock } from '../../time';
import { ask } from '../../ui/confirm';
import { Sheet } from '../../ui/sheet';
import { callOffUpdates, checkHomeUpdates, pressed, readHomeUpdates, setSpeakerAuto, updateHome, useUpdatesPage } from '../../updates';
import { sentence } from '../../voice/talk-key';
import { KMoon } from '../char-icons';
import { WatchWidget } from '../desk-widgets';
import { deviceIcon } from '../device-parts';
import { doingLine, rowName, rowNames, wordOfRow } from '../updates-words';
import { SetPage } from './page';
import '../../kit/areas/set-updates.css';

/** On a Турбо's own panel the speaker this computer updates comes first, and below it is this computer's own part. */
export function UpdatesSetPage() {
    const { role } = usePanel();
    const { several } = useHome();
    if (role.role !== 'helper' || !role.station || !can('station.view'))
        return (
            <SetPage id="updates" lead={several ? tr.updates.lead : undefined}>
                <HomeUpdatesPart />
            </SetPage>
        );
    return (
        <SetPage id="updates">
            <Section title={role.station.name ? tr.core.tabStation(role.station.name) : tr.core.tabStationNoName}>
                <p class="k-sub">{tr.places.stationUpdatesLead}</p>
                <WatchWidget />
            </Section>
            <Section title={tr.core.tabThisComputer}>
                <HomeUpdatesPart />
            </Section>
        </SetPage>
    );
}

function HomeUpdatesPart() {
    const t = tr.updates;
    const { view, checking, problem } = useUpdatesPage();
    const { several } = useHome();
    const [notes, setNotes] = useState(false);
    if (!view) return <SkeletonRows rows={3} icon label={t.checking} />;
    const card = cardOf(view);
    const single = !several && view.devices.length < 2;
    const said = view.devices.filter((row) => row.state === 'new' && row.why);
    return (
        <>
            <Card view={view} card={card} single={single} checking={checking} onNotes={view.notes ? () => setNotes(true) : undefined} />
            {problem && <Note tone="danger">{problem}</Note>}
            {said.map((row) => (
                <Note key={row.id} tone="danger">
                    {row.why}
                </Note>
            ))}
            {!single && <Devices view={view} card={card} />}
            <Foot view={view} card={card} single={single} />
            {card !== 'going' && <Extra view={view} card={card} onNotes={view.notes && card === 'fresh' ? () => setNotes(true) : undefined} />}
            {notes && <NotesWindow view={view} onClose={() => setNotes(false)} />}
        </>
    );
}

/** What is new in the version on offer, else in the one the home has. */
export function NotesWindow({ view, onClose }: { view: HomeUpdates; onClose: () => void }) {
    const t = tr.updates;
    return (
        <Sheet title={view.version ? t.whatsNewIn(view.version) : t.whatsNewHere} meta={view.date && formatDate(view.date, { day: 'numeric', month: 'long', year: 'numeric' })} onClose={onClose}>
            <p class="k-text k-upd-notes">{view.notes}</p>
        </Sheet>
    );
}

// ─── The card ────────────────────────────────────────────────────

const TILES: Record<UpdatesCard, [string, typeof KRefresh]> = {
    going: ['is-on', KRefresh],
    asleep: ['is-waits', KMoon],
    failed: ['is-waits', KWarn],
    new: ['is-new', KRefresh],
    hand: ['is-new', KRefresh],
    fresh: ['is-on', KCheck],
    unread: ['is-waits', KRefresh],
};

/** «Проверено сегодня в 14:20». */
function checkedWords(at: string): string {
    const t = tr.updates;
    const date = new Date(at);
    if (date.toDateString() === new Date().toDateString()) return t.checkedToday(clock(at));
    if (date.toDateString() === new Date(Date.now() - 86_400_000).toDateString()) return t.checkedYesterday(clock(at));
    return t.checkedOn(formatDate(date, { day: 'numeric', month: 'long' }), clock(at));
}

function Card({ view, card, single, checking, onNotes }: { view: HomeUpdates; card: UpdatesCard; single: boolean; checking: boolean; onNotes?: () => void }) {
    const t = tr.updates;
    const { view: home } = useHome();
    const [busy, setBusy] = useState(false);
    const may = can('system.update');
    const press = async (job: () => Promise<void>): Promise<void> => {
        setBusy(true);
        await pressed(job);
        setBusy(false);
    };
    const update = (text: string, kind: 'accent' | 'dark' = 'accent') =>
        may && (
            <Button kind={kind} busy={busy} onClick={() => void press(() => updateHome())}>
                {text}
            </Button>
        );
    const check = may && view.feed && (
        <Button busy={busy || checking} onClick={() => void press(checkHomeUpdates)}>
            {t.check}
        </Button>
    );
    const news = onNotes && <Button onClick={onNotes}>{t.whatsNew}</Button>;
    const order = inTurn(view);
    const one = view.devices[0];
    const version = view.version ?? '';
    const shown = (title: string, text?: ComponentChildren, end?: ComponentChildren) => {
        const [tone, Icon] = TILES[card];
        return (
            <section class={`k-upd ${tone}`} aria-label={title}>
                <span class="k-upd-tile" aria-hidden="true">
                    <Icon size={20} />
                </span>
                <div class="k-upd-main" aria-live="polite">
                    <b>{title}</b>
                    {text && <small>{text}</small>}
                </div>
                {end}
            </section>
        );
    };
    const acts = (...buttons: ComponentChildren[]) => (buttons.some(Boolean) ? <div class="k-upd-acts">{buttons}</div> : undefined);
    switch (card) {
        case 'going': {
            const left = leftOf(view);
            const now = left.find((row) => row.state === 'going') ?? left[0];
            const total = view.run?.total ?? 0;
            const text = single ? doingLine(now, view) : left.length === 1 && total > 1 ? t.left[wordOfRow(now) as 'mac' | 'computer' | 'speaker'] : total > 1 ? t.inTurn : t.about(rowName(now, home), doingLine(now, view) ?? '');
            return shown(t.goes(version), text, single ? <Percent row={now} view={view} /> : total > 1 && <span class="k-upd-count">{t.doneOf(view.run?.done ?? 0, total)}</span>);
        }
        case 'asleep':
            return <Asleep view={view} shown={shown} press={press} busy={busy} />;
        case 'failed': {
            const failed = view.devices.find((row) => row.state === 'failed');
            return shown(t.failed, failed?.why, acts(update(t.retry, 'dark')));
        }
        case 'new': {
            const text = single ? (one.version ? t.now(one.version) : undefined) : order.length > 1 ? t.willCount(order.length) : t.will(rowNames(order, home), false);
            return shown(view.critical ? t.urgent(version) : t.out(version), text, acts(news, update(order.length > 1 ? t.all : t.one)));
        }
        case 'hand':
            return shown(t.out(version), single ? one.why : t.byHand, acts(news));
        case 'unread':
            return shown(view.error ? t.notRead : t.notReadYet, view.error ?? undefined, acts(check));
        default: {
            const checked = checking ? t.checking : view.checkedAt ? checkedWords(view.checkedAt) : undefined;
            if (!view.feed) return shown(single && one?.version ? t.version(one.version) : t.noFeed, single ? t.noFeed : t.noFeedSub);
            return shown(single && one?.version ? t.version(one.version) : t.fresh, single && !checking && checked ? t.newest(checked) : checked, acts(check));
        }
    }
}

/** A computer sleeps, and nothing goes before it is awake: «Разбудить Мак» leaves the update for it first. */
function Asleep({
    view,
    shown,
    press,
    busy,
}: {
    view: HomeUpdates;
    shown: (title: string, text?: ComponentChildren, end?: ComponentChildren) => ComponentChildren;
    press: (job: () => Promise<void>) => Promise<void>;
    busy: boolean;
}) {
    const t = tr.updates;
    const { view: home } = useHome();
    const [wakeable, setWakeable] = useState<string[]>([]);
    const [waking, setWaking] = useState<'waking' | 'slept' | null>(null);
    const sleeper = view.devices.map((row) => sleeperOf(row, view)).find((row) => !!row);
    const id = sleeper?.id.replace(/^turbo:/, '');
    const may = can('system.update');
    useEffect(() => {
        let alive = true;
        if (may)
            api.homePlugged().then(
                (plugged) => alive && setWakeable(plugged.wakeable),
                () => undefined,
            );
        return () => {
            alive = false;
        };
    }, [id]);
    if (!sleeper || !id) return null;
    const word = wordOfRow(sleeper);
    const left = !!view.run;
    const speaker = view.devices.find((row) => row.kind === 'speaker' && row !== sleeper && sleeperOf(row, view) === sleeper);
    const wake = async (): Promise<void> => {
        setWaking('waking');
        try {
            if (!left) await updateHome();
            setWaking((await api.wakePlace(id)).awake ? null : 'slept');
        } catch (e) {
            setWaking(null);
            throw e;
        }
        await readHomeUpdates();
    };
    const text = waking === 'slept' ? pairOf(t.notWoke, word) : left ? t.later : speaker ? t.speakerWaits : t.itself;
    return shown(
        t.asleep(rowName(sleeper, home)),
        text,
        may && (
            <div class="k-upd-acts">
                {left && (
                    <Button busy={busy && waking !== 'waking'} disabled={busy} onClick={() => void press(callOffUpdates)}>
                        {t.callOff}
                    </Button>
                )}
                {speaker && view.speaker?.alone && (
                    <Button disabled={busy} onClick={() => void withoutComputer(view, press)}>
                        {pairOf(t.alone, word)}
                    </Button>
                )}
                {wakeable.includes(id) ? (
                    <Button kind="dark" busy={waking === 'waking'} disabled={busy} onClick={() => void press(wake)}>
                        {waking === 'waking' ? t.waking : pairOf(t.wake, word)}
                    </Button>
                ) : (
                    !left && (
                        <Button kind="dark" busy={busy} onClick={() => void press(() => updateHome())}>
                            {t.whenAwake}
                        </Button>
                    )
                )}
            </div>
        ),
    );
}

/** «Обновить колонку без Мака»: it takes the version from the releases itself, which is said first. */
async function withoutComputer(view: HomeUpdates, press: (job: () => Promise<void>) => Promise<void>): Promise<void> {
    const t = tr.updates;
    const word = giverWord(view);
    if (await ask({ title: pairOf(t.aloneTitle, word), text: pairOf(t.aloneText, word), ok: t.one })) await press(() => updateHome(true));
}

/** The word of the computer that gives the speaker its version. */
function giverWord(view: HomeUpdates) {
    const speaker = view.devices.find((row) => row.id === view.speaker?.id);
    const giver = speaker && giverOf(speaker, view);
    return giver ? wordOfRow(giver) : 'computer';
}

// ─── The devices ─────────────────────────────────────────────────

/** How far it is, as a bar with its percent; a stage without a share moves by itself. */
function Percent({ row, view }: { row: HomeUpdateDevice; view: HomeUpdates }) {
    return (
        <span class="k-upd-far">
            <Progress value={row.percent} label={doingLine(row, view) ?? ''} />
            {row.percent !== undefined && <span class="k-upd-percent">{row.percent}%</span>}
        </span>
    );
}

function Devices({ view, card }: { view: HomeUpdates; card: UpdatesCard }) {
    const t = tr.updates;
    const { view: home, mine } = useHome();
    const narrow = useNarrow();
    const order = inTurn(view);
    const ordered = order.length > 1;
    const line = (row: HomeUpdateDevice): string | undefined => {
        // On a phone the row says only whose turn it is: why the computer goes first stands under the list.
        if (narrow && ordered && row.state === 'new' && !sleeperOf(row, view)) return row !== order[0] ? t.short.next : row.kind === 'speaker' ? t.short.firstSpeaker : t.short.first;
        return doingLine(row, view);
    };
    return (
        <Section title={ordered ? t.inOrder : t.devices} group>
            {view.devices.map((row) => {
                const device = home?.devices.find((entry) => entry.id === row.id);
                const Icon = device ? deviceIcon(device, device.id === mine?.id) : row.kind === 'speaker' ? KSpeakerPill : KComputer;
                const at = ordered ? order.indexOf(row) + 1 : 0;
                const mark = row.state === 'done' && !row.trial;
                // Why it did not go in: once nothing goes any more, the card above says it.
                const why = row.state === 'failed' && card !== 'failed' && row.why;
                return (
                    <Row
                        key={row.id}
                        icon={
                            mark ? (
                                <span class="k-upd-mark is-done" aria-hidden="true">
                                    <KCheck size={16} />
                                </span>
                            ) : at ? (
                                <span class="k-upd-mark" aria-hidden="true">
                                    {at}
                                </span>
                            ) : (
                                <Tile>
                                    <Icon size={16} />
                                </Tile>
                            )
                        }
                        title={
                            <span class="k-upd-name">
                                {(mark || !!at) && <Icon size={16} />}
                                <span>{rowName(row, home)}</span>
                            </span>
                        }
                        sub={
                            why ? (
                                <>
                                    {line(row)}
                                    <br />
                                    {why}
                                </>
                            ) : (
                                line(row)
                            )
                        }
                        end={row.state === 'going' ? <Percent row={row} view={view} /> : <Versions row={row} />}
                    />
                );
            })}
        </Section>
    );
}

/** «0.46.0 › 0.47.0»: what it has and what it gets. */
function Versions({ row }: { row: HomeUpdateDevice }) {
    if (!row.to || row.to === row.version) return row.version ? <b class="k-upd-version">{row.version}</b> : null;
    if (!row.version) return <b class="k-upd-version">{row.to}</b>;
    return (
        <span class="k-upd-version" role="img" aria-label={tr.updates.fromTo(row.version, row.to)}>
            <span>{row.version}</span>
            <KChevron size={12} />
            <b>{row.to}</b>
        </span>
    );
}

/** What to know while it goes and before it starts. */
function Foot({ view, card, single }: { view: HomeUpdates; card: UpdatesCard; single: boolean }) {
    const t = tr.updates;
    const narrow = useNarrow();
    const left = leftOf(view);
    const lines: (string | undefined | false)[] = [];
    if (card === 'new' && view.critical) lines.push(view.auto ? t.urgentAuto : t.urgentManual);
    if (card === 'new' || card === 'failed') lines.push(can('system.update') ? (left.length > 1 ? t.willRestartEach : t.willRestart) : t.onlyOwner);
    if (card === 'going') {
        const computer = left.find((row) => row.kind === 'computer' && row.state === 'going');
        const speaker = left.find((row) => row.kind === 'speaker' && row.version && row.state !== 'failed');
        if (computer) lines.push(pairOf(t.keepOn, wordOfRow(computer)));
        if (speaker) lines.push(speaker.why, t.goesBack(speaker.version!));
    }
    if (narrow && !single && card === 'new' && left.length > 1) {
        const speaker = left.find((row) => giverOf(row, view) === left[0]);
        if (speaker) lines.push(pairOf(t.whyFirst, wordOfRow(left[0])));
    }
    if (inPhoneApp()) lines.push(t.phoneApp(window.duowaveApp?.platform === 'android' ? 'Google Play' : 'App Store'));
    const trials = view.devices.flatMap((row) => row.trial ?? []);
    return (
        <>
            {trials.map((trial) => (
                <Note key={trial.version} tone={trial.phase === 'stuck' ? 'warn' : undefined}>
                    {trial.phase === 'trying' ? t.trialTrying(trial.version, clock(trial.until)) : trial.phase === 'waiting' ? t.trialWaiting : t.trialStuck(trial.version, trial.message ?? '')}
                    {trial.appsPaused && ` ${t.trialAppsPaused}`}
                </Note>
            ))}
            {lines.some(Boolean) && (
                <div class="k-upd-foot">
                    {lines.filter(Boolean).map((line) => (
                        <p key={line as string}>{line}</p>
                    ))}
                </div>
            )}
        </>
    );
}

/** «Дополнительно»: a look at the releases, the speaker by itself and without its computer, what is new here. */
function Extra({ view, card, onNotes }: { view: HomeUpdates; card: UpdatesCard; onNotes?: () => void }) {
    const t = tr.updates;
    const [busy, setBusy] = useState<string | null>(null);
    const press = async (what: string, job: () => Promise<void>): Promise<void> => {
        setBusy(what);
        await pressed(job);
        setBusy(null);
    };
    const may = can('system.update');
    const word = giverWord(view);
    const check = may && view.feed && card !== 'fresh' && card !== 'unread';
    const auto = may && view.speaker?.auto !== undefined;
    const alone = may && !!view.speaker?.alone && view.devices.some((row) => row.id === view.speaker?.id && row.giver);
    const inside = [check && t.inside.check, auto && t.inside.auto, alone && pairOf(t.inside.alone, word), onNotes && t.inside.notes].filter(Boolean);
    if (inside.length === 0) return null;
    return (
        <More id="updates" inside={sentence(inside.join(', '))}>
            <Section group>
                {check && (
                    <Row
                        title={t.checkNow}
                        sub={view.checkedAt && checkedWords(view.checkedAt)}
                        end={
                            <Button size="sm" busy={busy === 'check'} onClick={() => void press('check', checkHomeUpdates)}>
                                {t.check}
                            </Button>
                        }
                    />
                )}
                {auto && (
                    <Row
                        title={t.auto}
                        sub={pairOf(t.autoSub, word)}
                        end={<Toggle checked={!!view.speaker?.auto} label={t.auto} busy={busy === 'auto'} onChange={(on) => void press('auto', () => setSpeakerAuto(on))} />}
                    />
                )}
                {alone && (
                    <Row
                        title={pairOf(t.alone, word)}
                        sub={t.aloneSub}
                        end={
                            <Button size="sm" busy={busy === 'alone'} onClick={() => void withoutComputer(view, (job) => press('alone', job))}>
                                {t.one}
                            </Button>
                        }
                    />
                )}
                {onNotes && <Row title={t.whatsNewHere} onClick={onNotes} />}
            </Section>
        </More>
    );
}
