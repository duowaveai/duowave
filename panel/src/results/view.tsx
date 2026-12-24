// A result whole, by its kind (docs/plans/task-threads.md, sections 6–8): what its small view shows, opened. A page and
// a connection's window work in their closed frame, a file is read or played in place, a card is the snapshot it was
// kept as, a thing of the Workshop shows its example. What does not open here says so and is saved.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type DraftView, type MediaLink, type ResultView } from '../api';
import { panelMedia } from '../cards/media';
import { CardMediaContext, CardParts, type CardData } from '../cards/parts';
import { Words } from '../chat/markdown-view';
import { tr } from '../i18n';
import { Stage } from '../kit/parts';
import { MediaStage } from '../media/stage';
import { Example, faceWord } from '../screens/draft-tile';
import { useSmallPicture, useWholePicture } from './blob';
import { kindIcon, noView } from './kinds';
import { PageFrame, type Spot } from './page-frame';
import { PdfPages } from './pdf';
import { ReadBody, useRead } from './read';

/** Browsers draw these as they are; any other picture is asked of the gateway as a JPEG. */
const DRAWN = ['jpg', 'jpeg', 'png', 'webp', 'gif', 'avif', 'bmp'];
/** The longer side of that JPEG, px. */
const LARGE = 2048;
/** And of a film's picture before it plays. */
const POSTER = 1280;

interface WholeProps {
    result: ResultView;
    version: number;
    /** «Открыть в…» stands in its menu. */
    opens: boolean;
    /** «Показать место» is on. */
    picking?: boolean;
    onSpot?: (spot: Spot) => void;
    onEscape?: () => void;
}

export function Whole({ result, version, opens, picking, onSpot, onEscape }: WholeProps) {
    const { id } = result;
    switch (result.kind) {
        case 'page':
            return <PageFrame id={id} version={version} title={result.title} picking={picking} onSpot={onSpot} onEscape={onEscape} />;
        case 'window':
            return <PageFrame id={id} version={version} title={result.title} isWindow onEscape={onEscape} />;
        case 'file':
            return <File result={result} version={version} opens={opens} />;
        case 'card':
            return <Card result={result} />;
        case 'message':
            return <Read id={id} version={version} look="message" />;
        case 'widget':
        case 'game':
        case 'app':
        case 'draft':
        case 'theme':
            return result.draft ? <Made draft={result.draft} result={result} /> : <Nothing result={result} />;
        default:
            return <Nothing result={result} />;
    }
}

function File({ result, version, opens }: WholeProps) {
    const file = result.file;
    if (!file?.there) return <Nothing result={result} text={tr.results.copyGone} />;
    switch (file.look) {
        case 'picture':
            return <Picture result={result} version={version} opens={opens} />;
        case 'pdf':
            return <PdfPages id={result.id} version={version} opens={opens} />;
        case 'text':
        case 'markdown':
        case 'document':
        case 'table':
            return <Read id={result.id} version={version} />;
        case 'sound':
        case 'film':
            return <Played result={result} version={version} opens={opens} />;
        case 'first':
            return <FirstPage result={result} version={version} opens={opens} />;
        default:
            return <Nothing result={result} text={noView(opens)} />;
    }
}

function Read({ id, version, look }: { id: string; version: number; look?: 'message' }) {
    const { view, problem } = useRead(id, version, false);
    if (problem) return <Trouble text={problem} />;
    if (!view) return <p class="k-rs-cut">{tr.results.opening}</p>;
    // An answer kept from the chat is no paper: it stands as the chat shows it.
    if (look === 'message' && view.kind === 'markdown')
        return (
            <div class="k-rs-paper is-message">
                <Words text={view.text} />
            </div>
        );
    return <ReadBody view={view} />;
}

const Trouble = ({ text }: { text: string }) => (
    <p class="k-rs-cut" role="alert">
        {text}
    </p>
);

