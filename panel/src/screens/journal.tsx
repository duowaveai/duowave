// «История разговоров» (docs/plans/one-interface.md, stage 8: «Настройки» → «Приватность» → «История разговоров»):
// the speaker's connection, what was asked and answered, who did each step and how long it took (live ones on top),
// how long the journal is kept, and what DuoWave cannot do yet. `RequestRow` stays as it was for the desk's widget
// (screens/home.tsx): the desk keeps its look (decision 5).

import { useEffect, useMemo, useState } from 'preact/hooks';

import { AccessCatalog, ApiError, RequestView, SessionSnapshot, Station, ThinkingLine, UnsupportedEntry, api, can, problemOf } from '../api';
import { CAPABILITY_TITLES } from '../capabilities';
import { tr } from '../i18n';
import '../kit/areas/set-home.css';
import { KClock } from '../kit/icons';
import { Button, Chip, Note, Row, Section, Segments, SkeletonRows, State, Tile } from '../kit/parts';
import { clock, timeAgo } from '../time';
import { ask } from '../ui/confirm';
import { toneClass, type Tone } from './dash-model';
import { KIND_WORDS, PLACE_WORDS, STEP_TITLES, answeredBy, feltMs, seconds, statusOf } from './trip';
import { byMode } from '../words';
import { onComputer } from '../voice-input';
import { moneyOf, seatWord } from './spend';
import { CourseStory } from './work-course';
import { tokensShort } from './works';

interface Props {
    debug: { sessions: SessionSnapshot[] | null; unsupported: UnsupportedEntry[]; error: ApiError | null };
    catalog: AccessCatalog | null;
    /** Requests of the live channel: going and the last ones, over the journal. */
    live: RequestView[];
    stations: Station[] | null;
}

/** How long the request journal is kept: the choices, days. */
const keepOptions = (): Array<{ days: number; label: string }> => [
    { days: 0, label: tr.journal.keepNone },
    { days: 7, label: tr.journal.keepWeek },
    { days: 30, label: tr.journal.keepMonth },
    { days: 365, label: tr.journal.keepYear },
];
const PAGE = 30;

const byStart = (a: RequestView, b: RequestView): number => b.startedAt.localeCompare(a.startedAt);

function debugHint(error: ApiError | null): string | null {
    if (!error) return null;
    if (error.status === 403) return problemOf(error);
    return tr.journal.noSessions;
}

/** The speaker's connection: its model, firmware, events, whether it speaks and whether Yandex is on the line. */
function SessionPart({ sessions }: { sessions: SessionSnapshot[] }) {
    const t = tr.journal;
    const live = sessions.find((session) => !session.closedAt) ?? sessions[0];
    if (!live) return null;
    const device = live.device;
    const facts = [device?.firmwareVersion && `${t.firmware} ${device.firmwareVersion}`, `${t.events} ${live.events}`].filter(Boolean).join(' · ');
    return (
        <Section title={t.stationTitle} aside={live.closedAt ? t.disconnected(timeAgo(live.closedAt)) : t.connected(timeAgo(live.connectedAt))} group>
            <Row
                title={device?.deviceModel ?? t.stationTitle}
                sub={facts}
                value={
                    <>
                        {live.canSpeak && <Chip tone="ok">{t.canSpeak}</Chip>}
                        <Chip tone={live.yandexConnected ? 'warn' : undefined}>{live.yandexConnected ? t.yandexOn : t.yandexOff}</Chip>
                    </>
                }
            />
        </Section>
    );
}

/** The trip of a request: its steps by length, in the colour of who did each; a going step blinks. */
function Trip({ request }: { request: RequestView }) {
    // The player's marks are not parts of the way: the bar is the steps with a length of their own.
    const steps = request.steps.filter((step) => step.phase !== 'play');
    if (!steps.length) return null;
    return (
        <span class="k-set-home-trip" aria-hidden="true">
            {steps.map((step, index) => (
                <span key={index} class={`is-${tone(step.by ?? 'off')}${step.ms === undefined ? ' is-going' : ''}`} style={{ flexGrow: Math.max(step.ms ?? 400, 150) }} />
            ))}
        </span>
    );
}

