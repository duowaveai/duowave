// The kit's page, section «Карточки по местам» (docs/plans/landing-chat-tasks.md, stages 1 and 4): every part of the
// card language in every place a card stands in, from made-up data, and a card from every source. A source sends data
// only: what is drawn where is the table of places (places.ts), so this page is drawn by the same code as the chat, the
// desk and a sheet. The pictures are the page's own drawings: no file is read and no tap reaches the hub.

import type { ComponentChildren } from 'preact';
import { useContext, useMemo, useState } from 'preact/hooks';

import type { ChatResultCard, ClientCardView } from '../api';
import { tr } from '../i18n';
import { KDots, KFile, KSpeaker } from '../kit/icons';
import { Button, ChipButton, Chips, IconButton, Section, Segments } from '../kit/parts';
import { FileThumb } from '../kit/file-thumb';
import { PanelContext, type PanelState } from '../shell/context';
import { useTheme } from '../shell/theme';
import { deskLookOf, DeskLookLayers, lookOf } from './look';
import { fitsInline, PeekParts, PlacedParts, ResultLine, TimerLine, TimerTapContext, type ChatTimerCard } from './line-card';
import { CardMediaContext, CardParts, type CardData, type CardMedia, type PictureRef } from './parts';
import { inPlace } from './place-words';
import { PART_FAMILIES, PARTS, PLACE_TABLE, PLACES, placeOf, type Place } from './places';
import './kit-cards.css';

type Family = keyof typeof PART_FAMILIES & keyof typeof tr.cards.kit.families;

// ─── The page's own pictures: drawn in the theme's series colours, so they follow its light and dark ───────────────

const ART: Record<string, [number, number, number]> = {
    sea: [2, 6, 1],
    shore: [5, 4, 2],
    night: [5, 2, 3],
    dust: [3, 4, 1],
};

function Art({ name }: { name?: string }) {
    const [top, middle, bottom] = ART[name ?? 'sea'] ?? ART.sea;
    const id = `k-kitc-art-${name ?? 'sea'}`;
    return (
        <svg class="k-kitc-art" viewBox="0 0 64 92" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
            <defs>
                <linearGradient id={id} x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0" style={{ stopColor: `var(--k-series-${top})` }} />
                    <stop offset="0.62" style={{ stopColor: `var(--k-series-${middle})` }} />
                    <stop offset="1" style={{ stopColor: `var(--k-series-${bottom})` }} />
                </linearGradient>
            </defs>
            <rect width="64" height="92" fill={`url(#${id})`} />
            <circle cx="40" cy="50" r="9" style={{ fill: 'var(--k-surface)' }} opacity="0.85" />
            <rect x="0" y="62" width="64" height="30" style={{ fill: `var(--k-series-${bottom})` }} />
        </svg>
    );
}

const nameOf = (picture: PictureRef): string | undefined => picture.name?.replace(/\..*$/, '');

const KIT_MEDIA: CardMedia = {
    Picture: ({ picture }) => (
        <figure class="k-cards-picture k-kitc-picture">
            <Art name={nameOf(picture)} />
            {picture.caption && <figcaption class="k-small">{picture.caption}</figcaption>}
        </figure>
    ),
    Thumb: ({ picture, class: cls }) => (
        <span class={cls}>
            <Art name={nameOf(picture)} />
        </span>
    ),
    Model: ({ part }) => (
        <figure class="k-cards-picture k-kitc-picture is-model">
            <Art name={part.poster ? nameOf(part.poster) : 'dust'} />
            <span class="k-kitc-model-mark" aria-hidden="true">
                3D
            </span>
            {part.caption && <figcaption class="k-small">{part.caption}</figcaption>}
        </figure>
    ),
    File: ({ file }) => (
        <div class="k-cards-file">
            <FileThumb name={file.title ?? file.address.split('/').pop() ?? ''} kind="document" note={tr.cards.fileKinds.text} />
            <div class="k-card-actions">
                <Button size="sm" icon={<KFile size={14} />}>
                    {tr.cards.open}
                </Button>
            </div>
        </div>
    ),
};

// ─── The made-up data: what a source sends, nothing more ─────────────────────────────────────────────────────────

const BITCOIN = [71.2, 71.6, 71.3, 72.4, 72.1, 73.0, 72.8, 73.9, 74.3];
const SPEND = [137, 75, 62, 38];

