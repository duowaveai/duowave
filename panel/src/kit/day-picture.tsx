// The home's day as a picture (owner, 22.12, after Claude Duet's «Notifications»; a drawn landscape was too much of a
// cartoon, a bare sky too strict, this is the middle): a soft land under the sky of the whole day, midnight to midnight,
// with dawn and dusk in their hours. The sun stands on its way where now is and sets behind the hills. Over the quiet
// hours it is night, with a moon and stars, and two handles on its edges move them. The dots at the foot are what is
// planned for the day. The picture's time runs from left to right in every language.

import { useRef } from 'preact/hooks';

import { locale } from '../i18n/format';
import './areas/day-picture.css';

export interface Quiet {
    /** Minutes after midnight; `from` after `to` goes over midnight. */
    from: number;
    to: number;
}

export interface DayMark {
    minute: number;
    title: string;
}

const DAY = 24 * 60;
/** A handle's step by the pointer and by an arrow key. */
const STEP = 15;
/** The least the quiet hours and the day take: the two handles never meet (from = to means none). */
const LEAST = 60;

const wrap = (minute: number): number => ((minute % DAY) + DAY) % DAY;
const percent = (minute: number): number => (minute / DAY) * 100;

/** A time of the day as the panel's language writes it: «23:00», «11:00 PM». */
export function dayTime(minute: number): string {
    return new Intl.DateTimeFormat(locale(), { hour: '2-digit', minute: '2-digit', timeZone: 'UTC' }).format(new Date(wrap(minute) * 60_000));
}

/** An hour of the scale: «06», «6 AM». */
function hourWord(hour: number): string {
    return new Intl.DateTimeFormat(locale(), { hour: 'numeric', timeZone: 'UTC' }).format(new Date((hour % 24) * 3_600_000));
}

/** The parts of the picture between two times: one, or two when it goes over midnight. */
function parts(from: number, to: number): Array<[number, number]> {
    if (from === to) return [];
    return from < to ? [[from, to]] : ([[0, to], [from, DAY]] as Array<[number, number]>).filter(([a, b]) => b > a);
}

/** The middle of the wider part, where its moon and its words stand. */
function middle(all: Array<[number, number]>): { at: number; wide: number } {
    const [a, b] = all.reduce((best, part) => (part[1] - part[0] > best[1] - best[0] ? part : best), [0, 0] as [number, number]);
    return { at: (a + b) / 2, wide: b - a };
}

/** The sun's way in the picture's own units: highest at noon, lowest at midnight, over the horizon from 6 to 18. */
const WIDE = 960;
const HIGH = 190;
const HORIZON = 122;
const RISE = 64;
const sunAt = (minute: number): number => HORIZON + RISE * Math.cos((minute / DAY) * 2 * Math.PI);
const WAY = Array.from({ length: 97 }, (_, index) => `${index ? 'L' : 'M'}${index * (WIDE / 96)} ${sunAt(index * 15).toFixed(1)}`).join(' ');

/** The hills from the far to the near one: each is lighter at its foot, as in a haze. */
const HILLS: Array<{ line: string; top: string; foot: string }> = [
    { line: 'M0 132 C90 112 170 118 262 128 S420 104 520 116 690 134 790 116 900 112 960 124', top: '#a3c1cd', foot: '#c9dad9' },
    { line: 'M0 150 C130 126 240 146 360 148 S560 124 690 140 860 150 960 138', top: '#7fa9a6', foot: '#a9c7ba' },
    { line: 'M0 164 C170 148 300 170 470 162 S760 150 960 166', top: '#5c8d80', foot: '#7ba793' },
];

const STARS: Array<[number, number, number]> = [
    [4, 22, 2], [9, 44, 1.5], [15, 16, 1.5], [22, 34, 2], [28, 20, 1.5], [35, 46, 1.5], [43, 14, 2], [58, 40, 1.5],
    [66, 18, 1.5], [73, 36, 2], [81, 24, 1.5], [88, 48, 1.5], [95, 16, 2],
];

