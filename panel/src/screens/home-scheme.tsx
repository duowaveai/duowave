// The scheme of the home on «Дом» (docs/plans/home-scheme.md): the hub in the middle, the devices around it, the wall and
// what stands behind it, the lines with what goes along them and what leaves the home. Everything on it comes from what
// «Дом» reads already (who-does.tsx, home-devices.ts); scheme-model.ts counts where things stand and what lights up,
// home-scheme-cards.tsx tells of what is pressed. The scheme changes nothing itself: it leads to the page of a thing.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'preact/hooks';

import type { HomeDevices, RequestView } from '../api';
import { pairOf } from '../device-word';
import { giverNow, useHelpers } from '../helpers';
import { centreOf, deviceStateWords, useHome } from '../home-devices';
import { tr } from '../i18n';
import { IconMoon } from '../icons';
import { KGlobe, KHome, KPlus } from '../kit/icons';
import { useUid } from '../kit/uid';
import { usePanel } from '../shell/context';
import type { StationStage } from '../stations';
import { useReducedMotion } from '../stations/kit';
import { onComputer } from '../voice-input';
import { backupPlace } from './brain-backup';
import { CharAvatar } from './characters';
import { inCalls, knownServices } from './cloud-services';
import { DeviceChips, openDevice } from './device-parts';
import { ADD, addable } from './devices';
import { SchemePanel } from './home-scheme-cards';
import { inLiveCall } from './live-talk';
import { useRooms } from './room-card';
import {
    BESIDE,
    type Circle,
    type Doers,
    type Focus,
    type Leaves,
    type Line,
    type Lit,
    type PhraseStep,
    type Scheme,
    type ServiceWork,
    type Widths,
    circleOf,
    doerOfRow,
    endsOf,
    fallsOf,
    leavesFor,
    litOf,
    marked,
    namesFit,
    pillsOf,
    schemeOf,
    sleeps,
    stepsOf,
    stretchesOf,
    thinkerOf,
    yandexSpare,
} from './scheme-model';
import { CirclePicture, type Example, type PhraseWay, type SchemeData, deviceOf, devicesOf, markOf, nameOf, saidOf, whoAnswers, wordFor } from './scheme-parts';
import type { FallInput } from './turbo-model';
import type { Connected, WorksNow } from './who-does';
import '../kit/areas/home-scheme.css';

/** How long a step of a phrase stands while its way goes by itself. */
const STEP_MS = 2400;

/** So much of the card under the picture, with the dock below it, is seen after a press; the picture stands under the page's head. */
const CARD_SEEN = 210;
const HEAD = 84;

/** A circle up to this radius has the smaller words. */
const SMALL = 34;

/** What the speaker's own picture does at a step. */
const STAGE: Record<PhraseStep['kind'], StationStage> = { heard: 'listen', recognize: 'think', think: 'think', tool: 'think', voice: 'think', said: 'speak' };

/** The width given to the scheme: its picture is made for it. */
function useWidth(ref: { current: HTMLDivElement | null }): number {
    const [width, setWidth] = useState(0);
    useLayoutEffect(() => {
        const place = ref.current;
        if (!place) return;
        const read = (): void => setWidth(Math.floor(place.clientWidth));
        read();
        const seen = new ResizeObserver(read);
        seen.observe(place);
        return () => seen.disconnect();
    }, []);
    return width;
}

/** What was pressed is still there: a device gathered with others since is in their circle; a removed one is not pressed. */
function settled(focus: Focus, scheme: Scheme): Focus {
    if (focus.at === 'circle' && !scheme.circles.some((circle) => circle.key === focus.key)) {
        const now = circleOf(scheme, focus.key);
        return now ? { at: 'circle', key: now.key } : { at: 'all' };
    }
    if (focus.at === 'sleep' && !circleOf(scheme, focus.device)) return { at: 'all' };
    return focus;
}