/** One card a part: the part itself, with what it needs beside it, and its words for the voice. */
function fixtures(now: number): Record<string, CardData> {
    const fx = tr.cards.kit.fx;
    const at = (minutes: number): string => new Date(now + minutes * 60_000).toISOString();
    const weather: CardData = {
        big: fx.weather,
        cap: fx.weatherCap,
        tiles: fx.days.map((label, index) => ({ label, value: ['16°', '15°', '17°'][index] ?? '' })),
        say: fx.weatherSay,
    };
    const spend = fx.spend.map((label, index) => ({ label, value: SPEND[index] ?? 1 }));
    return {
        big: { big: fx.dollar, cap: fx.dollarCap, say: fx.dollarSay },
        cap: { big: fx.weather, cap: fx.weatherCap, say: fx.weatherSay },
        delta: { big: fx.steps, delta: { text: fx.stepsDelta, tone: 'down' }, say: fx.stepsSay },
        tiles: weather,
        line: { big: fx.bitcoin, delta: { text: fx.bitcoinDelta, tone: 'up' }, line: { points: BITCOIN, tone: 'up' }, say: fx.bitcoinSay },
        bars: { bars: { points: [4, 6, 5, 7, 6, 9, 3], labels: fx.week }, say: fx.barsSay },
        series: {
            series: {
                unit: fx.power,
                labels: fx.week,
                lines: [{ name: fx.thisWeek, points: [8.2, 7.9, 9.1, 8.4, 8.8, 10.2, 9.6], previous: [8.0, 8.4, 8.6, 8.1, 9.0, 9.8, 9.9] }],
            },
            say: fx.seriesSay,
        },
        shares: { shares: { parts: spend }, say: fx.sharesSay },
        donut: { donut: { parts: spend, value: fx.spendValue, text: fx.spendText }, say: fx.spendSay },
        clocks: { clocks: fx.cities.map((label, index) => ({ label, offset: [540, 0][index] ?? 0 })), say: fx.clocksSay },
        rings: {
            rings: [
                { label: fx.tea, endsAt: at(3), total: 240 },
                { label: fx.pasta, endsAt: at(9), total: 720 },
            ],
            say: fx.ringsSay,
        },
        rows: { rows: fx.todo.map((text, index) => ({ text, value: fx.when[index], mark: index === 0 ? 'warn' : undefined })), say: fx.rowsSay },
        items: {
            items: fx.films.map((title, index) => ({
                title,
                sub: fx.filmSubs[index],
                value: fx.prices[index],
                picture: { name: ['shore', 'night', 'dust'][index] },
                button: index === 0 ? { text: fx.twoSeats, tap: 'seats' } : undefined,
                // The one taken (docs/plans/projects-board.md, §8): ringed, «выбрано».
                picked: index === 0 ? true : undefined,
            })),
            say: fx.filmsSay,
        },
        table: {
            table: { head: fx.vacuumHead, rows: fx.vacuums, picked: 0 },
            say: fx.vacuumsSay,
        },
        feed: { feed: fx.people.map((who, index) => ({ who, text: fx.messages[index], time: ['18:02', '18:40'][index] })), say: fx.feedSay },
        picture: { picture: { name: 'sea', caption: fx.beach }, say: fx.pictureSay },
        model3d: { model3d: { name: 'vase.glb', poster: { name: 'dust' }, caption: fx.vase } },
        file: { file: { address: `files/Documents/${fx.notes}`, title: fx.notes } },
        progress: { progress: { value: 0.62, text: fx.downloaded }, say: fx.progressSay },
        choice: {
            cap: fx.session,
            choice: { options: ['19:30', '20:15', '21:00'].map((id) => ({ id, text: id })), selected: '19:30', tap: 'pick' },
            say: fx.choiceSay,
        },
        buttons: {
            cap: fx.remind,
            buttons: [
                { text: fx.yes, tap: 'yes' },
                { text: fx.no, tap: 'no' },
            ],
        },
        toggle: { toggle: { text: fx.kitchen, on: true, tap: 'light' }, say: fx.toggleSay },
        input: { cap: fx.add, input: { placeholder: fx.add, submit: 'add' } },
        // A list with nothing in it: the card says so, wherever the list is drawn.
        empty: { rows: [], empty: fx.nothing },
        say: { big: fx.dollar, cap: fx.dollarCap, say: fx.dollarSay },
        look: { ...weather, look: { scene: 'sun' } },
    };
}

