// Карточки приложений (docs/plans/bus.md, «Пульт»; детали — gateway/src/bus/cards.rs): функция приложения отдаёт
// данные — число с изменением, подпись, линию, столбики, плитки, картинку, 3D-модель, часы, кольца с отсчётом, доли, строки,
// полоску, поле, кнопки, выбор, переключатель, — а пульт рисует их своими деталями. Кода приложения в пульте нет:
// карточка безопасна, легка и одинакова на столе, в телефоне и в чате. Нажатие зовёт функцию приложения (из его
// contributes.panel.calls) и получает новую карточку — или карточка перечитывается.
// The parts are drawn with the kit of the one interface (docs/plans/one-interface.md, stage 3; boards `Main`,
// `PcDesk`): the main button is dark, a choice is chips, the switch and the field are the kit's.
// Two parts came with the agents' cards (docs/plans/own-agent/result-cards.md, «New card parts»): `items`, things in
// rows with a picture, a link to their site and one button, and `file`, a file of the home's folders (file-part.tsx).

import type { ComponentChildren } from 'preact';
import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { CardSpec, problemOf } from '../api';
import { locale, tr } from '../i18n';
import { KExternal } from '../kit/icons';
import { Button, CardActions, ChipButton, Chips, Input, Progress, Toggle } from '../kit/parts';
import { useMediaSrc } from '../media/links';
import { Model3D } from '../media/model3d';
import { openMedia } from '../media/viewer';
import { usePluginVersion } from '../plugins/versions';
import { useApi } from '../sdk';
import { useOnComputer } from '../voice-input';
import { addressed } from '../words';
import { type CardFile, FilePart } from './file-part';
import { inkOf, LookLayers, lookOf, usePaint } from './look';
import '../kit/areas/cards.css';
import './cards.css';

type Tone = 'up' | 'down' | 'flat';

export interface CardData {
    big?: string;
    delta?: { text: string; tone?: Tone };
    cap?: string;
    line?: { points: number[]; area?: boolean };
    bars?: { points: number[]; labels?: string[] };
    tiles?: Array<{ label: string; value: string; tap?: string; with?: unknown }>;
    /** Из своей папки (`name`) или из папки дома по связи приложения (`address: files/…`). */
    picture?: { name?: string; address?: string; caption?: string };
    /** 3D-модель `.glb` (media/model3d.tsx): своя или из папки дома; `poster` — картинка, пока грузится и где 3D нет. */
    model3d?: { name?: string; address?: string; poster?: { name?: string; address?: string }; caption?: string };
    clocks?: Array<{ label: string; offset: number }>;
    rings?: Array<{ label: string; endsAt: string; total?: number }>;
    shares?: { parts: Array<{ label: string; value: number }> };
    rows?: Array<{ text: string; value?: string; time?: string; delta?: { text: string; tone?: Tone }; mark?: string; tap?: string; with?: unknown }>;
    /** Things in rows, up to 10: a small picture, the title, a line under it, the site of its link, the value, one button. */
    items?: Array<{
        title: string;
        sub?: string;
        value?: string;
        picture?: { name?: string; address?: string };
        /** `https://` only: opens in the person's browser. */
        link?: string;
        button?: { text: string; tap: string; with?: unknown };
    }>;
    /** A file of the home's folders: «Открыть» and «Сохранить в «Документы»» (file-part.tsx). */
    file?: CardFile;
    progress?: { value: number; text?: string };
    input?: { placeholder?: string; submit: string; max?: number };
    buttons?: Array<{ text: string; tap: string; with?: unknown; ink?: boolean }>;
    choice?: { options: Array<{ id: string; text: string }>; selected?: string; tap: string };
    toggle?: { text: string; on: boolean; tap: string };
    empty?: string;
    say?: string;
    /** Вид всего виджета (look.tsx): сцена, цвета, фото фоном, цвет текста. */
    look?: unknown;
}