export function HomeScheme({ home, works, connected }: { home: HomeDevices; works: WorksNow; connected: Connected }) {
    const panel = usePanel();
    const { mine } = useHome();
    const { view } = useHelpers();
    const rooms = useRooms(home.devices.some((device) => device.kind === 'station'));
    const place = useRef<HTMLDivElement>(null);
    const width = useWidth(place);
    const still = useReducedMotion();
    const [focus, setFocus] = useState<Focus>({ at: 'all' });
    const [way, setWay] = useState<PhraseWay | null>(null);

    const { talk } = works;
    const known = talk.view ? knownServices(talk.view) : [];
    const doers: Doers = {
        hearing: marked(doerOfRow(giverNow(view, 'hearing'), view, home), known),
        model: thinkerOf(giverNow(view, 'model'), works.brain, view, home),
        voice: marked(doerOfRow(giverNow(view, 'voice'), view, home), known),
        works: doerOfRow(giverNow(view, 'works'), view, home),
    };
    const cloudOn = (id: string): boolean => connected.connectors?.some((entry) => entry.manifest.id === id && entry.manifest.cloud && (entry.status.state === 'ready' || entry.status.state === 'configured')) ?? false;
    const fall: FallInput = {
        station: panel.health?.placement?.role === 'station',
        computer: onComputer(),
        mode: panel.health?.panelMode,
        away: view?.away ?? 'home',
        cloudEar: cloudOn('asr'),
        cloudVoice: cloudOn('tts'),
    };
    const calls = talk.view ? inCalls(talk.view) : undefined;
    const words = inLiveCall(talk);
    const data: SchemeData = {
        home,
        mine: mine?.id,
        doers,
        known,
        live: calls && words ? { ...calls, words } : undefined,
        rows: works.rows,
        connected,
        view,
        stations: panel.stations,
        current: panel.current,
        rooms,
        mode: panel.health?.panelMode,
        falls: (device) => (view ? fallsOf(device, { ...fall, view, home, doers, backup: works.brain ? backupPlace(works.brain) : null }) : []),
    };
    const scheme = width > 0 ? schemeOf({ home, doers, live: data.live, connected: connected.names ?? [], yandex: yandexSpare(home, fall), width }) : null;
    const shown: Focus = scheme ? settled(focus, scheme) : { at: 'all' };
    const example: Example | undefined = shown.at === 'sleep' ? { asleep: shown.device, falls: data.falls(shown.device) } : undefined;

    const look = (next: Focus): void => {
        if (next.at !== 'step') setWay(null);
        setFocus(next);
    };
    /** «Вся схема» goes away with its card: the keyboard returns to the circle that was pressed. */
    const back = (): void => {
        const from = shown.at === 'circle' && place.current?.querySelector('.k-sch-panel')?.contains(document.activeElement) ? shown.key : null;
        look({ at: 'all' });
        if (from) requestAnimationFrame(() => place.current?.querySelector<HTMLElement>(`[data-circle="${CSS.escape(from)}"]`)?.focus());
    };
    const pressed = shown.at !== 'all';
    useEffect(() => {
        if (!pressed) return;
        const onKey = (event: KeyboardEvent): void => {
            if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('[role="dialog"], [role="menu"]')) return;
            look({ at: 'all' });
        };
        window.addEventListener('keydown', onKey);
        return () => window.removeEventListener('keydown', onKey);
    }, [pressed]);

    const step = shown.at === 'step' ? shown.step : -1;
    useEffect(() => {
        if (!way?.plays || step < 0 || step >= way.steps.length - 1) return;
        const timer = window.setTimeout(() => setFocus({ at: 'step', step: step + 1 }), STEP_MS);
        return () => window.clearTimeout(timer);
    }, [way, step]);
    /** With reduced motion nothing goes by itself: the steps wait for presses. */
    const play = (request: RequestView): void => {
        setWay({ request, steps: stepsOf(request, home, mine?.id), plays: !still });
        setFocus({ at: 'step', step: 0 });
    };

    // Where the card stands under the picture, a press brings both into sight: what lit up and the beginning of its words.
    const beside = width >= BESIDE;
    const told = shown.at === 'circle' ? shown.key : shown.at === 'sleep' ? `sleep:${shown.device}` : shown.at === 'step' ? 'way' : null;
    useEffect(() => {
        const stage = place.current?.querySelector<HTMLElement>('.k-sch-stage');
        const card = place.current?.querySelector('.k-sch-panel');
        if (!told || beside || !stage || !card) return;
        const [top, under] = [stage.getBoundingClientRect().top, card.getBoundingClientRect().top];
        const wanted = Math.min(HEAD, window.innerHeight - CARD_SEEN - (under - top));
        if (top >= wanted && under <= window.innerHeight - CARD_SEEN) return;
        stage.style.scrollMarginTop = `${wanted}px`;
        stage.scrollIntoView({ block: 'start', behavior: still ? 'auto' : 'smooth' });
    }, [told, beside]);

    const lit = scheme ? litOf(scheme, shown, { home, doers, known, mine: mine?.id, steps: way?.steps, falls: example?.falls }) : null;
    return (
        <div class="k-sch" ref={place}>
            {scheme && lit && (
                <div class={`k-sch-box${beside ? ' is-beside' : ''}${scheme.tall ? ' is-tall' : ''}`}>
                    <Picture
                        scheme={scheme}
                        lit={lit}
                        focus={shown}
                        data={data}
                        example={example}
                        way={way}
                        onPick={(key) => (shown.at === 'circle' && shown.key === key ? back() : look({ at: 'circle', key }))}
                        onBack={back}
                        onAdd={() => openDevice(panel, ADD)}
                    />
                    <SchemePanel
                        scheme={scheme}
                        focus={shown}
                        data={data}
                        example={example}
                        way={way}
                        onLook={look}
                        onStep={(at) => {
                            setWay((now) => now && { ...now, plays: false });
                            setFocus({ at: 'step', step: at });
                        }}
                        onPlay={play}
                        onBack={back}
                    />
                </div>
            )}
        </div>
    );
}