function Hills() {
    return (
        <svg class="k-day-fill" viewBox={`0 0 ${WIDE} ${HIGH}`} preserveAspectRatio="none" aria-hidden="true">
            <defs>
                {HILLS.map((hill, index) => (
                    <linearGradient key={index} id={`k-day-hill-${index}`} x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0" stop-color={hill.top} />
                        <stop offset="1" stop-color={hill.foot} />
                    </linearGradient>
                ))}
            </defs>
            {HILLS.map((hill, index) => (
                <path key={index} d={`${hill.line} V${HIGH} H0 Z`} fill={`url(#k-day-hill-${index})`} />
            ))}
        </svg>
    );
}

/** Where the night shows: its edge is soft, 0.8 % to each side of a handle. */
function nightMask(quiet: Quiet): string {
    const soft = 0.8;
    const [from, to] = [percent(quiet.from), percent(quiet.to)];
    const stops =
        quiet.from < quiet.to
            ? `transparent ${from - soft}%, #000 ${from + soft}%, #000 ${to - soft}%, transparent ${to + soft}%`
            : `#000 ${to - soft}%, transparent ${to + soft}%, transparent ${from - soft}%, #000 ${from + soft}%`;
    return `linear-gradient(90deg, ${stops})`;
}

export function DayPicture({
    quiet,
    now,
    marks,
    disabled,
    words,
    onMove,
    onDone,
}: {
    /** None: the quiet hours are off, the whole day is day. */
    quiet: Quiet | null;
    /** The home's minute of the day. */
    now: number;
    marks: DayMark[];
    disabled?: boolean;
    words: { picture: string; night: string; day: string; from: string; to: string; fromLabel: string; toLabel: string; now: (time: string) => string };
    /** The handles move: the picture follows at once. */
    onMove: (quiet: Quiet) => void;
    /** A handle is let go: these hours are meant. */
    onDone: (quiet: Quiet) => void;
}) {
    const field = useRef<HTMLDivElement>(null);
    const held = useRef<Quiet | null>(null);

    const moved = (end: keyof Quiet, minute: number): Quiet | null => {
        if (!quiet) return null;
        const next = { ...quiet, [end]: wrap(Math.round(minute / STEP) * STEP) };
        const night = wrap(next.to - next.from);
        return night < LEAST || DAY - night < LEAST ? null : next;
    };
    const drag = (end: keyof Quiet, event: PointerEvent) => {
        const box = field.current?.getBoundingClientRect();
        if (!box || !held.current) return;
        const share = Math.min(1, Math.max(0, (event.clientX - box.left) / box.width));
        const next = moved(end, Math.min(share * DAY, DAY - STEP));
        if (!next || next[end] === held.current[end]) return;
        held.current = next;
        onMove(next);
    };
    const key = (end: keyof Quiet, event: KeyboardEvent) => {
        if (!quiet) return;
        const by = { ArrowLeft: -STEP, ArrowDown: -STEP, ArrowRight: STEP, ArrowUp: STEP, PageDown: -60, PageUp: 60 }[event.key];
        if (by === undefined) return;
        event.preventDefault();
        const next = moved(end, quiet[end] + by);
        if (next) onDone(next);
    };

    const night = quiet ? middle(parts(quiet.from, quiet.to)) : null;
    const day = quiet ? middle(parts(quiet.to, quiet.from)) : { at: 13 * 60, wide: DAY };
    const near = quiet !== null && Math.abs(quiet.from - quiet.to) < 5 * 60;
    const handle = (end: keyof Quiet) => {
        if (!quiet) return null;
        const at = percent(quiet[end]);
        return (
            <div class={`k-day-edge is-${end}${near && end === 'from' ? ' is-low' : ''}`} style={{ left: `${at}%` }}>
                <span class="k-day-when" style={{ transform: `translateX(${-at}%)` }} aria-hidden="true">
                    {end === 'from' ? words.from : words.to} <b>{dayTime(quiet[end])}</b>
                </span>
                <button
                    type="button"
                    class="k-day-knob"
                    role="slider"
                    aria-label={end === 'from' ? words.fromLabel : words.toLabel}
                    aria-valuemin={0}
                    aria-valuemax={DAY - STEP}
                    aria-valuenow={quiet[end]}
                    aria-valuetext={dayTime(quiet[end])}
                    disabled={disabled}
                    onPointerDown={(event) => {
                        if (disabled || event.button !== 0) return;
                        event.currentTarget.setPointerCapture(event.pointerId);
                        held.current = quiet;
                    }}
                    onPointerMove={(event) => drag(end, event)}
                    onPointerUp={() => {
                        const last = held.current;
                        held.current = null;
                        if (last) onDone(last);
                    }}
                    onPointerCancel={() => {
                        const last = held.current;
                        held.current = null;
                        if (last) onDone(last);
                    }}
                    onKeyDown={(event) => key(end, event)}
                >
                    <span class="k-day-grip" />
                </button>
            </div>
        );
    };
    const place = (at: number) => ({ left: `${percent(at)}%` });
    /** The hours of the scale give way to «Сейчас 16:52»: more of them on a phone. */
    const under = (hour: number): string => {
        const away = Math.abs(percent(hour * 60) - percent(now));
        return away < 10 ? ' is-under' : away < 24 ? ' is-near' : '';
    };
    return (
        <div class="k-day" dir="ltr" role="group" aria-label={words.picture}>
            <div class="k-day-field" ref={field}>
                <div class="k-day-sky">
                    <svg class="k-day-fill" viewBox={`0 0 ${WIDE} ${HIGH}`} preserveAspectRatio="none" aria-hidden="true">
                        <path d={WAY} fill="none" stroke="#fff" stroke-opacity="0.55" stroke-width="1.5" vector-effect="non-scaling-stroke" />
                    </svg>
                    <span class="k-day-sun" style={{ left: `${percent(now)}%`, top: `${(sunAt(now) / HIGH) * 100}%` }} />
                    <Hills />
                    <span class="k-day-light" />
                    {quiet && night && (
                        <div class="k-day-night" style={{ maskImage: nightMask(quiet), WebkitMaskImage: nightMask(quiet) }}>
                            {STARS.map(([x, y, size]) => (
                                <i key={x} style={{ left: `${x}%`, top: `${y}px`, width: `${size}px`, height: `${size}px` }} />
                            ))}
                            <svg class="k-day-moon" style={place(night.at)} viewBox="0 0 28 28" aria-hidden="true">
                                <path d="M17.6 4.2a10.4 10.4 0 1 0 6.6 14.2A9.2 9.2 0 0 1 17.6 4.2z" fill="currentColor" />
                            </svg>
                        </div>
                    )}
                </div>
                {night && night.wide >= 4 * 60 && (
                    <span class="k-day-word is-night" style={place(night.at)}>
                        {words.night}
                    </span>
                )}
                {day.wide >= 4 * 60 && (
                    <span class="k-day-word" style={place(day.at)}>
                        {words.day}
                    </span>
                )}
                {marks.map((mark) => (
                    <span key={`${mark.minute}:${mark.title}`} class="k-day-mark" style={place(mark.minute)} title={`${dayTime(mark.minute)} · ${mark.title}`} />
                ))}
                {handle('to')}
                {handle('from')}
            </div>
            <div class="k-day-scale" aria-hidden="true">
                {[0, 3, 6, 9, 12, 15, 18, 21, 24].map((hour) => (
                    <span
                        key={hour}
                        class={`k-day-hour${hour % 6 ? ' is-odd' : ''}${under(hour)}`}
                        style={{ left: `${percent(hour * 60)}%`, transform: `translateX(${-percent(hour * 60)}%)` }}
                    >
                        {hourWord(hour)}
                    </span>
                ))}
                <span class="k-day-now" style={{ left: `${percent(now)}%`, transform: `translateX(${-percent(now)}%)` }}>
                    {words.now(dayTime(now))}
                </span>
                <span class="k-day-tick" style={place(now)} />
            </div>
        </div>
    );
}