const PARTS = ['big', 'delta', 'cap', 'line', 'bars', 'tiles', 'picture', 'model3d', 'clocks', 'rings', 'shares', 'rows', 'items', 'file', 'progress', 'input', 'buttons', 'choice', 'toggle', 'empty', 'say', 'look'];

/** Ответ функции — карточка: сама или в поле `card`. Не карточка — null. */
export function cardOf(answer: unknown): CardData | null {
    if (!answer || typeof answer !== 'object' || Array.isArray(answer)) return null;
    const inner = (answer as { card?: unknown }).card;
    const card = inner && typeof inner === 'object' && !Array.isArray(inner) ? inner : answer;
    return Object.keys(card as object).some((key) => PARTS.includes(key)) ? (card as CardData) : null;
}

/**
 * Карточка в словах режима (words.ts, `addressed`): в режиме «Микрофон» её подсказки обращаются к ДиВи, а не к
 * Алисе. Что карточка передаёт обратно приложению (`tap`, `with`, `submit`, `id`) и картинки не трогаются.
 */
function addressedCard(card: CardData): CardData {
    const walk = (value: unknown): unknown => {
        if (typeof value === 'string') return addressed(value);
        if (Array.isArray(value)) return value.map(walk);
        if (!value || typeof value !== 'object') return value;
        return Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, KEEP.includes(key) ? inner : walk(inner)]));
    };
    return walk(card) as CardData;
}

const KEEP = ['tap', 'with', 'submit', 'id', 'picture', 'model3d', 'look', 'link', 'file'];

/** Кнопка карточки нажата: функция и что ей передать. */
type Tap = (fn: string, input?: unknown) => void;

const numbers = (points: unknown): number[] => (Array.isArray(points) ? points.filter((point): point is number => typeof point === 'number' && Number.isFinite(point)) : []);

/** Число для подсказки: «1 234,5». */
const shown = (value: number): string => value.toLocaleString(locale(), { maximumFractionDigits: 2 });

/** Whether the card has a part the panel draws: without one it says «nothing yet». */
export function drawable(card: CardData): boolean {
    return Boolean(
        card.big ||
            card.cap ||
            numbers(card.line?.points).length > 1 ||
            numbers(card.bars?.points).length > 0 ||
            card.tiles?.length ||
            card.picture?.name ||
            card.picture?.address ||
            card.model3d?.name ||
            card.model3d?.address ||
            card.clocks?.length ||
            card.rings?.length ||
            card.shares ||
            card.rows?.length ||
            card.items?.length ||
            card.file?.address ||
            card.progress ||
            card.input ||
            card.buttons?.length ||
            card.choice ||
            card.toggle,
    );
}

function Line({ points, area }: { points: number[]; area?: boolean }) {
    const box = useRef<HTMLDivElement>(null);
    const [at, setAt] = useState<number | null>(null);
    if (points.length < 2) return null;
    const min = Math.min(...points);
    const max = Math.max(...points);
    const span = max - min || 1;
    const x = (index: number): number => (index / (points.length - 1)) * 100;
    const y = (value: number): number => 4 + (1 - (value - min) / span) * 92;
    const path = points.map((value, index) => `${index === 0 ? 'M' : 'L'}${x(index).toFixed(2)},${y(value).toFixed(2)}`).join(' ');
    const move = (event: PointerEvent): void => {
        const rect = box.current?.getBoundingClientRect();
        if (!rect || rect.width === 0) return;
        const share = Math.min(1, Math.max(0, (event.clientX - rect.left) / rect.width));
        setAt(Math.round(share * (points.length - 1)));
    };
    return (
        <div ref={box} class="k-cards-chart" onPointerMove={(event) => move(event as PointerEvent)} onPointerDown={(event) => move(event as PointerEvent)} onPointerLeave={() => setAt(null)}>
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={tr.cards.lineLabel(shown(points[0]), shown(points[points.length - 1]), shown(min), shown(max))}>
                {area && <path d={`${path} L100,100 L0,100 Z`} fill="var(--k-cards-area)" stroke="none" />}
                <path d={path} fill="none" stroke="var(--k-cards-line)" stroke-width="1.75" vector-effect="non-scaling-stroke" stroke-linejoin="round" stroke-linecap="round" />
                {at != null && <line x1={x(at)} x2={x(at)} y1="0" y2="100" stroke="var(--k-sub)" stroke-width="1" vector-effect="non-scaling-stroke" stroke-dasharray="3 3" />}
            </svg>
            {at != null && (
                <span class="k-cards-tip" style={{ left: `${x(at)}%` }}>
                    {shown(points[at])}
                </span>
            )}
        </div>
    );
}