/** A trip's tone in the area's words: at home, out of home, the agent, off. */
const tone = (by: Tone): 'own' | 'out' | 'agent' | 'off' => (by === 'own' ? 'own' : by === 'agent' ? 'agent' : by === 'off' ? 'off' : 'out');

/** The deal's money in one line: «$0,0072», «дома», «≈ $0,0070 по подписке», «без цены». */
function dealMoney(usdMicro: number | undefined, billing: string | undefined): string {
    const money = moneyOf(usdMicro, billing);
    return billing === 'plan' && money.sub ? `${money.main} ${money.sub}` : money.main;
}

/** A word of the dictionary by the gateway's key; no such key — nothing. */
function wordOf(words: Record<string, string>, key: string | undefined): string | undefined {
    return key !== undefined && Object.hasOwn(words, key) ? words[key] : undefined;
}

/**
 * The «Мышление» lines of a request (docs/plans/thinking.md, «The turn's line»): the card in tokens (or the fast way's
 * step when there were no rounds), the groups opened, the rounds, the first word; then, when there is any: whether the
 * card in the shadow would do, how many waits, what the person did next.
 */
function thinkingLines(line: ThinkingLine): string[] {
    const t = tr.journal;
    const rounds = line.rounds ?? [];
    const parts = line.card?.tokens;
    const tokens = parts ? parts.tools + parts.stable + parts.changing + parts.history : undefined;
    const card = tokens !== undefined ? t.thinkingCard(tokensShort(tokens), tokens) : undefined;
    // Built-in groups by their words («календарь»), apps' and MCP groups as the gateway named them.
    const opened = [...new Set(rounds.flatMap((round) => round.opened ?? []))].map((group) => wordOf(t.thinkingGroups, group) ?? group);
    const main = [
        line.fast && !rounds.length ? t.thinkingFast(line.fast) : card,
        opened.length ? t.thinkingOpened(opened.join(', ')) : undefined,
        rounds.length ? t.thinkingRounds(rounds.length) : undefined,
        line.first_word_ms != null ? t.thinkingFirstWord(seconds(line.first_word_ms)) : undefined,
    ]
        .filter(Boolean)
        .join(' · ');
    const quiet = [
        wordOf(t.thinkingShadow, line.shadow?.find((shadow) => shadow.part === 'card')?.hit),
        line.waits?.length ? t.thinkingWaits(line.waits.length) : undefined,
        wordOf(t.thinkingNext, line.next?.what),
    ]
        .filter(Boolean)
        .join(' · ');
    return [`${t.thinkingTitle}${main ? ` ${main}` : ''}`, quiet].filter(Boolean);
}

/** The end of a request as a state: going (its step), answered (how long), silent, cancelled, an error. */
function requestState(request: RequestView) {
    const { label } = statusOf(request);
    if (request.status === 'active') return <State tone="run">{label}</State>;
    if (request.status === 'answered' || request.status === 'silent' || request.status === 'cancelled') return <Chip>{label}</Chip>;
    return <State tone="danger">{label}</State>;
}

