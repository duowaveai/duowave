// The layer over the screen while «Управление экраном» acts (docs/plans/touch-ux.md, items 2 and 7): the app's window
// `screen-layer` (desktop/src-tauri/src/layer.rs) shows this page. The app tells it what to show (`duowave-layer`): a
// badge beside the pointer with the step, or the dangerous question in place — the work's question card, answered by
// a tap, with a countdown that a pointer over it holds; when it runs out the answer is no.

import { useEffect, useRef, useState } from 'preact/hooks';

import { type ClientCardView, api } from '../api';
import { tr } from '../i18n';
import { cardButtons } from '../voice/pill-model';
import '../ui/screen-layer.css';

const LAYER_CLIENT = 'layer/1.0; parts=cap,buttons';
/** How often the question card is read while it waits. */
const READ_EVERY_MS = 1000;

interface Mark {
    kind: 'circle' | 'arrow' | 'frame' | 'label';
    /** Fractions of the screen; null — in the row of labels at the top. */
    x: number | null;
    y: number | null;
    w: number | null;
    h: number | null;
    label: string;
}

interface Told {
    tone: 'acting' | 'waiting' | 'done' | 'failed' | 'held';
    word: string;
    ask: { work: string; seconds: number } | null;
    /** «Покажи»'s marks and a try's planned presses: the window covers the main screen then. */
    marks?: Mark[];
}

declare global {
    interface Window {
        __duowaveLayer?: Told;
    }
}

export function ScreenLayerPage() {
    const [told, setTold] = useState<Told | null>(window.__duowaveLayer ?? null);
    useEffect(() => {
        const heard = () => setTold(window.__duowaveLayer ?? null);
        window.addEventListener('duowave-layer', heard);
        return () => window.removeEventListener('duowave-layer', heard);
    }, []);
    const marks = told?.marks ?? [];
    if (told && !told.ask && marks.length) return <Marks marks={marks} tone={told.tone} word={told.word} />;
    return (
        <div class="layer-root">
            {told?.ask ? (
                <InPlace key={told.ask.work} work={told.ask.work} seconds={told.ask.seconds} />
            ) : (
                told && (
                    <span class={`layer-badge is-${told.tone}`}>
                        <span class="layer-dot" />
                        {told.word}
                    </span>
                )
            )}
        </div>
    );
}

const percent = (fraction: number): string => `${(fraction * 100).toFixed(2)}%`;

/** The marks over the whole screen, with the badge's words in the row at the top. */
function Marks({ marks, tone, word }: { marks: Mark[]; tone: Told['tone']; word: string }) {
    const placed = marks.filter((mark) => mark.x !== null && mark.y !== null);
    const loose = marks.filter((mark) => mark.x === null || mark.y === null);
    return (
        <div class="layer-root is-marks">
            <svg class="layer-marks" viewBox="0 0 1000 1000" preserveAspectRatio="none" aria-hidden="true">
                <defs>
                    <marker
                        id="layer-head"
                        viewBox="0 0 10 10"
                        refX="8"
                        refY="5"
                        markerWidth="6"
                        markerHeight="6"
                        orient="auto-start-reverse"
                    >
                        <path d="M0,0 L10,5 L0,10 z" class="layer-head" />
                    </marker>
                </defs>
                {placed.map((mark, index) => {
                    const x = mark.x! * 1000;
                    const y = mark.y! * 1000;
                    if (mark.kind === 'frame' && mark.w !== null && mark.h !== null)
                        return <rect key={index} class="layer-mark" x={x} y={y} width={mark.w * 1000} height={mark.h * 1000} rx="6" />;
                    if (mark.kind === 'arrow') {
                        // An arrow points at the place; a drag's goes along its way.
                        const [x1, y1, x2, y2] =
                            mark.w !== null && mark.h !== null
                                ? [x, y, x + mark.w * 1000, y + mark.h * 1000]
                                : [x - 60, y - 60, x - 8, y - 8];
                        return <line key={index} class="layer-mark" x1={x1} y1={y1} x2={x2} y2={y2} marker-end="url(#layer-head)" />;
                    }
                    if (mark.kind === 'circle') return <ellipse key={index} class="layer-mark" cx={x} cy={y} rx="22" ry="34" />;
                    return null;
                })}
            </svg>
            {placed
                .filter((mark) => mark.label)
                .map((mark, index) => (
                    <span key={index} class="layer-label" style={{ left: percent(mark.x!), top: percent(mark.y!) }}>
                        {mark.label}
                    </span>
                ))}
            <div class="layer-row">
                <span class={`layer-badge is-${tone}`}>
                    <span class="layer-dot" />
                    {word}
                </span>
                {loose.map((mark, index) => (
                    <span key={index} class="layer-badge is-label">
                        {mark.label}
                    </span>
                ))}
            </div>
        </div>
    );
}