function Bars({ points, labels }: { points: number[]; labels?: string[] }) {
    const [at, setAt] = useState<number | null>(null);
    if (points.length === 0) return null;
    const max = Math.max(...points.map(Math.abs)) || 1;
    return (
        <div>
            <div class="k-cards-chart k-cards-bars" onPointerLeave={() => setAt(null)} role="img" aria-label={tr.cards.barsLabel(points.map(shown).join(', '))}>
                {points.map((value, index) => (
                    <span
                        key={index}
                        class={`k-cards-bar${at == null || at === index ? '' : ' is-dim'}`}
                        onPointerEnter={() => setAt(index)}
                        onPointerDown={() => setAt(index)}
                        style={{ height: `${Math.max(2, (Math.abs(value) / max) * 100)}%` }}
                    />
                ))}
                {at != null && (
                    <span class="k-cards-tip" style={{ left: `${((at + 0.5) / points.length) * 100}%` }}>
                        {labels?.[at] ? `${labels[at]}: ` : ''}
                        {shown(points[at])}
                    </span>
                )}
            </div>
            {labels && labels.length > 0 && (
                <div class="k-cards-labels">
                    {points.map((_, index) => (
                        <span key={index}>{labels[index] ?? ''}</span>
                    ))}
                </div>
            )}
        </div>
    );
}

/** Часы: время по смещению от UTC, тикают раз в 20 с. */
function Clocks({ clocks }: { clocks: NonNullable<CardData['clocks']> }) {
    const [now, setNow] = useState(Date.now());
    useEffect(() => {
        const timer = window.setInterval(() => setNow(Date.now()), 20_000);
        return () => window.clearInterval(timer);
    }, []);
    return (
        <div class="k-cards-clocks">
            {clocks.map((clock, index) => {
                const there = new Date(now + (Number(clock.offset) || 0) * 60_000);
                const time = `${String(there.getUTCHours()).padStart(2, '0')}:${String(there.getUTCMinutes()).padStart(2, '0')}`;
                return (
                    <div key={index} class="k-cards-clock">
                        <b>{time}</b>
                        <span class="k-small">{clock.label}</span>
                    </div>
                );
            })}
        </div>
    );
}

const left = (ms: number): string => {
    if (ms <= 0) return tr.cards.ready;
    const total = Math.ceil(ms / 1000);
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    const seconds = total % 60;
    return hours > 0 ? `${hours}:${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}` : `${minutes}:${String(seconds).padStart(2, '0')}`;
};