// ─── The picture ─────────────────────────────────────────────────

const px = (value: number): string => `${Math.round(value * 10) / 10}px`;

/** How wide words are as they are drawn: «Text geht raus» is not as long as «уходит текст». */
function widthOf(): (text: string, size: number, weight: number) => number {
    const pen = document.createElement('canvas').getContext('2d');
    const family = getComputedStyle(document.body).fontFamily;
    return (text, size, weight) => {
        if (!pen) return text.length * size * 0.56;
        pen.font = `${weight} ${size}px ${family}`;
        return Math.ceil(pen.measureText(text).width);
    };
}

/** The widths of the lines a text takes in its place under a circle, two at the most. */
function linesOf(text: string, room: number, wide: (text: string) => number): number[] {
    const lines: string[] = [];
    for (const word of text.split(' ').filter(Boolean)) {
        const longer = lines.length ? `${lines[lines.length - 1]} ${word}` : word;
        if (lines.length && wide(longer) <= room) lines[lines.length - 1] = longer;
        else lines.push(word);
    }
    return lines.slice(0, 2).map((line) => Math.min(wide(line), room));
}

interface PictureProps {
    scheme: Scheme;
    lit: Lit;
    focus: Focus;
    data: SchemeData;
    example?: Example;
    way: PhraseWay | null;
    onPick: (key: string) => void;
    onBack: () => void;
    onAdd: () => void;
}