/** The work's question, beside what it would press. */
function InPlace({ work, seconds }: { work: string; seconds: number }) {
    const t = tr.touch;
    const [card, setCard] = useState<ClientCardView | null>(null);
    const [left, setLeft] = useState(seconds);
    const [busy, setBusy] = useState(false);
    const over = useRef(false);
    const [hovered, setHovered] = useState(false);
    const answered = useRef(false);

    useEffect(() => {
        let gone = false;
        const read = () =>
            api
                .clientNowAs(LAYER_CLIENT)
                .then((view) => {
                    if (gone) return;
                    const asking = view.sections.find((section) => section.id === 'asking')?.cards ?? [];
                    setCard(asking.find((one) => one.from.kind === 'work' && one.from.id === work) ?? null);
                })
                .catch(() => undefined);
        void read();
        const every = setInterval(read, READ_EVERY_MS);
        return () => {
            gone = true;
            clearInterval(every);
        };
    }, [work]);

    const { buttons } = card ? cardButtons(card.card) : { buttons: [] };
    const tap = (index: number) => {
        const button = buttons[index];
        if (!card || !button || answered.current) return;
        answered.current = true;
        setBusy(true);
        api.clientTapAs(LAYER_CLIENT, card.id, button.tap, button.with)
            .catch(() => {
                answered.current = false;
            })
            .finally(() => setBusy(false));
    };

    // The countdown: a pointer over the question holds it; at the end, the answer that is not the main one (no).
    useEffect(() => {
        const every = setInterval(() => {
            if (over.current || answered.current) return;
            setLeft((was) => Math.max(0, was - 1));
        }, 1000);
        return () => clearInterval(every);
    }, []);
    useEffect(() => {
        if (left > 0 || !card) return;
        // The «no» of a yes-or-no card, nothing else: a card of another shape waits in the pill.
        const no = buttons.findIndex((button) => button.tap === 'answer' && (button.with as { answer?: string } | undefined)?.answer === 'no');
        if (no >= 0) tap(no);
    }, [left, card]);

    if (!card) return null;
    const question = typeof card.card.cap === 'string' ? card.card.cap : card.title;
    return (
        <div
            class="layer-ask"
            role="alertdialog"
            aria-label={question}
            onMouseEnter={() => {
                over.current = true;
                setHovered(true);
            }}
            onMouseLeave={() => {
                over.current = false;
                setHovered(false);
            }}
        >
            <div class="layer-ask-q">{question}</div>
            <div class="layer-ask-row">
                {buttons.map((button, index) => (
                    <button key={button.tap + index} class={button.main ? 'is-main' : undefined} disabled={busy} onClick={() => tap(index)}>
                        {button.label}
                    </button>
                ))}
                <span class="layer-ask-left">{hovered ? t.layerHeld : t.layerLeft(left)}</span>
            </div>
            <div class="layer-ask-bar">
                <span style={{ width: `${(left / seconds) * 100}%` }} />
            </div>
        </div>
    );
}
