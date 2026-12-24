// A result drawn once for its small picture (docs/plans/task-threads.md, section 17). The DuoWave app opens this page in
// a window nobody sees, as wide as a phone, waits until the page says that it is drawn, and takes the picture
// (desktop/src-tauri/src/shots.rs; the hub's side: talk/result_shots.rs). The page is signed in as nobody: the ticket in
// its address is changed once for a key that opens this one thing.
//
// What draws a thing here is what draws it for a person: a page in its closed frame, a connection's window with the data
// it was kept with, a widget and an app on their example. Nothing is pressed, and nothing is asked of the outside.
//
// The app puts a script of its own into every frame of this window (shot_frames.js): asked `{duowaveStill: true}`, a
// frame brings what moves in it to its end, waits for its pictures and letters and answers `{duowaveStill: 'done'}`.

import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { api, fetchShotBytes, sessionStore, type DraftView, type ShotGiven, type ShotSaid } from '../api';
import { DraftCardPreview } from '../cards/draft-card';
import { DraftWidgetPreview, panelCode, windowFileOf } from '../screens/draft-preview';
import { Example } from '../screens/draft-tile';
import { PanelContext, type PanelState } from '../shell/context';
import { Boundary } from '../shell/slot';
import { drawingOf } from '../stations';
import { PageFrame, PANEL_AT } from './page-frame';
import { PdfCover } from './pdf';
import './shot.css';

/** Looked at so often, ms. */
const LOOK_MS = 100;
/** Nothing is asked for and nothing changes this long: it is drawn. */
const QUIET_MS = 700;
/** What a page draws by itself after it has loaded gets this long. */
const DRAWS_MS = 1_200;
/** A frame that does not answer is not waited for longer. */
const STILL_MS = 1_500;
/** Past this it is taken as it is, once there is something to see. */
const MOST_MS = 12_000;

const nowhere = () => undefined;
/** The panel around an app's frame, as one with nothing in it: no speaker, and no place to go to. */
const EMPTY_PANEL: PanelState = {
    section: 'shot',
    go: nowhere,
    tabOf: (_, fallback) => fallback,
    setTab: nowhere,
    link: { section: 'shot', query: {} },
    openItem: nowhere,
    health: null,
    offline: false,
    debug: { sessions: null, unsupported: [], error: null },
    catalog: null,
    stations: null,
    feed: { connected: false, skew: 0, presence: {}, requests: [] },
    current: null,
    drawing: drawingOf(null),
    online: false,
    version: 0,
    banner: null,
    noStation: true,
    openConnect: nowhere,
    openHouse: nowhere,
    openConnector: null,
    connectorOpened: nowhere,
    signOut: nowhere,
    role: { role: 'gateway', helping: false },
    openAdd: nowhere,
};

const wait = (ms: number) => new Promise<void>((done) => window.setTimeout(done, ms));

/** What this page has asked of the gateway: how much is on its way, and whether a call of the thing itself failed. */
function watchRequests(): { pending: number; failed: string | null; gone: boolean } {
    const seen: ReturnType<typeof watchRequests> = { pending: 0, failed: null, gone: false };
    const ask = window.fetch.bind(window);
    window.fetch = async (...asked: Parameters<typeof fetch>) => {
        const address = String(asked[0] instanceof Request ? asked[0].url : asked[0]);
        const own = address.includes('/workshop/drafts/');
        seen.pending += 1;
        try {
            const answer = await ask(...asked);
            if (answer.status === 404 && /\/workshop\/drafts\/[^/?]+$/.test(address)) seen.gone = true;
            else if (own && !answer.ok) seen.failed ??= `${answer.status} of ${address}`;
            if (own && answer.ok && address.endsWith('/run')) {
                const said = (await answer.clone().json()) as { message?: { ok?: boolean; error?: string } };
                if (said.message?.ok === false) seen.failed ??= said.message.error ?? 'its example';
            }
            return answer;
        } finally {
            seen.pending -= 1;
        }
    };
    return seen;
}

/** Every frame at rest, or not answering. */
async function framesStill(box: HTMLElement): Promise<void> {
    const frames = [...box.querySelectorAll('iframe')].map((frame) => frame.contentWindow).filter((frame) => frame !== null);
    if (frames.length === 0) return;
    const left = new Set<unknown>(frames);
    await new Promise<void>((done) => {
        const over = () => {
            window.removeEventListener('message', heard);
            done();
        };
        const heard = (event: MessageEvent) => {
            if ((event.data as { duowaveStill?: unknown } | null)?.duowaveStill !== 'done') return;
            left.delete(event.source);
            if (left.size === 0) over();
        };
        window.addEventListener('message', heard);
        window.setTimeout(over, STILL_MS);
        for (const frame of frames) frame.postMessage({ duowaveStill: true }, '*');
    });
}

/** What the thing draws. `seen`: it is found and stands on the page. `nothing`: there is nothing of it to look at. */
interface LookProps {
    given: ShotGiven;
    seen: () => void;
    nothing: () => void;
    failed: () => void;
}

function FileLook({ given, seen, failed }: LookProps) {
    const { key, result } = given;
    const [url, setUrl] = useState<string | null>(null);
    const pdf = result.file?.look === 'pdf';
    useEffect(() => {
        if (!pdf)
            fetchShotBytes(key)
                .then((bytes) => setUrl(URL.createObjectURL(bytes)))
                .catch(failed);
    }, []);
    if (pdf) return <PdfCover id={result.id} version={result.version} bring={() => fetchShotBytes(key)} onDrawn={seen} onFail={failed} />;
    return url ? <img class="k-shot-drawing" src={url} alt="" onLoad={seen} onError={failed} /> : null;
}