function Picture({ scheme, lit, focus, data, example, way, onPick, onBack, onAdd }: PictureProps) {
    const s = tr.scheme;
    const { tall, w, h, wall } = scheme;
    const centre = centreOf(data.home);
    const circles = new Map(scheme.circles.map((circle) => [circle.key, circle]));
    const step = focus.at === 'step' ? way?.steps[focus.step] : undefined;
    const ear = step ? circleOf(scheme, step.ear)?.key : undefined;
    const may = addable();
    const adds = may.station || may.computer || may.phone;
    /** A line that is drawn now: the spare ways of several speakers only while they are looked at. */
    const drawn = scheme.lines.filter((line) => !line.quiet || lit.shown.includes(line.key));
    const quiet = (line: Line): boolean => lit.circles !== null && !example && !(line.key in lit.lines) && !lit.shown.includes(line.key) && !lit.waits.includes(line.key);
    const said = step?.kind === 'heard' ? way?.request.text : step?.kind === 'said' ? way?.request.answer : undefined;
    const speaks = ear ? circles.get(ear) : undefined;
    const wide = useMemo(widthOf, []);
    const widths = (short: boolean): Widths => ({
        words: (circle) => {
            const lines = linesOf(saidOf(circle, data).text ?? '', circle.w, (text) => wide(text, 12, 400));
            return { name: wide(nameOf(circle, data, short), circle.r <= SMALL ? 13 : 14, 600), said: Math.max(0, ...lines), lines: lines.length };
        },
        leaves: (leaves) => wide(leavesWords(leaves, tall), 12, 500) + 24,
        add: adds ? wide(s.add, 12, 400) : 0,
    });
    // «Колонка «Гостиная»» under every speaker, or, where one of them has no room for it, «Гостиная» under all.
    const speakers = scheme.circles.filter((circle) => circle.kind === 'device' && deviceOf(data, circle.devices[0])?.kind === 'station');
    const short = !namesFit(scheme, speakers, widths(false));
    return (
        <div
            class={`k-sch-stage${example ? ' is-example' : ''}`}
            // The ground goes on past the picture where the page is wider than it.
            style={{ background: tall ? `linear-gradient(180deg, var(--k-sch-home) ${wall}px, var(--k-sch-out) 0)` : `linear-gradient(90deg, var(--k-sch-home) calc(50% + ${wall - w / 2}px), var(--k-sch-out) 0)` }}
            role="group"
            aria-label={s.picture}
            // A press on an empty place goes back; Escape and «Вся схема» do the same.
            onClick={(event) => {
                if (focus.at !== 'all' && !(event.target as Element).closest('button, [data-line]')) onBack();
            }}
        >
            <div class="k-sch-picture" style={{ width: px(w), height: px(h) }}>
                <Lines scheme={scheme} lines={drawn} lit={lit} widths={widths(short)} quiet={quiet} onPick={onPick} />
                <span class="k-sch-caption" style={tall ? { left: '14px', top: '12px' } : { left: '18px', top: '16px' }}>
                    <KHome size={16} />
                    {centre?.kind === 'server' ? s.yours : s.inside}
                </span>
                <span class="k-sch-caption" style={tall ? { left: '14px', top: px(h - 32) } : { left: px(wall + 18), top: '16px' }}>
                    <KGlobe size={16} />
                    {s.internet}
                </span>
                {pillsOf(scheme, widths(short)).map((pill) => {
                    const line = drawn.find((entry) => entry.key === pill.line);
                    const leaves = line && leavesNow(line, lit, data, example);
                    // On a phone a pill stands only where something goes out.
                    if (!line || !leaves || (tall && leaves.length === 0)) return null;
                    return (
                        <span key={pill.line} class={`k-sch-pill${quiet(line) ? ' is-dim' : ''}${leaves.length === 0 ? ' is-none' : ''}`} style={{ left: px(pill.x), top: px(pill.y) }} aria-hidden="true">
                            {leavesWords(leaves, tall)}
                        </span>
                    );
                })}
                {drawn.map((line) => {
                    const word = lit.words[line.key];
                    const from = circles.get(line.from);
                    const to = circles.get(line.to);
                    if (!word || !from || !to) return null;
                    const { x1, y1, x2, y2 } = endsOf(from, to);
                    return (
                        <span key={line.key} class="k-sch-word" style={{ left: px((x1 + x2) / 2), top: px((y1 + y2) / 2) }} aria-hidden="true">
                            {s.goes[word]}
                        </span>
                    );
                })}
                {scheme.circles.map((circle) => (
                    <Node
                        key={circle.key}
                        circle={circle}
                        data={data}
                        short={short}
                        example={example}
                        hub={circle.key === scheme.hub}
                        on={focus.at === 'circle' && focus.key === circle.key}
                        ring={lit.ring.includes(circle.key)}
                        dim={lit.circles !== null && !lit.circles.includes(circle.key) && lit.asleep !== circle.key}
                        leaves={scheme.lines.filter((line) => line.to === circle.key && line.leaves?.length).flatMap((line) => line.leaves ?? [])}
                        stage={step && ear === circle.key ? STAGE[step.kind] : 'idle'}
                        waves={!!step && ear === circle.key && (step.kind === 'heard' || step.kind === 'said')}
                        onPick={() => onPick(circle.key)}
                    />
                ))}
                {adds && (
                    <button type="button" class={`k-sch-add${lit.circles ? ' is-dim' : ''}`} style={{ left: px(scheme.add.x - scheme.add.r), top: px(scheme.add.y - scheme.add.r), width: px(scheme.add.r * 2), height: px(scheme.add.r * 2) }} onClick={onAdd}>
                        <KPlus size={18} />
                        <span>{s.add}</span>
                    </button>
                )}
                {said?.trim() && speaks && !tall && <Bubble circle={speaks} scheme={scheme} text={said.trim()} />}
                {example && <ExampleMark scheme={scheme} data={data} asleep={example.asleep} />}
                {!tall && <Legend scheme={scheme} lines={drawn} data={data} example={example} />}
            </div>
        </div>
    );
}