/** Кольца с отсчётом: тикают раз в секунду, пока хоть одно идёт. */
function Rings({ rings }: { rings: NonNullable<CardData['rings']> }) {
    const [now, setNow] = useState(Date.now());
    const ends = rings.map((ring) => Date.parse(ring.endsAt));
    const running = ends.some((end) => Number.isFinite(end) && end > now);
    useEffect(() => {
        if (!running) return;
        const timer = window.setInterval(() => setNow(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, [running]);
    const radius = 26;
    const around = 2 * Math.PI * radius;
    return (
        <div class="k-cards-rings">
            {rings.map((ring, index) => {
                const remaining = Number.isFinite(ends[index]) ? ends[index] - now : 0;
                const share = ring.total && ring.total > 0 ? Math.min(1, Math.max(0, remaining / (ring.total * 1000))) : remaining > 0 ? 1 : 0;
                return (
                    <div key={index} class="k-cards-ring">
                        <svg viewBox="0 0 64 64" aria-hidden="true">
                            <circle class="k-cards-ring-track" cx="32" cy="32" r={radius} fill="none" stroke-width="6" />
                            <circle class="k-cards-ring-left" cx="32" cy="32" r={radius} fill="none" stroke-width="6" stroke-linecap="round" stroke-dasharray={`${around}`} stroke-dashoffset={`${around * (1 - share)}`} transform="rotate(-90 32 32)" />
                        </svg>
                        <b>{left(remaining)}</b>
                        <span class="k-small">{ring.label}</span>
                    </div>
                );
            })}
        </div>
    );
}

function Shares({ parts }: { parts: Array<{ label: string; value: number }> }) {
    const kept = parts.filter((part) => typeof part.value === 'number' && part.value > 0).slice(0, 6);
    const total = kept.reduce((sum, part) => sum + part.value, 0);
    if (total <= 0) return null;
    const percent = (value: number): string => `${Math.round((value / total) * 100)} %`;
    return (
        <div>
            <div class="k-cards-shares" role="img" aria-label={kept.map((part) => `${part.label} ${percent(part.value)}`).join(', ')}>
                {kept.map((part, index) => (
                    <span key={index} title={`${part.label}: ${shown(part.value)} (${percent(part.value)})`} style={{ flexGrow: part.value, background: `var(--k-cards-share-${index + 1})` }} />
                ))}
            </div>
            <ul class="k-cards-legend">
                {kept.map((part, index) => (
                    <li key={index}>
                        <i style={{ background: `var(--k-cards-share-${index + 1})` }} />
                        {part.label} · {percent(part.value)}
                    </li>
                ))}
            </ul>
        </div>
    );
}

function Picture({ app, name, address, caption }: { app: string; name?: string; address?: string; caption?: string }) {
    // The media engine's key (gateway/media), as the app for whoever looks: a picture of the home folder made small (its
    // link holds), the app's own picture as it is. Not there (an app that named a file it never downloaded) or not
    // given: said, not an empty space.
    const target = address ?? (name ? `files/app/${app}/${name}` : null);
    const { src: url, failed: missing, retry } = useMediaSrc(target, { app, size: address ? 960 : undefined });
    return (
        <figure class="k-cards-picture">
            {url && <img src={url} alt={caption ?? ''} onError={retry} />}
            {missing && (
                <p class="k-small k-cards-missing" role="status">
                    {tr.cards.pictureMissing(name)}
                </p>
            )}
            {caption && <figcaption class="k-small">{caption}</figcaption>}
        </figure>
    );
}

/** Деталь `model3d`: модель крутится прямо в карточке, «⤢» — в просмотрщике пульта во весь экран. Ключи — как у
 *  картинки: за приложение, для того, кто смотрит. */
function Model3DPart({ app, part }: { app: string; part: NonNullable<CardData['model3d']> }) {
    const target = part.address ?? (part.name ? `files/app/${app}/${part.name}` : null);
    const posterTarget = part.poster?.address ?? (part.poster?.name ? `files/app/${app}/${part.poster.name}` : null);
    const { src } = useMediaSrc(target, { app });
    const { src: poster } = useMediaSrc(posterTarget, { app, size: part.poster?.address ? 960 : undefined });
    const expand = target ? () => void openMedia([{ address: target, title: part.caption }], { app }).catch(() => {}) : undefined;
    return <Model3D src={src} poster={poster} caption={part.caption} onExpand={expand} />;
}

/** Время строки: ISO — «14:05» сегодня или «12 нояб.», иначе как есть. */
function timeWord(time: string): string {
    const at = Date.parse(time);
    if (!Number.isFinite(at) || !/\d{4}-\d{2}-\d{2}/.test(time)) return time;
    const date = new Date(at);
    const today = new Date();
    return date.toDateString() === today.toDateString()
        ? date.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' })
        : date.toLocaleDateString(locale(), { day: 'numeric', month: 'short' });
}

function Delta({ delta }: { delta: { text: string; tone?: Tone } }) {
    return (
        <span class="k-cards-delta" data-tone={delta.tone ?? 'flat'}>
            {delta.tone === 'up' ? '▲ ' : delta.tone === 'down' ? '▼ ' : ''}
            {delta.text}
        </span>
    );
}

function Rows({ rows, tap, busy }: { rows: NonNullable<CardData['rows']>; tap: Tap; busy: boolean }) {
    return (
        <ul class="k-cards-rows">
            {rows.map((row, index) => {
                const body: ComponentChildren = (
                    <>
                        {row.mark && <span class="k-cards-mark" data-mark={row.mark} aria-hidden="true" />}
                        <span class="k-cards-row-text">
                            {row.text}
                            {row.time && <span class="k-cards-row-time"> · {timeWord(row.time)}</span>}
                        </span>
                        {row.delta && <Delta delta={row.delta} />}
                        {row.value && <span class="k-cards-row-value">{row.value}</span>}
                    </>
                );
                return (
                    <li key={index} class="k-cards-row">
                        {row.tap ? (
                            <button type="button" class="k-cards-row-tap" disabled={busy} onClick={() => tap(row.tap!, row.with ?? {})}>
                                {body}
                            </button>
                        ) : (
                            body
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

/**
 * The app a card's file or picture is asked for: a card of the chat and of «Сейчас» (`app="client"`) is the person's
 * own, so they are asked as the person (a work's files, `files/work/…`, open by the chat's right).
 */
const askerOf = (app: string): string | undefined => (app === 'client' ? undefined : app);

/** The site of a thing's link as people read it: «kinopoisk.ru». None for anything but `https://`: it is not shown. */
function siteOf(link: string | undefined): string | null {
    if (!link) return null;
    try {
        const url = new URL(link);
        return url.protocol === 'https:' && url.hostname ? url.hostname.replace(/^www\./, '') : null;
    } catch {
        return null;
    }
}

/** A thing's picture, small: of the app's own folder (`name`) or of the home's (`address`); none loaded, an empty tile. */
function ThingPicture({ app, picture }: { app: string; picture: { name?: string; address?: string } }) {
    const target = picture.address ?? (picture.name ? `files/app/${app}/${picture.name}` : null);
    const { src, retry } = useMediaSrc(target, { app: askerOf(app), size: 160 });
    return <span class="k-cards-item-pic">{src && <img src={src} alt="" loading="lazy" onError={retry} />}</span>;
}

/**
 * The part `items`: a row a thing, its picture on the left, the title with its line and the site of its link under it,
 * the value and one button on the right. The link opens in the person's own browser (a new window: the Mac app hands
 * it to the system's browser); the button calls the card's function as any button does.
 */
function Items({ app, items, tap, busy }: { app: string; items: NonNullable<CardData['items']>; tap: Tap; busy: boolean }) {
    return (
        <ul class="k-cards-items" aria-label={tr.cards.thingsLabel}>
            {items.map((item, index) => {
                const site = siteOf(item.link);
                const button = item.button;
                return (
                    <li key={index} class="k-cards-item">
                        {(item.picture?.name || item.picture?.address) && <ThingPicture app={app} picture={item.picture} />}
                        <span class="k-cards-item-main">
                            <span class="k-cards-item-title">{item.title}</span>
                            {item.sub && <span class="k-cards-item-sub">{item.sub}</span>}
                            {site && (
                                <a class="k-cards-item-site" href={item.link} target="_blank" rel="noopener noreferrer" title={item.link}>
                                    <span>{site}</span>
                                    <KExternal size={12} />
                                </a>
                            )}
                        </span>
                        {(item.value || button) && (
                            <span class="k-cards-item-end">
                                {item.value && <span class="k-cards-item-value">{item.value}</span>}
                                {button && (
                                    <Button size="sm" disabled={busy} onClick={() => tap(button.tap, button.with ?? {})}>
                                        <span class="k-cards-item-button">{button.text}</span>
                                    </Button>
                                )}
                            </span>
                        )}
                    </li>
                );
            })}
        </ul>
    );
}

function Field({ input, tap, busy }: { input: NonNullable<CardData['input']>; tap: Tap; busy: boolean }) {
    const [text, setText] = useState('');
    const send = (): void => {
        const value = text.trim();
        if (!value) return;
        tap(input.submit, { text: value });
        setText('');
    };
    return (
        <form
            class="k-cards-input"
            onSubmit={(event) => {
                event.preventDefault();
                send();
            }}
        >
            <Input
                value={text}
                placeholder={input.placeholder ?? ''}
                maxLength={Math.min(input.max ?? 500, 2000)}
                aria-label={input.placeholder ?? tr.cards.fieldLabel}
                disabled={busy}
                onInput={(event) => setText((event.target as HTMLInputElement).value)}
            />
            <Button kind="dark" type="submit" disabled={busy || !text.trim()}>
                {tr.cards.send}
            </Button>
        </form>
    );
}

/** Карточка по её данным; `tap` — нажатие кнопки, строки, поля, выбора, переключателя. */
export function CardView({ app, card, tap, busy = false }: { app: string; card: CardData; tap: Tap; busy?: boolean }) {
    const lookKey = JSON.stringify(card.look ?? null);
    const look = useMemo(() => lookOf(card.look), [lookKey]);
    // В рамке стола вид красит весь виджет; без рамки (черновик, чат) — свою коробку.
    const framed = usePaint(app, look);
    const line = numbers(card.line?.points).slice(0, 200);
    const bars = numbers(card.bars?.points).slice(0, 60);
    // A painted card writes light or dark whatever the panel's theme, framed or not.
    const ink = look ? inkOf(look).ink : null;
    const content = (
        <div class={`k-cards${ink ? ` is-ink-${ink}` : ''}`}>
            {(card.big || card.delta) && (
                <div class="k-cards-head">
                    {card.big && <span class="k-cards-big">{card.big}</span>}
                    {card.delta && <Delta delta={card.delta} />}
                </div>
            )}
            {card.cap && <p class="k-sub">{card.cap}</p>}
            {line.length > 1 && <Line points={line} area={card.line?.area} />}
            {bars.length > 0 && <Bars points={bars} labels={card.bars?.labels} />}
            {card.tiles && card.tiles.length > 0 && (
                <div class="k-cards-tiles">
                    {card.tiles.slice(0, 8).map((tile, index) => (
                        <div key={index} class="k-cards-tile">
                            <span class="k-small">{tile.label}</span>
                            <b>{tile.value}</b>
                        </div>
                    ))}
                </div>
            )}
            {(card.picture?.name || card.picture?.address) && <Picture app={app} name={card.picture.name} address={card.picture.address} caption={card.picture.caption} />}
            {(card.model3d?.name || card.model3d?.address) && <Model3DPart app={app} part={card.model3d} />}
            {card.clocks && card.clocks.length > 0 && <Clocks clocks={card.clocks.slice(0, 6)} />}
            {card.rings && card.rings.length > 0 && <Rings rings={card.rings.slice(0, 6)} />}
            {card.shares && <Shares parts={card.shares.parts ?? []} />}
            {card.rows && card.rows.length > 0 && <Rows rows={card.rows.slice(0, 50)} tap={tap} busy={busy} />}
            {card.items && card.items.length > 0 && <Items app={app} items={card.items.slice(0, 10)} tap={tap} busy={busy} />}
            {card.file?.address && <FilePart file={card.file} asker={askerOf(app)} />}
            {card.progress && (
                <div class="k-cards-progress">
                    <Progress value={Math.min(1, Math.max(0, card.progress.value)) * 100} label={card.progress.text ?? tr.cards.progress} />
                    {card.progress.text && <span class="k-small">{card.progress.text}</span>}
                </div>
            )}
            {card.choice && (
                <Chips>
                    {card.choice.options.slice(0, 8).map((option) => (
                        <ChipButton key={option.id} selected={card.choice!.selected === option.id} disabled={busy} onClick={() => tap(card.choice!.tap, { id: option.id })}>
                            {option.text}
                        </ChipButton>
                    ))}
                </Chips>
            )}
            {card.toggle && (
                <div class="k-cards-toggle">
                    <span>{card.toggle.text}</span>
                    <Toggle checked={!!card.toggle.on} label={card.toggle.text} disabled={busy} onChange={(on) => tap(card.toggle!.tap, { on })} />
                </div>
            )}
            {card.input && <Field input={card.input} tap={tap} busy={busy} />}
            {card.buttons && card.buttons.length > 0 && (
                <CardActions>
                    {card.buttons.slice(0, 4).map((button, index) => (
                        <Button key={index} kind={button.ink ? 'dark' : 'plain'} disabled={busy} onClick={() => tap(button.tap, button.with ?? {})}>
                            {button.text}
                        </Button>
                    ))}
                </CardActions>
            )}
            {!drawable(card) && <p class="k-small">{card.empty ?? tr.cards.nothingYet}</p>}
        </div>
    );
    if (!look || framed) return content;
    return (
        <div class="k-cards-painted">
            <LookLayers app={app} look={look} />
            <div class="k-cards-painted-body">{content}</div>
        </div>
    );
}

/** Не чаще: перечитывать карточку по своему таймеру. */
const MIN_REFRESH_S = 10;

/** Карточка приложения на столе: зовёт его функцию за данными, перечитывает с переменами его пакета и по таймеру. */
export function AppCard({ app, spec }: { app: string; spec: CardSpec }) {
    const { call } = useApi(app);
    const version = usePluginVersion(app);
    const [card, setCard] = useState<CardData | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [nonce, setNonce] = useState(0);
    const computer = useOnComputer();
    const shown = useMemo(() => card && (computer ? addressedCard(card) : card), [card, computer]);
    useEffect(() => {
        let alive = true;
        call(spec.function, {})
            .then((answer) => {
                if (!alive) return;
                const next = cardOf(answer);
                setCard(next);
                setError(next ? null : tr.cards.notACard(spec.function));
            })
            .catch((e) => alive && setError(problemOf(e)));
        return () => {
            alive = false;
        };
    }, [app, spec.function, version, nonce, call]);
    const every = spec.refreshS ? Math.max(MIN_REFRESH_S, spec.refreshS) : 0;
    useEffect(() => {
        if (!every) return;
        const timer = window.setInterval(() => {
            if (document.visibilityState === 'visible') setNonce((n) => n + 1);
        }, every * 1000);
        return () => window.clearInterval(timer);
    }, [every]);
    const tap = useMemo<Tap>(
        () => (fn, input = {}) => {
            setBusy(true);
            setError(null);
            call(fn, input)
                .then((answer) => {
                    const next = cardOf(answer);
                    if (next) setCard(next);
                    else setNonce((n) => n + 1);
                })
                .catch((e) => setError(problemOf(e)))
                .finally(() => setBusy(false));
        },
        [call],
    );
    if (!card && !error) return <p class="k-small">{tr.cards.loading}</p>;
    return (
        <div class="k-cards-app">
            {shown && <CardView app={app} card={shown} tap={tap} busy={busy} />}
            {error && (
                <p class="k-small k-cards-error" role="alert">
                    {error}
                </p>
            )}
        </div>
    );
}
