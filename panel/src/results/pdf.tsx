// A PDF drawn by the panel itself (docs/plans/task-threads.md, section 6): an Android web view shows none inside a page.
// pdf.js weighs half a megabyte, so it is loaded when the first PDF is drawn, as the 3D engine is (media/model3d.tsx).
// A station's build goes without it (gateway/build.rs): there a PDF does not open in the panel, it is only saved.
//
// Pages are drawn while they are near the screen and let go when they are far from it, so a long document does not take
// the memory of a phone. What a page says is written beside its picture for a screen reader.

import { useEffect, useRef, useState } from 'preact/hooks';
import type { PDFDocumentLoadingTask, PDFDocumentProxy, PDFPageProxy } from 'pdfjs-dist';

import { fetchResultBytes } from '../api';
import { tr } from '../i18n';
import { isMarked, isNow, type Layer } from '../marks/kinds/layer';
import { shotFrom } from '../marks/kinds/shot';
import { Spots } from '../marks/kinds/spots';
import { isSpot, type MarkPlace } from '../marks/model';
import { noView } from './kinds';

type Library = typeof import('pdfjs-dist');

let library: Promise<Library> | null = null;

function pdfjs(): Promise<Library> {
    // The build for the browsers the panel is made for (vite.config.ts, `target`): the other one wants this year's.
    library ??= Promise.all([import('pdfjs-dist/legacy/build/pdf.mjs') as Promise<Library>, import('pdfjs-dist/legacy/build/pdf.worker.min.mjs?url')]).then(([pdf, worker]) => {
        pdf.GlobalWorkerOptions.workerSrc = worker.default;
        return pdf;
    });
    library.catch(() => (library = null));
    return library;
}

/** The document of a version while it is shown; `failed`: it could not be read, a locked one too. */
function useDocument(id: string, version: number, bring = () => fetchResultBytes(id, version)): { file: PDFDocumentProxy | null; failed: boolean } {
    const [state, setState] = useState<{ file: PDFDocumentProxy | null; failed: boolean }>({ file: null, failed: false });
    useEffect(() => {
        let alive = true;
        let reading: PDFDocumentLoadingTask | null = null;
        setState({ file: null, failed: false });
        const read = async () => {
            const [pdf, bytes] = await Promise.all([pdfjs(), bring()]);
            const data = new Uint8Array(await bytes.arrayBuffer());
            if (!alive) return;
            reading = pdf.getDocument({ data, disableWorkerRendering: true });
            const file = await reading.promise;
            if (alive) setState({ file, failed: false });
        };
        read().catch(() => alive && setState({ file: null, failed: true }));
        return () => {
            alive = false;
            void reading?.destroy();
        };
    }, [id, version]);
    return state;
}

/** Pixels of a page's longer side at most: past this a phone's web view gives up on a canvas. */
const SIDE_MOST = 4000;

/** Draws a page `wide` CSS px wide into the canvas; the answer stops it. */
function drawn(page: PDFPageProxy, canvas: HTMLCanvasElement, wide: number): { done: Promise<unknown>; stop: () => void } {
    const whole = page.getViewport({ scale: 1 });
    const scale = Math.min((wide / whole.width) * Math.min(window.devicePixelRatio || 1, 2), SIDE_MOST / Math.max(whole.width, whole.height));
    const viewport = page.getViewport({ scale });
    canvas.width = Math.floor(viewport.width);
    canvas.height = Math.floor(viewport.height);
    const task = page.render({ canvas, viewport });
    return { done: task.promise, stop: () => task.cancel() };
}

