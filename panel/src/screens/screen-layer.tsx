// The layer over the screen while «Управление экраном» acts (docs/plans/touch-ux.md, items 2 and 7): the app's window
// `screen-layer` (desktop/src-tauri/src/layer.rs) shows this page. The app tells it what to show (`duowave-layer`): a
// dot of the work's state above and right of the pointer (16.12, the owner: no mark there, it was in the way), or
// «Покажи»'s marks. The step's words and the questions stand in the pill (16.12, the owner: the words were cut off by the pointer,
// and the question in place was the pill's twin).
//
// ScreenWave (21.12, docs/plans/screenwave-look.md, decisions 3 and 4): a ring around the pointer's tip, blue while it
// acts, amber while a «да» waits, none on a pause, flashing on each of Dexter's presses (`duowave-layer-flash`).
// «Покажи»'s marks are blue circles with a white card and its ×: the window takes the mouse over the cards only
// (layer.rs). The page's title tells the app the cards the person closed and the boxes of the cards as drawn,
// `closed:0,2|cards:300,120,180,40;…`: a short card takes the mouse over its own box only.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../i18n';

import '../ui/screen-layer.css';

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
    tone: 'acting' | 'waiting' | 'paused' | 'done' | 'failed' | 'held';
    word: string;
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
    if (told && marks.length) return <Marks marks={marks} tone={told.tone} word={told.word} />;
    return <div class="layer-root">{told && told.tone !== 'paused' && <Ring tone={told.tone} word={told.word} />}</div>;
}

/** The ring around the pointer's tip: blue acts, amber waits or held, green done, red failed; a flash on each press. */
function Ring({ tone, word }: { tone: Told['tone']; word: string }) {
    const [flashes, setFlashes] = useState(0);
    useEffect(() => {
        const flash = () => setFlashes((count) => count + 1);
        window.addEventListener('duowave-layer-flash', flash);
        return () => window.removeEventListener('duowave-layer-flash', flash);
    }, []);
    return (
        <span class={`layer-ring is-${tone}`} role="status" aria-label={word}>
            {flashes > 0 && <span key={flashes} class="layer-flash" aria-hidden="true" />}
        </span>
    );
}

const percent = (fraction: number): string => `${(fraction * 100).toFixed(2)}%`;

/** The marks over the whole screen, with the badge's words in the row at the top. */
function Marks({ marks, tone, word }: { marks: Mark[]; tone: Told['tone']; word: string }) {
    const placed = marks.filter((mark) => mark.x !== null && mark.y !== null);
    const loose = marks.filter((mark) => mark.x === null || mark.y === null);
    // The cards the person closed, by their place among the marks (layer.rs, `card_boxes`); new marks, none closed.
    const [closed, setClosed] = useState<number[]>([]);
    const shownMarks = JSON.stringify(marks);
    useEffect(() => setClosed([]), [shownMarks]);
    useEffect(() => {
        // After the paint: the cards' boxes as drawn, in points of the screen (the window covers the main screen).
        const boxes = [...document.querySelectorAll<HTMLElement>('.layer-card')].map((card) => {
            const box = card.getBoundingClientRect();
            const left = Math.floor(box.left);
            const top = Math.floor(box.top);
            return [left, top, Math.ceil(box.right) - left, Math.ceil(box.bottom) - top].join(',');
        });
        document.title = `closed:${closed.join(',')}|cards:${boxes.join(';')}`;
    }, [closed, shownMarks]);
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
            {marks.map((mark, index) =>
                mark.x === null || mark.y === null || !mark.label || closed.includes(index) ? null : (
                    <div key={index} class="layer-card" style={{ left: `clamp(0px, calc(${percent(mark.x)} + 26px), calc(100% - 248px))`, top: `clamp(0px, calc(${percent(mark.y)} - 16px), calc(100% - 56px))` }}>
                        <button type="button" class="layer-card-close" aria-label={tr.touch.layerCardClose} onClick={() => setClosed((all) => [...all, index])}>
                            ×
                        </button>
                        <span class="layer-card-text">{mark.label}</span>
                    </div>
                ),
            )}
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