// ─── The frames of the places ─────────────────────────────────────────────────────────────────────────────────────

const noTap = (): void => undefined;

/** «⋯» of the chat: here it opens nothing. */
function More() {
    return <IconButton label={tr.cards.kit.more} icon={KDots} kind="plain" size={16} class="k-kitc-more" />;
}

/**
 * The desk: the card's own drawing, painted when its `look` means something there, a sky or a picture
 * (docs/plans/desk-widgets.md, decision 7); its colours and a decorative scene are not drawn on the desk.
 */
function DeskCell({ card }: { card: CardData }) {
    const look = deskLookOf(lookOf(card.look));
    if (!look) {
        return (
            <div class="k-card k-kitc-desk">
                <PlacedParts parts={card} place="desk" />
            </div>
        );
    }
    const { look: _look, ...parts } = card;
    return (
        <div class="k-cards-painted is-desk k-kitc-desk">
            <DeskLookLayers app="kit" look={look} />
            <div class="k-cards-painted-body">
                <CardParts card={parts} tap={noTap} ink="light" />
            </div>
        </div>
    );
}

/** An answer's bubble, with a card inside it or under it. */
function Bubble({ text, children }: { text: string; children?: ComponentChildren }) {
    return (
        <div class="k-kitc-bubble">
            <p class="k-kitc-text">{text}</p>
            {children}
        </div>
    );
}

/** A work's row: the agent's dot, the work, its step, «Стоп», and the agent's card inside it. */
function WorkRow({ children, compact }: { children: ComponentChildren; compact?: boolean }) {
    const fx = tr.cards.kit.fx;
    return (
        <div class="k-kitc-work">
            <div class="k-kitc-work-head">
                <span class="k-kitc-dot" aria-hidden="true" />
                <span class="k-kitc-work-title">
                    <b>{fx.workTitle}</b>
                    {!compact && <span>{fx.workStep}</span>}
                </span>
                {!compact && <Button size="sm">{tr.cards.kit.stop}</Button>}
            </div>
            <div class="k-kitc-work-card">{children}</div>
        </div>
    );
}

/** Words one after another as sentences: a point only where one does not end already. */
const sentences = (words: string[]): string => words.map((word) => (/[.!?…]$/.test(word) ? word : `${word}.`)).join(' ');

/** The voice: the card's own words, else the words made from its parts. */
function VoiceCell({ card }: { card: CardData }) {
    const said = typeof card.say === 'string' && card.say ? card.say : sentences(inPlace(card, 'voice').words);
    return (
        <p class="k-kitc-voice">
            <KSpeaker size={16} />
            <span>{said}</span>
        </p>
    );
}

const result = (parts: CardData, more?: Partial<ChatResultCard>): ChatResultCard => ({ kind: 'result', parts, ...more });

/** One place of one part: its name, how the part is shown there, and the drawing. */
function Cell({ part, place, card }: { part: string; place: Place; card: CardData }) {
    const t = tr.cards.kit;
    const shown = placeOf(part, place) ?? 'none';
    let body: ComponentChildren;
    if (place === 'desk') body = <DeskCell card={card} />;
    else if (place === 'inline')
        body = <Bubble text={t.here}>{fitsInline(card) ? <ResultLine card={result(card)} place="inline" /> : <p class="k-kitc-note">{t.notInline}</p>}</Bubble>;
    else if (place === 'under') body = <ResultLine card={result(card)} place="under" />;
    else if (place === 'work')
        body = (
            <WorkRow compact>
                <PlacedParts parts={card} place="work" />
            </WorkRow>
        );
    else if (place === 'peek')
        body = (
            <div class="k-kitc-peek">
                <PeekParts parts={card} />
            </div>
        );
    else if (place === 'narrow')
        body = (
            <div class="k-kitc-narrow">
                <ResultLine card={result(card)} place="under" />
            </div>
        );
    else body = <VoiceCell card={card} />;
    return (
        <div class="k-kitc-cell" data-shown={shown}>
            <span class="k-kitc-cell-name">
                {t.places[place]} <span class="k-kitc-shown">{t.shown[shown]}</span>
            </span>
            {shown === 'none' ? <p class="k-kitc-note">{t.noneHere}</p> : body}
        </div>
    );
}

