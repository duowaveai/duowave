// A page a task made, or a connection's window as it was kept, in a frame of its own (docs/plans/task-threads.md,
// sections 7 and 8). The gateway gives the version an address that is its key and closes it when nobody asks for it, so
// the panel asks again while the page is on the screen. The page has no origin and no network: what it wants of the
// outside it says to the panel (`client/page_helper.js` of the gateway), and the panel asks the person. A window gets
// the data its tool answered with, through the same bridge as a living one, and every call it makes is refused.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, problemOf, type McpWindowView, type ResultPlace } from '../api';
import { tr, useLanguage } from '../i18n';
import { KClose, KGlobe } from '../kit/icons';
import { allOf, isNow, type Layer } from '../marks/kinds/layer';
import { isPart } from '../marks/model';
import type { WindowBridge, WindowHost } from '../mcp-view/bridge';
import { hostContext } from '../mcp-view/view';
import { useTheme } from '../shell/theme';
import { ask } from '../ui/confirm';
import { gw } from '../via';

/** How the panel reaches the gateway: a page's policy lets its data come from its own folder there and nowhere else. */
export const PANEL_AT = (): string => `${location.origin}${gw('/').slice(0, -1)}`;

/** An address lives ten minutes after it was last asked for (result_pages.rs `IDLE`). */
const AGAIN_MS = 4 * 60_000;
/** Tried again soon after the gateway did not answer. */
const RETRY_MS = 15_000;

/** What a page says to the panel. */
type Said = { is: 'asked'; host: string } | { is: 'link'; href: string } | { is: 'place'; text: string; path: string } | { is: 'mark'; n: number } | { is: 'key'; key: string };

interface FrameProps {
    id: string;
    version: number;
    title: string;
    /** A connection's window: it is given the data it was kept with. */
    isWindow?: boolean;
    /** The marks on its parts: the page's helper draws their numbers and says which part was pressed. */
    layer?: Layer;
    /** Escape pressed in the page. */
    onEscape?: () => void;
    /** Drawn small: it is looked at, not used. */
    small?: boolean;
    /** Its address is known already: the window that takes its small picture has it (shot.tsx). */
    given?: ResultPlace;
}

/** The version's address for as long as it is shown; a new one only when the old one closed. */
function usePlace(id: string, version: number, given?: ResultPlace): { place: ResultPlace | null; problem: string | null } {
    const [place, setPlace] = useState<ResultPlace | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    useEffect(() => {
        if (given) return;
        let alive = true;
        let timer = 0;
        let got = false;
        setPlace(null);
        setProblem(null);
        const read = () =>
            api
                .resultPage(id, version, PANEL_AT())
                .then((next) => {
                    if (!alive) return;
                    got = true;
                    // The same address is the same page: it is not loaded again under the person's hands.
                    setPlace((known) => (known?.address === next.address ? known : next));
                    setProblem(null);
                    timer = window.setTimeout(read, AGAIN_MS);
                })
                .catch((error) => {
                    if (!alive) return;
                    if (!got) setProblem(problemOf(error));
                    timer = window.setTimeout(read, RETRY_MS);
                });
        void read();
        return () => {
            alive = false;
            window.clearTimeout(timer);
        };
    }, [id, version, given]);
    return { place: given ?? place, problem };
}

/** A link out of a page: its host is named, and the person says. */
async function openLink(href: string): Promise<boolean> {
    let address: URL;
    try {
        address = new URL(href);
    } catch {
        return false;
    }
    if (!['http:', 'https:', 'mailto:', 'tel:'].includes(address.protocol)) return false;
    const t = tr.results;
    const yes = await ask({ title: t.linkTitle(address.host || address.pathname), text: t.linkText(address.href), ok: t.linkOk });
    // The app's window gives a new window to the system's browser; the browser opens a tab.
    if (yes) window.open(address.href, '_blank', 'noopener,noreferrer');
    return yes;
}

