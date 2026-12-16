// The layer over the screen while «Управление экраном» acts (docs/plans/touch-ux.md, items 2 and 7): the app's window
// `screen-layer` (desktop/src-tauri/src/layer.rs) shows this page. The app tells it what to show (`duowave-layer`): a
// dot of the work's state above and right of the pointer (16.12, the owner: no mark there, it was in the way), or
// «Покажи»'s marks. The step's words and the questions stand in the pill (16.12, the owner: the words were cut off by the pointer,
// and the question in place was the pill's twin).

import { useEffect, useState } from 'preact/hooks';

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
    tone: 'acting' | 'waiting' | 'done' | 'failed' | 'held';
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
    return <div class="layer-root">{told && <Badge tone={told.tone} word={told.word} />}</div>;
}

/** The work's dot: blue acts, amber waits or held, green done, red failed. */
function Badge({ tone, word }: { tone: Told['tone']; word: string }) {
    return <span class={`layer-face is-${tone}`} role="status" aria-label={word} title={word} />;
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