/** Says it in the place of a drawing. */
function Now({ does }: { does: () => void }) {
    useEffect(does, []);
    return null;
}

const EXAMPLE = { example: true };

/** A thing of the Workshop on its example: a theme's colours, an app's window, a widget, a card. */
function MadeLook({ given, seen, nothing, failed }: LookProps) {
    const { draft: id, kind } = given.result;
    const [draft, setDraft] = useState<DraftView | null>(null);
    const [code, setCode] = useState<string | null>(null);
    const file = draft && windowFileOf(draft.files);
    useEffect(() => {
        if (!id) return nothing();
        api.workshopDraft(id).then(setDraft).catch(failed);
    }, []);
    useEffect(() => {
        if (draft && kind === 'theme') seen();
        if (draft && file && kind !== 'theme') panelCode(draft.id, file).then(setCode).catch(failed);
    }, [draft]);
    if (!draft) return null;
    if (kind === 'theme') return <Example draft={draft} />;
    if (!file) return <DraftCardPreview id={draft.id} nonce={0} trying={EXAMPLE} onWidget={seen} fallback={<Now does={nothing} />} />;
    // An app and a game are looked at by their window, a widget as it stands on the desk.
    const window = kind === 'app' || kind === 'game' ? 'any' : undefined;
    return code === null ? null : <DraftWidgetPreview id={draft.id} nonce={0} code={code} trying={EXAMPLE} bare window={window} onWidget={seen} onWindow={(has) => has && window && seen()} />;
}

function Look(props: LookProps) {
    const { result, page } = props.given;
    const paged = result.kind === 'page' || result.kind === 'window';
    useEffect(() => {
        if (paged && page) props.seen();
        if (paged && !page) props.failed();
    }, []);
    if (paged) return page ? <PageFrame id={result.id} version={result.version} title={result.title} isWindow={result.kind === 'window'} small given={page} /> : null;
    return result.kind === 'file' ? <FileLook {...props} /> : <MadeLook {...props} />;
}

export function ShotPage({ ticket }: { ticket: string }) {
    const [given, setGiven] = useState<ShotGiven | null>(null);
    const box = useRef<HTMLDivElement>(null);
    const requests = useMemo(watchRequests, []);
    // What the thing said of itself.
    const state = useRef<{ seen: boolean; over: 'nothing' | 'failed' | null }>({ seen: false, over: null });
    useEffect(() => {
        api.shotOpen(ticket, PANEL_AT())
            .then((answer) => {
                sessionStore.only(answer.key);
                setGiven(answer);
            })
            // The ticket is used or closed: the app stops waiting by itself.
            .catch(() => undefined);
    }, []);
    useEffect(() => {
        const node = box.current;
        if (!given || !node) return;
        const began = performance.now();
        let changed = began;
        let loaded = began;
        const frames = new Set<EventTarget>();
        const stir = () => {
            changed = performance.now();
        };
        const look = new MutationObserver(stir);
        look.observe(node, { subtree: true, childList: true, characterData: true, attributes: true });
        // A frame's `load` does not rise: it is caught on its way down.
        const onLoad = (event: Event) => {
            if (!event.target) return;
            frames.add(event.target);
            loaded = performance.now();
            stir();
        };
        node.addEventListener('load', onLoad, true);
        const say = (said: ShotSaid) => void api.shotSaid(given.key, said).catch(() => undefined);
        const stop = () => {
            window.clearInterval(timer);
            look.disconnect();
            node.removeEventListener('load', onLoad, true);
        };
        const timer = window.setInterval(() => {
            const now = performance.now();
            if (state.current.over === 'nothing' || requests.gone) return stop(), say({ nothing: true });
            const told = node.querySelector('[role="alert"], .c-dot-offline');
            if (state.current.over === 'failed' || requests.failed || told) return stop(), say({ why: requests.failed ?? told?.textContent ?? 'it did not open' });
            const own = [...node.querySelectorAll('iframe')];
            const ready = requests.pending === 0 && own.every((frame) => frames.has(frame)) && !node.querySelector('.is-waiting');
            const rest = now - changed > QUIET_MS && (own.length === 0 || now - loaded > DRAWS_MS);
            const late = now - began > MOST_MS;
            if (!state.current.seen) return late ? (stop(), say({ why: 'nothing came in time' })) : undefined;
            if (!(ready && rest) && !late) return;
            stop();
            void framesStill(node)
                .then(() => {
                    for (const move of document.getAnimations()) move.cancel();
                    return wait(LOOK_MS);
                })
                .then(() => say({ height: Math.ceil(node.getBoundingClientRect().height) }));
        }, LOOK_MS);
        return stop;
    }, [given]);
    const over = (how: 'nothing' | 'failed') => () => {
        state.current.over ??= how;
    };
    const kind = given?.result.kind;
    const whole = kind === 'page' || (kind === 'file' && given?.result.file?.look === 'pdf');
    return (
        <div ref={box} class={`k-shot${whole ? ' is-whole' : ''}${kind === 'window' || kind === 'file' ? ' is-bare' : ''}`} inert>
            {given && (
                <PanelContext.Provider value={EMPTY_PANEL}>
                    <Boundary name="small picture" fallback={<Now does={over('failed')} />}>
                        <Look given={given} seen={() => (state.current.seen = true)} nothing={over('nothing')} failed={over('failed')} />
                    </Boundary>
                </PanelContext.Provider>
            )}
        </div>
    );
}