/** A request of the page: time, words, answer, its end and trip; pressed — its steps. */
function JournalRow({ request, station, titles, open, onToggle }: { request: RequestView; station?: string; titles: Record<string, string>; open: boolean; onToggle: () => void }) {
    const t = tr.journal;
    const by = answeredBy(request);
    // How the phrase was opened, how soon the first word came, what the model spent (docs/plans/audio-interface.md).
    const felt = feltMs(request);
    const tokens = request.tokens;
    const meta = [
        by?.label,
        KIND_WORDS[request.kind],
        station,
        request.capability ? (titles[request.capability] ?? request.capability) : undefined,
        request.origin ? t.opened(request.origin.activator, request.origin.name) : undefined,
        felt !== undefined && request.steps.some((step) => step.phase === 'speak') ? t.firstWord(seconds(felt)) : undefined,
        tokens ? t.tokens(tokens.input, tokens.output, tokens.cacheRead, tokens.rounds) : undefined,
        // The answer's deal: the seat, the model and the dollars (docs/plans/router-and-works.md, stage 6b).
        tokens?.model ? t.deal(tokens.seat ? seatWord(tokens.seat) : '', tokens.model, tokens.seat ? dealMoney(tokens.usdMicro, tokens.billing) : '') : undefined,
    ]
        .filter(Boolean)
        .join(' · ');
    return (
        <div class="k-set-home-req">
            <button type="button" class="k-row k-row-link is-top" aria-expanded={open} onClick={onToggle}>
                <span class="k-set-home-req-time">{clock(request.startedAt)}</span>
                <span class="k-row-main">
                    <span class="k-row-t">{request.text ? t.quote(request.text) : request.partial ? t.quotePartial(request.partial) : t.noWords}</span>
                    {request.answer && <span class="k-row-s k-set-home-clamp">{request.answer}</span>}
                    <Trip request={request} />
                    {meta && <span class="k-row-s">{meta}</span>}
                </span>
                <span class="k-row-value">{requestState(request)}</span>
            </button>
            {open && (
                <ol class="k-set-home-steps-of">
                    {request.steps.map((step, index) => (
                        <li key={index}>
                            <span class="k-set-home-step-of">{STEP_TITLES[step.phase]}</span>
                            {/* The player is a mark of what the speaker said, not a step with a length: when it was. */}
                            {step.phase === 'play' ? t.playAt(seconds(step.at)) : ` ${step.ms !== undefined ? seconds(step.ms) : '…'}`}
                            {step.by ? ` · ${PLACE_WORDS[step.by]}` : ''}
                            {step.what ? ` · ${step.what}` : ''}
                        </li>
                    ))}
                    {request.thinking && thinkingLines(request.thinking).map((line) => <li key={line}>{line}</li>)}
                    {request.error && <li class="k-set-home-warn">{request.error}</li>}
                    {!request.steps.length && !request.error && !request.thinking && <li>{t.noSteps}</li>}
                </ol>
            )}
            {open && request.course && <CourseStory course={request.course} request />}
        </div>
    );
}