function PdfPage({ file, at, wide, layer }: { file: PDFDocumentProxy; at: number; wide: number; layer?: Layer }) {
    const box = useRef<HTMLDivElement>(null);
    const canvas = useRef<HTMLCanvasElement>(null);
    const [near, setNear] = useState(false);
    // Until a page is read it has the shape of A4, so the ones under it do not jump far.
    const [shape, setShape] = useState(1 / Math.SQRT2);
    const [words, setWords] = useState('');
    const [there, setThere] = useState(false);
    useEffect(() => {
        if (!box.current) return;
        const look = new IntersectionObserver((seen) => setNear(seen[seen.length - 1].isIntersecting), { rootMargin: '80% 0px' });
        look.observe(box.current);
        return () => look.disconnect();
    }, []);
    useEffect(() => {
        if (!near || wide === 0) return;
        let alive = true;
        let stop = () => {};
        file.getPage(at)
            .then(async (page) => {
                if (!alive || !canvas.current) return;
                const { width, height } = page.getViewport({ scale: 1 });
                setShape(width / height);
                const drawing = drawn(page, canvas.current, wide);
                stop = drawing.stop;
                await drawing.done;
                if (alive) setThere(true);
                const { items } = await page.getTextContent();
                if (alive) setWords(items.map((item) => ('str' in item ? item.str + (item.hasEOL ? '\n' : '') : '')).join(''));
            })
            // Stopped, or a page that cannot be drawn: its sheet stays white.
            .catch(() => undefined);
        return () => {
            alive = false;
            stop();
            setThere(false);
            // Nothing of a page out of sight is kept.
            if (canvas.current) canvas.current.width = canvas.current.height = 0;
        };
    }, [file, at, near, wide]);
    const looked = layer?.shown.some((mark) => isNow(layer, mark.key) && isSpot(mark.place) && mark.place.page === at);
    useEffect(() => {
        if (looked) box.current?.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }, [looked, layer?.looked]);
    // Those kept from before the window closed get their small pictures anew, once their page is drawn.
    const bare = layer && there ? layer.bare((place: MarkPlace) => isSpot(place) && place.page === at) : [];
    useEffect(() => {
        for (const draft of bare) if (canvas.current && isSpot(draft.place)) void shotFrom(canvas.current, draft.place).then((shot) => shot && layer?.give(draft.key, shot));
    }, [bare.map((draft) => draft.key).join()]);
    return (
        <div class="k-rs-pdf-page" ref={box} style={{ aspectRatio: String(shape) }} role="group" aria-label={tr.results.page(at, file.numPages)}>
            <canvas ref={canvas} aria-hidden="true" />
            {words && <p class="k-hide">{words}</p>}
            {isMarked(layer) && <Spots layer={layer} page={at} pick={(spot) => layer.pick(spot, canvas.current && there ? shotFrom(canvas.current, spot) : undefined)} />}
        </div>
    );
}

/** All its pages, one under another, as wide as the room for them. */
export function PdfPages({ id, version, opens, layer }: { id: string; version: number; opens: boolean; layer?: Layer }) {
    const { file, failed } = useDocument(id, version);
    const box = useRef<HTMLDivElement>(null);
    const [wide, setWide] = useState(0);
    useEffect(() => {
        if (!box.current) return;
        let timer = 0;
        const measure = () => box.current && setWide(Math.round(box.current.clientWidth));
        measure();
        // A pulled window's edge does not draw every page anew at each of its steps.
        const look = new ResizeObserver(() => {
            window.clearTimeout(timer);
            timer = window.setTimeout(measure, 150);
        });
        look.observe(box.current);
        return () => {
            look.disconnect();
            window.clearTimeout(timer);
        };
    }, []);
    return (
        <div class="k-rs-pdf" ref={box}>
            {failed && (
                <p class="k-rs-cut" role="alert">
                    {noView(opens)}
                </p>
            )}
            {!failed && !file && <p class="k-rs-cut">{tr.results.opening}</p>}
            {file && Array.from({ length: file.numPages }, (_, at) => <PdfPage key={at} file={file} at={at + 1} wide={wide} layer={layer} />)}
        </div>
    );
}

/**
 * The first page small, where the gateway makes no picture of it. `onFail`: the kind's mark stands instead. `bring`:
 * another way to its bytes. `onDrawn`: it is on the canvas.
 */
export function PdfCover({ id, version, onFail, bring, onDrawn }: { id: string; version: number; onFail: () => void; bring?: () => Promise<Blob>; onDrawn?: () => void }) {
    const { file, failed } = useDocument(id, version, bring);
    const canvas = useRef<HTMLCanvasElement>(null);
    useEffect(() => {
        if (failed) onFail();
    }, [failed]);
    useEffect(() => {
        if (!file) return;
        let alive = true;
        let stop = () => {};
        file.getPage(1)
            .then((page) => {
                if (!alive || !canvas.current) return;
                const drawing = drawn(page, canvas.current, canvas.current.clientWidth || 200);
                stop = drawing.stop;
                return drawing.done.then(() => alive && onDrawn?.());
            })
            .catch(() => alive && onFail());
        return () => {
            alive = false;
            stop();
        };
    }, [file]);
    return <canvas class="k-rs-shot is-page" ref={canvas} />;
}
