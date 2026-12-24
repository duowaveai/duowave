// A result drawn small (docs/plans/task-threads.md, section 6): the thing itself, by the part that opens it, scaled to
// the width it is given, so a new kind is drawn once. A picture, a film's cover and, on a Mac, a document's first page
// come from the gateway; a document it has no picture of is drawn here by its words. What cannot be drawn small shows the
// mark of its kind.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { api, type DraftView, type ResultView } from '../api';
import { panelMedia } from '../cards/media';
import { CardMediaContext, CardParts, type CardData } from '../cards/parts';
import { Words } from '../chat/markdown-view';
import { Example } from '../screens/draft-tile';
import { useSmallPicture } from './blob';
import { kindIcon } from './kinds';
import { PageFrame } from './page-frame';
import { PdfCover } from './pdf';
import { ReadBody, useRead } from './read';
import { useSeat } from './seats';

/** Where it stands: a chip or a row, a card of a shelf or the gallery, the big one under a row not opened yet. */
export type SmallPlace = 'thumb' | 'card' | 'large';

/** The longer side asked of the gateway, px: twice what is drawn, for a sharp screen. */
const PIXELS: Record<SmallPlace, number> = { thumb: 160, card: 560, large: 640 };
/** The width a thing is drawn at before it is scaled: a page as on a phone in a chip, as on a computer in a card. */
const PAGE: Record<SmallPlace, number> = { thumb: 400, card: 1000, large: 1000 };
const PAPER: Record<SmallPlace, number> = { thumb: 220, card: 440, large: 560 };
const CARD: Record<SmallPlace, number> = { thumb: 260, card: 320, large: 420 };

/** The thing drawn at `wide` px and scaled to its box; nothing in it is pressed or read out. */
function Mini({ wide, children }: { wide: number; children: ComponentChildren }) {
    return (
        <span class="k-rs-mini" style={{ '--w': `${wide}px` }} inert>
            {children}
        </span>
    );
}

function Mark({ result }: { result: ResultView }) {
    const Icon = kindIcon(result);
    return (
        <span class="k-rs-mark" aria-hidden="true">
            <Icon size={20} />
            {result.file?.ext && <b>{result.file.ext.toUpperCase()}</b>}
        </span>
    );
}

function Shot(props: SmallProps) {
    const { result, version, place } = props;
    const { url, failed } = useSmallPicture(result, version, PIXELS[place]);
    const Own = failed && result.file ? readHere(result.file) : null;
    if (Own) return <Own {...props} />;
    if (failed) return <Mark result={result} />;
    // A document's page is read from its top; a picture is looked at in its middle.
    const page = result.file && !['picture', 'film'].includes(result.file.look);
    return url ? <img class={`k-rs-shot${page ? ' is-page' : ''}`} src={url} alt="" /> : null;
}

function Text({ result, version, place }: SmallProps) {
    const { view, problem } = useRead(result.id, version, true);
    if (problem) return <Mark result={result} />;
    return view ? (
        <Mini wide={PAPER[place]}>
            <ReadBody view={view} small />
        </Mini>
    ) : null;
}

/** A page or a connection's window: alive, but looked at only. */
function Page({ result, version, place }: SmallProps) {
    const [box, runs] = useSeat<HTMLSpanElement>(true);
    return (
        <span class="k-rs-live" ref={box}>
            {runs ? (
                <Mini wide={result.kind === 'window' ? CARD[place] * 1.4 : PAGE[place]}>
                    <PageFrame id={result.id} version={version} title={result.title} isWindow={result.kind === 'window'} small />
                </Mini>
            ) : (
                <Mark result={result} />
            )}
        </span>
    );
}

/** A PDF where the gateway makes no picture of its first page: the panel draws it. */
function Pdf({ result, version }: SmallProps) {
    const [box, runs] = useSeat<HTMLSpanElement>(true);
    const [failed, setFailed] = useState(false);
    return (
        <span class="k-rs-live" ref={box}>
            {runs && !failed ? <PdfCover id={result.id} version={version} onFail={() => setFailed(true)} /> : <Mark result={result} />}
        </span>
    );
}

/** Stands where an example has nothing to look at, and says so. */
function Bare({ seen }: { seen: () => void }) {
    useEffect(seen, []);
    return null;
}

/** A thing of the Workshop by its example, as it will stand on the desk; one played or asked by voice alone, by its mark. */
function Made({ result, place }: SmallProps) {
    const [box, runs] = useSeat<HTMLSpanElement>(!!result.draft);
    const [view, setView] = useState<DraftView | null>(null);
    const [bare, setBare] = useState(false);
    const draft = result.draft;
    useEffect(() => {
        if (!runs || !draft) return;
        let alive = true;
        api.workshopDraft(draft)
            .then((found) => alive && setView(found))
            .catch(() => alive && setView(null));
        return () => {
            alive = false;
        };
    }, [runs, draft, result.at]);
    return (
        <span class="k-rs-live is-made" ref={box}>
            {runs && view && !bare ? (
                <Mini wide={CARD[place]}>
                    <Example draft={view} bare={<Bare seen={() => setBare(true)} />} />
                </Mini>
            ) : (
                <Mark result={result} />
            )}
        </span>
    );
}

interface SmallProps {
    result: ResultView;
    version: number;
    place: SmallPlace;
}

const still = () => undefined;

/** The words of a message, or of a card that is words alone. */
function Said({ result, place }: SmallProps) {
    return (
        <Mini wide={PAPER[place]}>
            <span class="k-rs-paper is-message">
                <Words text={result.card?.text || result.text || ''} />
            </span>
        </Mini>
    );
}

function Card({ result, place }: SmallProps) {
    return (
        <Mini wide={CARD[place]}>
            <span class="k-rs-paper is-card">
                <CardMediaContext.Provider value={panelMedia('client')}>
                    <CardParts card={(result.card?.parts ?? {}) as CardData} tap={still} />
                </CardMediaContext.Provider>
            </span>
        </Mini>
    );
}

/** What the panel itself draws of a file, by its words or its first page. */
function readHere(file: NonNullable<ResultView['file']>): ((props: SmallProps) => ComponentChildren) | null {
    if (file.look === 'pdf') return Pdf;
    return ['text', 'markdown', 'document', 'table'].includes(file.look) ? Text : null;
}

/** What draws a thing small; none: a branch, a file of another program, one that is gone. */
function drawnBy(result: ResultView): ((props: SmallProps) => ComponentChildren) | null {
    const { file, card } = result;
    switch (result.kind) {
        case 'file':
            if (!file?.there) return null;
            return file.small ? Shot : readHere(file);
        case 'page':
        case 'window':
            return Page;
        case 'card':
            if (card && Object.keys(card.parts).length > 0) return Card;
            return card?.text || result.text ? Said : null;
        case 'message':
            return result.text ? Said : null;
        case 'widget':
        case 'game':
        case 'app':
        case 'draft':
        case 'theme':
            return Made;
        default:
            return null;
    }
}

/** There is more of it to look at than the mark of its kind. */
export const hasLook = (result: ResultView): boolean => drawnBy(result) !== null;

/** The thing small, at its version or the one named. The box around it gives the size (`k-rs-thumb`, `k-rs-pic`, …). */
export function Small({ result, version = result.version, place }: { result: ResultView; version?: number; place: SmallPlace }) {
    const Drawn = drawnBy(result);
    return Drawn ? <Drawn key={`${result.id}/${version}`} result={result} version={version} place={place} /> : <Mark result={result} />;
}