export function PageFrame({ id, version, title, isWindow, layer, onEscape, small, given }: FrameProps) {
    const t = tr.results;
    const { place, problem } = usePlace(id, version, given);
    const frame = useRef<HTMLIFrameElement>(null);
    const [hosts, setHosts] = useState<string[]>([]);
    const [heard, setHeard] = useState(false);
    const [height, setHeight] = useState<number | null>(null);
    const src = useBridge(frame, place, !!isWindow, setHeight);
    const latest = useRef({ layer, onEscape });
    latest.current = { layer, onEscape };
    useEffect(() => setHosts([]), [place?.address]);
    useEffect(() => {
        if (small) return;
        const listen = (event: MessageEvent) => {
            if (!frame.current || event.source !== frame.current.contentWindow) return;
            const said = (event.data as { duowavePage?: Said } | null)?.duowavePage;
            if (!said || typeof said !== 'object') return;
            if (said.is === 'asked' && typeof said.host === 'string') setHosts((known) => (known.includes(said.host) || known.length >= 6 ? known : [...known, said.host.slice(0, 80)]));
            if (said.is === 'link' && typeof said.href === 'string') void openLink(said.href);
            const { layer } = latest.current;
            if (said.is === 'place' && typeof said.text === 'string') layer?.pick({ text: said.text, path: typeof said.path === 'string' ? said.path : '' });
            if (said.is === 'mark') {
                const pressed = layer?.shown.find((mark) => mark.n === said.n && isPart(mark.place));
                if (pressed) layer?.press(pressed.key);
            }
            if (said.is === 'key' && said.key === 'Escape') latest.current.onEscape?.();
        };
        window.addEventListener('message', listen);
        return () => window.removeEventListener('message', listen);
    }, [small]);
    const picking = !!layer?.on;
    const numbers = layer ? allOf(layer).flatMap((mark) => (isPart(mark.place) ? [{ n: mark.n, path: mark.place.path, text: mark.place.text, now: isNow(layer, mark.key) }] : [])) : [];
    const tellMarks = () => {
        const to = frame.current?.contentWindow;
        to?.postMessage({ duowavePick: picking, stay: true }, '*');
        to?.postMessage({ duowaveMarks: numbers }, '*');
    };
    useEffect(() => {
        if (src && !isWindow && !small) tellMarks();
    }, [picking, src, JSON.stringify(numbers), layer?.looked]);
    if (problem && !place)
        return small ? null : (
            <p class="k-rs-cut" role="alert">
                {problem}
            </p>
        );
    if (!place) return small ? null : <p class="k-rs-cut">{t.opening}</p>;
    return (
        <>
            {!small && hosts.length > 0 && !heard && (
                <p class="k-rs-net" role="note">
                    <KGlobe size={14} />
                    <span>{t.noNetwork(hosts)}</span>
                    <button type="button" class="k-icon-btn" aria-label={t.hide} title={t.hide} onClick={() => setHeard(true)}>
                        <KClose size={16} />
                    </button>
                </p>
            )}
            <iframe
                ref={frame}
                class="k-rs-frame"
                title={title}
                src={src}
                sandbox="allow-scripts allow-forms"
                tabIndex={small ? -1 : undefined}
                style={isWindow && height !== null && (!small || given) ? { height: `${height}px` } : undefined}
                onLoad={() => !isWindow && !small && tellMarks()}
            />
        </>
    );
}

/** A tool's answer that did not run, for a kept window. */
const refused = () => ({ content: [{ type: 'text' as const, text: tr.results.keptWindow }], isError: true });

/** The frame's address: a page's at once, a window's when the bridge stands and listens. */
function useBridge(frame: { current: HTMLIFrameElement | null }, place: ResultPlace | null, isWindow: boolean, onHeight: (height: number) => void): string | undefined {
    const theme = useTheme();
    const language = useLanguage();
    const [src, setSrc] = useState<string | undefined>(undefined);
    const bridge = useRef<WindowBridge | null>(null);
    const contextOf = (view: McpWindowView) => hostContext({ mode: 'inline', dark: theme.mode === 'dark', language, fullHeight: 0, toolInfo: view.toolInfo });
    useEffect(() => {
        setSrc(undefined);
        if (!place) return;
        if (!isWindow) return setSrc(gw(place.address));
        const target = frame.current?.contentWindow;
        const view = place.window;
        if (!target || !view) return;
        let over = false;
        let made: WindowBridge | null = null;
        const host: WindowHost = {
            callTool: async () => refused(),
            readResource: async () => {
                throw new Error(tr.results.keptWindow);
            },
            message: async () => false,
            modelContext: async () => undefined,
            openLink,
            log: () => undefined,
            size: (next) => onHeight(Math.max(48, Math.ceil(next))),
            displayMode: () => 'inline',
            closeAsked: () => undefined,
        };
        const allowed = view.domains?.allowed;
        import('../mcp-view/bridge')
            .then(({ openBridge }) =>
                openBridge(
                    target,
                    host,
                    contextOf(view),
                    { arguments: view.arguments ?? {}, result: view.result ?? { content: [] } },
                    {
                        connectDomains: allowed?.connect ?? [],
                        resourceDomains: allowed?.resource ?? [],
                        frameDomains: allowed?.frame ?? [],
                        baseUriDomains: allowed?.baseUri ?? [],
                    },
                ),
            )
            .then((opened) => {
                if (over) return opened.close();
                made = opened;
                bridge.current = opened;
                setSrc(gw(place.address));
            })
            .catch(() => undefined);
        return () => {
            over = true;
            made?.close();
            bridge.current = null;
        };
    }, [place?.address, isWindow]);
    // The theme and the language as they change: only what changed goes to the window.
    useEffect(() => {
        if (place?.window && src) bridge.current?.context(contextOf(place.window));
    }, [src, theme.mode, theme.theme.id, language]);
    return src;
}