/** How long the journal is kept: the choice in segments for whoever may change the settings; shorter — asked first. */
function useKeep(days: number, onChanged: (days: number) => void) {
    const t = tr.journal;
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const keep = keepOptions();
    const options = keep.some((option) => option.days === days) ? keep : [...keep, { days, label: t.keepDays(days) }];
    const pick = async (next: number): Promise<void> => {
        if (next === days) return;
        // Shorter than before: the old is deleted at once — asked first.
        if ((next === 0 || next < days) && !(await ask({ title: t.keepLabel, text: next === 0 ? t.deleteAllNow : t.deleteOlderNow(next), ok: t.delete, danger: true }))) return;
        setBusy(true);
        setError(null);
        try {
            const saved = await api.keepRequests(next);
            onChanged(saved.days);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const segments = () => (
        <Segments<string>
            role="group"
            size="sm"
            label={t.keepAria}
            value={String(days)}
            items={options.map((option) => ({ id: String(option.days), label: option.label, disabled: busy || !can('settings.edit') }))}
            onChange={(id) => void pick(Number(id))}
        />
    );
    return { segments, error };
}

/** «Хранить историю» as a row of «Приватность»: the gateway says how long it keeps now. */
export function KeepRow() {
    const [days, setDays] = useState<number | null>(null);
    const { segments, error } = useKeep(days ?? 0, setDays);
    useEffect(() => {
        api.requests({ limit: 1 }).then(
            (page) => setDays(page.keepDays),
            () => undefined,
        );
    }, []);
    return (
        <>
            <div class="k-row k-set-home-wrap">
                <Tile>
                    <KClock size={16} />
                </Tile>
                <span class="k-row-main">
                    <span class="k-row-t">{tr.journal.keepLabel}</span>
                </span>
                <div class="k-set-home-control">{days !== null && segments()}</div>
            </div>
            {error && <Note tone="danger">{error}</Note>}
        </>
    );
}

/** The request journal: what was asked and answered, who did each step and how long; the live ones on top. */
function Requests({ live, stations, titles }: { live: RequestView[]; stations: Station[] | null; titles: Record<string, string> }) {
    const t = tr.journal;
    const [history, setHistory] = useState<RequestView[]>([]);
    const [keepDays, setKeepDays] = useState<number | null>(null);
    const [more, setMore] = useState(false);
    const [loading, setLoading] = useState(false);
    const [read, setRead] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [open, setOpen] = useState<string | null>(null);
    const load = async (before?: string): Promise<void> => {
        setLoading(true);
        setError(null);
        try {
            const page = await api.requests({ limit: PAGE, before });
            setKeepDays(page.keepDays);
            setHistory((list) => (before ? [...list, ...page.requests] : page.requests));
            setMore(page.requests.length === PAGE);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setLoading(false);
            setRead(true);
        }
    };
    useEffect(() => {
        void load();
    }, []);
    // The live channel is fresher than the journal: the same request from it replaces the written one.
    const rows = useMemo(() => {
        const byId = new Map<string, RequestView>();
        for (const request of history) byId.set(request.id, request);
        for (const request of live) byId.set(request.id, request);
        return [...byId.values()].sort(byStart);
    }, [history, live]);
    const names = new Map((stations ?? []).map((station) => [station.device, station.name]));
    const several = (stations ?? []).filter((station) => station.status === 'approved').length > 1;
    return (
        <>
            <Section title={t.requests} aside={keepDays === null ? undefined : keepDays === 0 ? t.notKept : t.keptFor(keepDays)}>
                {error && <Note tone="danger">{error}</Note>}
                {!read && rows.length === 0 ? (
                    <SkeletonRows rows={3} label={t.loading} />
                ) : rows.length === 0 ? (
                    <Note>{byMode(t.emptyStation, t.emptyComputer)}</Note>
                ) : (
                    <div class="k-group">
                        {rows.map((request) => (
                            <JournalRow
                                key={request.id}
                                request={request}
                                station={several ? names.get(request.device) : undefined}
                                titles={titles}
                                open={open === request.id}
                                onToggle={() => setOpen(open === request.id ? null : request.id)}
                            />
                        ))}
                    </div>
                )}
                {more && (
                    <div>
                        <Button busy={loading} onClick={() => void load(history.at(-1)?.startedAt)}>
                            {loading ? t.loading : t.more}
                        </Button>
                    </div>
                )}
            </Section>
        </>
    );
}

/** «История разговоров»: the speaker's connection, the requests and what DuoWave cannot do yet. How long it is kept is a
 * row of «Приватность» (`KeepRow`). */
export function JournalScreen({ debug, catalog, live, stations }: Props) {
    const t = tr.journal;
    const allowed = can('journal.view');
    const hint = debugHint(debug.error) ?? (allowed ? null : byMode(t.noRightStation, t.noRightComputer));
    const titles: Record<string, string> = catalog ? Object.fromEntries(catalog.capabilities.map((capability) => [capability.id, capability.title])) : CAPABILITY_TITLES;
    return (
        <>
            {hint ? <Note>{hint}</Note> : debug.sessions && !onComputer() && <SessionPart sessions={debug.sessions} />}
            {allowed && <Requests live={live} stations={stations} titles={titles} />}
            <Section title={t.unsupported} aside={String(debug.unsupported.length)}>
                {debug.unsupported.length === 0 ? (
                    <Note>{t.unsupportedEmpty}</Note>
                ) : (
                    <div class="k-group">
                        {debug.unsupported.map((entry, index) => (
                            <Row
                                key={`${entry.at}-${index}`}
                                title={t.quote(entry.text)}
                                sub={entry.reason}
                                value={
                                    <>
                                        <Chip>{titles[entry.capability] ?? entry.capability}</Chip>
                                        {timeAgo(entry.at)}
                                    </>
                                }
                                top
                            />
                        ))}
                    </div>
                )}
            </Section>
        </>
    );
}

// ─── The desk's widget of the last requests (screens/home.tsx): it keeps its look (decision 5) ───

/** Полоска пути: шаги по длительности, цветом того, кто их делал; идущий шаг дышит. */
function TripBar({ request }: { request: RequestView }) {
    // Отметки плеера — не отрезки пути: полоска — только шаги со своей длительностью.
    const steps = request.steps.filter((step) => step.phase !== 'play');
    if (!steps.length) return null;
    return (
        <div class="req-bar" aria-hidden="true">
            {steps.map((step, index) => (
                <span
                    key={index}
                    class={`req-seg ${toneClass(step.by ?? 'off')}${step.ms === undefined ? ' going' : ''}`}
                    style={{ flexGrow: Math.max(step.ms ?? 400, 150) }}
                />
            ))}
        </div>
    );
}

/** Блок «Мышление» в подробностях запроса на столе: заголовок жирным, как было. */
function ThinkingLines({ line }: { line: ThinkingLine }) {
    const [main, quiet] = thinkingLines(line);
    const title = tr.journal.thinkingTitle;
    return (
        <>
            <li>
                <b>{title}</b>
                {main.slice(title.length)}
            </li>
            {quiet && <li>{quiet}</li>}
        </>
    );
}

/** The kit's tone for the former pill classes of a request's state: own answers green, outside amber. */
function chipTone(cls: string): 'ok' | 'warn' | 'outline' | undefined {
    if (cls.includes('own')) return 'ok';
    if (cls.includes('yandex')) return 'warn';
    if (cls.includes('off')) return 'outline';
    return undefined;
}

/** Запрос строкой на столе: время, слова, итог, полоска пути; по нажатию — шаги. */
export function RequestRow({
    request,
    station,
    titles,
    open,
    onToggle,
}: {
    request: RequestView;
    station?: string;
    titles: Record<string, string>;
    open: boolean;
    onToggle: () => void;
}) {
    const status = statusOf(request);
    const by = answeredBy(request);
    const felt = feltMs(request);
    const tokens = request.tokens;
    const meta = [
        KIND_WORDS[request.kind],
        station,
        request.capability ? (titles[request.capability] ?? request.capability) : undefined,
        request.origin ? tr.journal.opened(request.origin.activator, request.origin.name) : undefined,
        felt !== undefined && request.steps.some((step) => step.phase === 'speak') ? tr.journal.firstWord(seconds(felt)) : undefined,
        tokens ? tr.journal.tokens(tokens.input, tokens.output, tokens.cacheRead, tokens.rounds) : undefined,
        tokens?.model ? tr.journal.deal(tokens.seat ? seatWord(tokens.seat) : '', tokens.model, tokens.seat ? dealMoney(tokens.usdMicro, tokens.billing) : '') : undefined,
    ]
        .filter(Boolean)
        .join(' · ');
    return (
        <li class="req-row">
            <button class="req-head" aria-expanded={open} onClick={onToggle}>
                <span class="req-time k-small">{clock(request.startedAt)}</span>
                <span class="req-words">
                    <b>{request.text ? tr.journal.quote(request.text) : request.partial ? tr.journal.quotePartial(request.partial) : tr.journal.noWords}</b>
                    {request.answer && <span class="k-sub">{request.answer}</span>}
                </span>
                <Chip tone={chipTone(status.cls)}>{status.label}</Chip>
            </button>
            <TripBar request={request} />
            <div class="req-meta">
                {by && <Chip tone={chipTone(`pill-${by.tone === 'cloud' ? 'yandex' : by.tone}`)}>{by.label}</Chip>}
                <span class="k-small">{meta}</span>
            </div>
            {open && (
                <ol class="req-steps k-small">
                    {request.steps.map((step, index) => (
                        <li key={index}>
                            <b>{STEP_TITLES[step.phase]}</b>
                            {step.phase === 'play' ? tr.journal.playAt(seconds(step.at)) : ` ${step.ms !== undefined ? seconds(step.ms) : '…'}`}
                            {step.by ? ` · ${PLACE_WORDS[step.by]}` : ''}
                            {step.what ? ` · ${step.what}` : ''}
                        </li>
                    ))}
                    {request.thinking && <ThinkingLines line={request.thinking} />}
                    {request.error && <li class="req-error">{request.error}</li>}
                    {!request.steps.length && !request.error && !request.thinking && <li>{tr.journal.noSteps}</li>}
                </ol>
            )}
        </li>
    );
}