function PartBlock({ part, card }: { part: string; card: CardData }) {
    const about = (tr.cards.kit.about as Record<string, string>)[part];
    return (
        <article class="k-kitc-part" aria-label={part}>
            <header class="k-kitc-part-head">
                <code>{part}</code>
                {about && <span>{about}</span>}
            </header>
            <div class="k-kitc-places">
                {PLACES.map((place) => (
                    <Cell key={place} part={part} place={place} card={card} />
                ))}
            </div>
        </article>
    );
}

/** The table of places itself: a line a part, a column a place. */
function PlaceTable() {
    const t = tr.cards.kit;
    return (
        <div class="k-kitc-table-box">
            <table class="k-kitc-table">
                <thead>
                    <tr>
                        <th scope="col">{t.part}</th>
                        {PLACES.map((place) => (
                            <th key={place} scope="col">
                                {t.places[place]}
                            </th>
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {PARTS.map((part) => (
                        <tr key={part}>
                            <th scope="row">
                                <code>{part}</code>
                            </th>
                            {PLACES.map((place) => {
                                const shown = PLACE_TABLE[part]?.[place] ?? 'none';
                                return (
                                    <td key={place} data-shown={shown}>
                                        {t.shown[shown]}
                                    </td>
                                );
                            })}
                        </tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
}

// ─── A card from every source ────────────────────────────────────────────────────────────────────────────────────

/** The computer's timer as «Сейчас» reads it: going, paused, ringing. */
function timerCard(state: 'going' | 'paused' | 'ringing', now: number): ChatTimerCard {
    const fx = tr.cards.kit.fx;
    const card: Record<string, unknown> =
        state === 'going'
            ? { rings: [{ label: fx.fiveMinutes, endsAt: new Date(now + 178_000).toISOString(), total: 300 }], buttons: [{ text: fx.cancel, tap: 'cancel' }] }
            : state === 'paused'
              ? { cap: fx.pausedLeft, buttons: [{ text: fx.cancel, tap: 'cancel' }] }
              : { cap: fx.ringing, buttons: [{ text: tr.cards.kit.stop, tap: 'stop' }] };
    const view: ClientCardView = {
        id: `timer:kit-${state}`,
        from: { kind: 'timer', id: `kit-${state}` },
        title: state === 'going' ? fx.eggsTimer : fx.teaTimer,
        state: state === 'ringing' ? 'asking' : 'going',
        card,
        updatedAt: now,
    };
    return { kind: 'timer', timer: `kit-${state}`, title: view.title, card: view };
}

/** A clock time of today: «08:17». */
const today = (hours: number, minutes: number): number => {
    const day = new Date();
    day.setHours(hours, minutes, 0, 0);
    return day.getTime();
};

function Source({ about, children }: { about: string; children: ComponentChildren }) {
    return (
        <div class="k-kitc-source">
            <p class="k-kitc-source-about">{about}</p>
            {children}
        </div>
    );
}

/** The made-up timers answer their taps here: nothing reaches the hub. */
const kitTap = (): Promise<unknown> => Promise.resolve({ said: '' });

function Sources({ cards, now }: { cards: Record<string, CardData>; now: number }) {
    const t = tr.cards.kit;
    const fx = t.fx;
    const panel = useContext(PanelContext);
    // The page's apps are made up: «Открыть» stays here.
    const still = useMemo<PanelState | null>(() => (panel ? { ...panel, go: () => undefined } : null), [panel]);
    const station = (minutes: number, label: string): CardData => ({ rings: [{ label, endsAt: new Date(now + minutes * 60_000).toISOString(), total: 300 }] });
    const films = cards.items;
    const two = { ...films, items: (films.items ?? []).slice(0, 2) };
    return (
        <PanelContext.Provider value={still}>
            <TimerTapContext.Provider value={kitTap}>
                <div class="k-kitc-sources">
                    <Source about={t.sources.own}>
                        <Bubble text={fx.answerBitcoin}>
                            <ResultLine card={result(cards.line)} place="inline" more={<More />} />
                        </Bubble>
                    </Source>
                    <Source about={t.sources.station}>
                        <Bubble text={fx.answerTimer}>
                            <ResultLine card={result(station(3, fx.tea))} place="inline" />
                        </Bubble>
                    </Source>
                    <Source about={t.sources.stationPast}>
                        <Bubble text={fx.answerPast}>
                            <ResultLine card={result(station(-2, fx.pasta))} place="inline" />
                        </Bubble>
                    </Source>
                    <Source about={t.sources.app}>
                        <Bubble text={fx.answerSpend} />
                        <ResultLine card={result(cards.donut, { app: 'kit-spending', appTitle: fx.spendApp, onDesk: false })} place="under" more={<More />} />
                    </Source>
                    <Source about={t.sources.appWindow}>
                        <Bubble text={fx.answerSnake} />
                        <ResultLine card={result({}, { app: 'kit-snake', appTitle: fx.snakeApp, onDesk: false })} place="under" />
                    </Source>
                    <Source about={t.sources.server}>
                        <Bubble text={fx.answerFilms} />
                        <ResultLine card={result(films, { from: fx.cinema })} place="under" more={<More />} />
                    </Source>
                    <Source about={t.sources.agent}>
                        <Bubble text={fx.answerTickets} />
                        <WorkRow>
                            <PlacedParts parts={two} place="work" />
                        </WorkRow>
                    </Source>
                    <Source about={t.sources.timer}>
                        <div class="k-kitc-stack">
                            <TimerLine card={timerCard('going', now)} />
                            <TimerLine card={timerCard('paused', now)} />
                            <TimerLine card={timerCard('ringing', now)} />
                        </div>
                    </Source>
                    <Source about={t.sources.timerEnded}>
                        <div class="k-kitc-stack">
                            <TimerLine card={{ kind: 'timer', timer: 'kit-rang', title: fx.teaTimer, end: 'rang', endAt: today(8, 17) }} />
                            <TimerLine card={{ kind: 'timer', timer: 'kit-cancelled', title: fx.eggsTimer, end: 'cancelled' }} />
                            <TimerLine card={{ kind: 'timer', timer: 'kit-missed', title: fx.teaTimer, end: 'missed' }} />
                        </div>
                    </Source>
                    <Source about={t.sources.narrow}>
                        <div class="k-kitc-narrow">
                            <ResultLine card={result(films, { from: fx.cinema })} place="under" more={<More />} />
                        </div>
                    </Source>
                </div>
            </TimerTapContext.Provider>
        </PanelContext.Provider>
    );
}

// ─── The section ─────────────────────────────────────────────────────────────────────────────────────────────────

/** «Карточки по местам»: the theme's switches, the table of places, every part in every place, every source. */
export function KitCards() {
    const t = tr.cards.kit;
    const { theme, mode, setTheme, setMode } = useTheme();
    const [family, setFamily] = useState<Family>('number');
    const [now] = useState(() => Date.now());
    const cards = useMemo(() => fixtures(now), [now, tr.cards.kit.fx]);
    const families = Object.keys(PART_FAMILIES) as Family[];
    return (
        <CardMediaContext.Provider value={KIT_MEDIA}>
            <Section title={t.title}>
                <p class="k-lead">{t.lead}</p>
                <div class="k-kitc-switches">
                    <Segments
                        role="group"
                        size="sm"
                        label={t.theme}
                        value={theme.id === 'minimal' ? 'minimal' : 'glass'}
                        onChange={(id) => setTheme(id)}
                        items={[
                            { id: 'glass', label: t.glass },
                            { id: 'minimal', label: t.minimal },
                        ]}
                    />
                    <Segments
                        role="group"
                        size="sm"
                        label={t.mode}
                        value={mode}
                        onChange={(id) => setMode(id)}
                        items={[
                            { id: 'light', label: t.light },
                            { id: 'dark', label: t.dark },
                        ]}
                    />
                </div>
                <p class="k-small">{t.themeNote}</p>
            </Section>
            <Section title={t.tableTitle}>
                <PlaceTable />
            </Section>
            <Section title={t.partsTitle}>
                <Chips label={t.partsTitle}>
                    {families.map((id) => (
                        <ChipButton key={id} selected={family === id} onClick={() => setFamily(id)}>
                            {t.families[id]}
                        </ChipButton>
                    ))}
                </Chips>
                {PART_FAMILIES[family].map((part) => (
                    <PartBlock key={part} part={part} card={cards[part] ?? {}} />
                ))}
            </Section>
            <Section title={t.sourcesTitle}>
                <Sources cards={cards} now={now} />
            </Section>
        </CardMediaContext.Provider>
    );
}