/** What leaves the home along a line now, or in the example: nothing by a hub asleep, and Yandex gets what it did. */
function leavesNow(line: Line, lit: Lit, data: SchemeData, example?: Example): Leaves[] | undefined {
    if (lit.waits.includes(line.key) || line.state === 'waits') return undefined;
    if (!example || line.to !== 'yandex' || !(line.key in lit.lines)) return line.leaves;
    if (example.asleep === data.home.centre) return ['sound'];
    const works = example.falls.filter((fall) => fall.by === 'yandex' || fall.by === 'alice').map((fall) => fall.work);
    return leavesFor(works.filter((work): work is ServiceWork => work !== 'works'));
}

function leavesWords(leaves: Leaves[], tall: boolean): string {
    const s = tr.scheme;
    const words = tall ? s.goes : s.leaves;
    if (leaves.length === 0) return s.leaves.none;
    return leaves.includes('sound') && leaves.includes('text') ? words.both : words[leaves[0]];
}

/** The rings of the hub, the wall and the lines. A line takes a press as wide as a finger and opens the one at its end. */
function Lines({ scheme, lines, lit, widths, quiet, onPick }: { scheme: Scheme; lines: Line[]; lit: Lit; widths: Widths; quiet: (line: Line) => boolean; onPick: (key: string) => void }) {
    const inside = `sch-${useUid()}`;
    const { tall, w, h, wall, gap } = scheme;
    const circles = new Map(scheme.circles.map((circle) => [circle.key, circle]));
    const hub = circles.get(scheme.hub);
    return (
        <svg class="k-sch-lines" width={w} height={h} viewBox={`0 0 ${w} ${h}`} aria-hidden="true">
            <clipPath id={inside}>
                <rect width={tall ? w : wall} height={tall ? wall : h} />
            </clipPath>
            <g clip-path={`url(#${inside})`}>{hub && scheme.rings.map((ring) => <circle key={ring.r} class="k-sch-ring" cx={hub.x} cy={hub.y} r={ring.r} style={{ '--o': ring.o }} />)}</g>
            {/* On past the picture where the card beside it is higher. */}
            <path class="k-sch-wall" d={tall ? `M0 ${wall}H${w}` : gap ? `M${wall} 0V${gap[0]}M${wall} ${gap[1]}V${h * 2}` : `M${wall} 0V${h * 2}`} />
            {lines.map((line) => {
                const d = stretchesOf(scheme, line, widths)
                    .map(({ x1, y1, x2, y2 }) => `M${x1} ${y1}L${x2} ${y2}`)
                    .join('');
                const way = lit.lines[line.key];
                const state = way ? 'go' : lit.waits.includes(line.key) ? 'waits' : line.state;
                return (
                    <g key={line.key} class={quiet(line) ? 'is-dim' : undefined} data-line={line.key}>
                        <path class={`k-sch-line is-${state}`} d={d} />
                        {way && <path class={`k-sch-run${way < 0 ? ' is-back' : ''}`} d={d} />}
                        <path class="k-sch-press" d={d} onClick={() => onPick(line.who)} />
                    </g>
                );
            })}
        </svg>
    );
}

interface NodeProps {
    circle: Circle;
    data: SchemeData;
    /** The speakers' whole names have no room: «Гостиная» alone. */
    short: boolean;
    example?: Example;
    hub: boolean;
    on: boolean;
    ring: boolean;
    dim: boolean;
    /** What leaves the home to it, for its name read aloud: the pill on the wall is only drawn. */
    leaves: Leaves[];
    stage: StationStage;
    waves: boolean;
    onPick: () => void;
}