/** A picture by the size of its place; a tap shows it as it is, to be looked over. */
function Picture({ result, version, opens }: WholeProps) {
    const t = tr.results;
    const ext = result.file?.ext.toLowerCase() ?? '';
    const asIs = DRAWN.includes(ext) || !result.file?.small;
    const whole = useWholePicture(asIs ? result : null, version);
    const made = useSmallPicture(asIs ? null : result, version, LARGE);
    const { url, failed } = asIs ? whole : made;
    const [large, setLarge] = useState(false);
    if (failed) return <Nothing result={result} text={noView(opens)} />;
    return (
        <button type="button" class={`k-rs-photo${large ? ' is-large' : ''}`} aria-pressed={large} aria-label={large ? t.asIs : t.larger} title={large ? t.asIs : t.larger} onClick={() => setLarge(!large)}>
            {url && <img src={url} alt={result.title} draggable={false} />}
        </button>
    );
}

/** Presentations and the like on a Mac: their first page, large. */
function FirstPage({ result, version, opens }: WholeProps) {
    const { url, failed } = useSmallPicture(result, version, LARGE);
    if (failed) return <Nothing result={result} text={noView(opens)} />;
    return (
        <figure class="k-rs-first">
            {url && <img src={url} alt={result.title} />}
            <figcaption class="k-rs-cut">{tr.results.firstPage}</figcaption>
        </figure>
    );
}

/** A sound or a film, played by the home's own player; its address is asked again when it closed. */
function Played({ result, version }: WholeProps) {
    const [link, setLink] = useState<MediaLink | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [asked, setAsked] = useState(0);
    const poster = useSmallPicture(result.file?.look === 'film' && result.file.small ? result : null, version, POSTER);
    useEffect(() => {
        const stop = new AbortController();
        api.resultMedia(result.id, version, stop.signal)
            .then((found) => !stop.signal.aborted && setLink(found))
            .catch((error) => !stop.signal.aborted && setProblem(problemOf(error)));
        return () => stop.abort();
    }, [result.id, version, asked]);
    if (problem) return <Trouble text={problem} />;
    // One more address, once: a file that does not play with a fresh one is said not to.
    const again = () => {
        if (asked > 0) return false;
        setAsked(1);
        return true;
    };
    return <div class={`k-rs-played is-${result.file?.look}`}>{link && <MediaStage link={link} poster={poster.url} onStale={again} />}</div>;
}

const still = () => undefined;

/** A card as it was kept: a snapshot, so nothing in it is pressed. */
function Card({ result }: { result: ResultView }) {
    const { card, text } = result;
    const parts = (card?.parts ?? {}) as CardData;
    const words = card?.text ?? text;
    return (
        <div class="k-rs-paper is-card">
            {Object.keys(parts).length > 0 ? (
                <div inert>
                    <CardMediaContext.Provider value={panelMedia('client')}>
                        <CardParts card={parts} tap={still} />
                    </CardMediaContext.Provider>
                </div>
            ) : (
                words && <Words text={words} />
            )}
        </div>
    );
}

/** A thing of the Workshop, as it will stand on the desk: on its ground, as in the talk (`DraftStage` in screens/chat.tsx). */
function Made({ draft, result }: { draft: string; result: ResultView }) {
    const [view, setView] = useState<DraftView | null>(null);
    const [gone, setGone] = useState(false);
    const [large, setLarge] = useState(false);
    useEffect(() => {
        let alive = true;
        api.workshopDraft(draft)
            .then((found) => alive && setView(found))
            .catch(() => alive && setGone(true));
        return () => {
            alive = false;
        };
    }, [draft, result.at]);
    if (gone) return <Nothing result={result} />;
    return (
        <Stage>
            {view && (
                <div class={`k-chat-widget${large ? ' is-large' : ''}`} role="group" aria-label={`${view.title?.trim() || result.title} · ${faceWord(view)}`}>
                    <Example draft={view} onLarge={setLarge} />
                </div>
            )}
        </Stage>
    );
}

/** What has no view here: its mark, its name, and why. */
function Nothing({ result, text }: { result: ResultView; text?: string }) {
    const Icon = kindIcon(result);
    return (
        <div class="k-rs-nothing">
            <Icon size={36} />
            <b>{result.file?.name ?? result.title}</b>
            {(text ?? result.text) && <p>{text ?? result.text}</p>}
        </div>
    );
}