/** A circle: the picture of a device or a plain sign, who answers there, its dot or the moon, its name and what it does. */
function Node({ circle, data, short, example, hub, on, ring, dim, leaves, stage, waves, onPick }: NodeProps) {
    const { x, y, r, w, words } = circle;
    const device = circle.kind === 'device' ? deviceOf(data, circle.devices[0]) : undefined;
    const name = nameOf(circle, data);
    const said = saidOf(circle, data, example);
    const mark = markOf(circle, data, example);
    const asleep = !!device && (device.state === 'asleep' || example?.asleep === device.id);
    // The hub says who it is by its marks; what it does stands in its card.
    const chips = hub && device && !asleep && !sleeps(device);
    const who = device && !asleep ? whoAnswers(data, device) : null;
    const state = device && !said.warn ? deviceStateWords(device) : undefined;
    const label = [name, hub ? tr.setHome.chipHub : undefined, chips ? undefined : said.text, state, leaves.length ? leavesWords(leaves, false) : undefined].filter(Boolean).join(', ');
    const cls = ['k-sch-node', hub && 'is-hub', on && 'is-on', ring && 'is-ring', dim && 'is-dim', asleep && 'is-asleep', r <= SMALL && 'is-small', (circle.out || (circle.kind !== 'device' && circle.kind !== 'group' && circle.kind !== 'relay')) && 'is-out'].filter(Boolean).join(' ');
    return (
        <button type="button" class={cls} data-circle={circle.key} style={{ left: px(x - r), top: px(y - r), width: px(r * 2), height: px(r * 2) }} aria-pressed={on} aria-label={label} onClick={onPick}>
            {waves && (
                <span class="k-sch-waves" aria-hidden="true">
                    <i />
                    <i />
                    <i />
                </span>
            )}
            <span class="k-sch-disc" aria-hidden="true">
                <CirclePicture circle={circle} data={data} asleep={asleep} stage={stage} />
            </span>
            {who && (
                <span class="k-sch-face" style={{ left: px(r * 0.22), top: px(r * 1.56) }}>
                    <CharAvatar character={who.character} station={!who.character} title={who.title} src={who.character?.avatar} color={who.character?.color} size={r >= 50 ? 44 : 32} />
                </span>
            )}
            <span class={`k-sch-mark is-${mark}`} style={{ left: px(r * 1.74), top: px(r * 1.74) }} aria-hidden="true">
                {mark === 'moon' && <IconMoon size={r > SMALL ? 14 : 12} />}
            </span>
            <span class={`k-sch-words is-${words}`} style={{ width: px(w) }} aria-hidden="true">
                <b title={name}>{nameOf(circle, data, short)}</b>
                {chips && device ? (
                    <span class="k-sch-chips">
                        <DeviceChips device={device} mine={device.id === data.mine} />
                    </span>
                ) : (
                    said.text && <small class={said.warn ? 'is-warn' : undefined}>{said.text}</small>
                )}
            </span>
        </button>
    );
}

/** What was said, over the one who heard it, or the answer. */
function Bubble({ circle, scheme, text }: { circle: Circle; scheme: Scheme; text: string }) {
    const above = circle.words === 'below';
    const half = 118;
    const x = Math.min(Math.max(circle.x, half), scheme.w - half);
    return (
        <span class={`k-sch-bubble is-${above ? 'above' : 'below'}`} style={{ left: px(x), top: px(above ? circle.y - circle.r - 14 : circle.y + circle.r + 14), '--tail': px(circle.x - x) }} aria-hidden="true">
            <span>{text}</span>
        </span>
    );
}

/** «Так будет, если Мак уснёт»: over the picture, or under it where a name stands there. */
function ExampleMark({ scheme, data, asleep }: { scheme: Scheme; data: SchemeData; asleep: string }) {
    const device = deviceOf(data, asleep);
    if (!device) return null;
    const x = scheme.tall ? scheme.w / 2 : scheme.wall / 2;
    const taken = !scheme.tall && scheme.circles.some((circle) => circle.words === 'above' && Math.abs(circle.x - x) < 150);
    return (
        <span class="k-sch-example" style={{ left: px(x), top: px(scheme.tall ? 10 : taken ? scheme.h - 64 : 12) }} role="status">
            <IconMoon size={16} />
            {pairOf(tr.scheme.example, wordFor(data, device))}
        </span>
    );
}

/** What the lines mean, only those that are on the picture. */
function Legend({ scheme, lines, data, example }: { scheme: Scheme; lines: Line[]; data: SchemeData; example?: Example }) {
    const s = tr.scheme;
    const waits = example
        ? deviceOf(data, example.asleep)
        : lines
              .filter((line) => line.state === 'waits')
              .flatMap((line) => devicesOf(data, scheme.circles.find((circle) => circle.key === line.to) ?? scheme.circles[0]))
              .find((device) => device.kind === 'computer' && device.state === 'asleep');
    const entry = (kind: string, words: ComponentChildren) => (
        <span>
            <svg width="26" height="6" viewBox="0 0 26 6">
                <path class={`k-sch-line is-${kind}`} d="M2 3H24" />
            </svg>
            {words}
        </span>
    );
    return (
        <span class="k-sch-legend" aria-hidden="true">
            {entry('now', example ? s.legendWorks : s.legendNow)}
            {!example && lines.some((line) => line.state === 'spare') && entry('spare', s.legendSpare)}
            {waits && entry('waits', pairOf(s.legendWaits, wordFor(data, waits)))}
        </span>
    );
}
