// An app's HTML window (docs/plans/widgets-apps.md, stage 6): its `window.html` from the gateway
// (`/app-window/<id>/<version>`, the content policy in the header) in the same frame as a server's window (view.tsx):
// scripts and forms only, no origin, no referrer. The page speaks MCP Apps through the official bridge (bridge.ts, its
// own chunk). Its tools are the app's own functions (`contributes.panel.calls`) and three answered here:
// `duowave_file`, `duowave_theme`, `duowave_language`. The app is this component's prop, never a word of the page, so
// a page reaches only its own app. It does not write into the talk (`talk: false`) and reads no resources.

import { useContext, useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import type { CallToolResult } from '@modelcontextprotocol/client';

import { api, fetchPluginFile, problemOf } from '../api';
import { tr, useLanguage } from '../i18n';
import { Button, CardHead } from '../kit/parts';
import { DeskTall } from '../shell/desk-tall';
import { useTheme } from '../shell/theme';
import { ask } from '../ui/confirm';
import { gw } from '../via';
import { asToolResult, refusal, toolRoute, type ToolResult } from './app-window-model';
import type { WindowBridge, WindowHost } from './bridge';
import { hostContext } from './view';
import './view.css';

type Mode = 'inline' | 'fullscreen';

/**
 * Heights: a tile grows up to its most, a screen further; the page says its own. A page that fills its frame (`html,
 * body { height: 100% }`, a map) has none: it says 0 (app_window.js) and gets `fill`. A tile's height dragged on the
 * desk is kept and wins over both.
 */
const HEIGHT = { tile: { first: 160, most: 600, fill: 360 }, screen: { first: 320, most: 4000, fill: 640 } };
const LEAST = 48;
/** A picture larger than this is not given to a page (the gateway's page limit off the station). */
const FILE_MOST = 2 * 1024 * 1024;
/** The kit's tokens `duowave_theme` gives, besides the series. */
const TOKENS = ['ground', 'surface', 'card', 'line', 'line-soft', 'hover', 'text', 'sub', 'mute', 'accent', 'on-accent', 'accent-text', 'ink', 'on-ink'];
TOKENS.push('ok', 'warn', 'danger', 'tone-up', 'tone-down', 'tone-flat', 'on-series', 'r-card', 'r-inner', 'r-tile', 'r-pill', 'font', 'font-head', 'font-mono');

export interface AppWindowProps {
    /** The app's id: every call of the page goes to it. */
    app: string;
    /** The page's path on the gateway. */
    page: string;
    title: string;
    mode: 'screen' | 'tile';
    /** A screen of the whole place between the top bar and the dock (`contributes.panel.menu.fill`): no card, no head. */
    fill?: boolean;
    prefersBorder?: boolean;
    /** The app's languages, for `duowave_language`. */
    languages?: string[];
    /** Instead of the app's function (a draft: the Workshop's sandbox). */
    call?: (name: string, args: Record<string, unknown>) => Promise<unknown>;
}

const dataUrl = (blob: Blob): Promise<string> =>
    new Promise((done, fail) => {
        const reader = new FileReader();
        reader.onload = () => done(String(reader.result));
        reader.onerror = () => fail(reader.error);
        reader.readAsDataURL(blob);
    });

/** The theme now: the kit's tokens and the data colours. */
function themeNow(mode: string, theme: string, glass: boolean): Record<string, unknown> {
    const css = getComputedStyle(document.documentElement);
    const read = (name: string): string => css.getPropertyValue(name).trim();
    const tokens: Record<string, string> = {};
    for (const name of TOKENS) if (read(`--k-${name}`)) tokens[`--k-${name}`] = read(`--k-${name}`);
    const series = [1, 2, 3, 4, 5, 6].map((n) => read(`--k-series-${n}`)).filter(Boolean);
    return { mode, theme, glass, tokens, series };
}

/** An app's window: a screen of its own or a desk tile (the desk widget gives the head). */
export function AppWindow(props: AppWindowProps) {
    const { app, page, title, mode: place, prefersBorder } = props;
    const fill = place === 'screen' && !!props.fill;
    const t = tr.mcpView;
    const theme = useTheme();
    const language = useLanguage();
    const limits = HEIGHT[place];
    const [src, setSrc] = useState<string | undefined>(undefined);
    const [problem, setProblem] = useState<string | null>(null);
    const [height, setHeight] = useState(limits.first);
    const kept = useContext(DeskTall);
    // A page of the whole place is told it has the full screen, with the height it got: it lays itself out by that.
    const [mode, setMode] = useState<Mode>(fill ? 'fullscreen' : 'inline');
    const [fullHeight, setFullHeight] = useState(0);
    const frame = useRef<HTMLIFrameElement>(null);
    const bridge = useRef<WindowBridge | null>(null);
    const latest = useRef({ props, theme, language });
    latest.current = { props, theme, language };
    const asking = useRef(false);

    const answer = async (name: string, args: Record<string, unknown>): Promise<ToolResult> => {
        const now = latest.current;
        switch (toolRoute(name)) {
            case 'theme':
                return asToolResult(themeNow(now.theme.mode, now.theme.theme.id, now.theme.theme.material === 'glass'));
            case 'language':
                return asToolResult({ locale: now.language, languages: now.props.languages?.length ? now.props.languages : [now.language] });
            case 'file': {
                const blob = await fetchPluginFile(now.props.app, String(args.name ?? ''));
                if (blob.size > FILE_MOST) return refusal(t.appFileTooBig);
                const url = await dataUrl(blob);
                const mimeType = blob.type || 'application/octet-stream';
                const data = url.slice(url.indexOf(',') + 1);
                return { content: [{ type: 'image', data, mimeType }], structuredContent: { name: String(args.name ?? ''), mimeType, url } };
            }
            default:
                return asToolResult(now.props.call ? await now.props.call(name, args) : await api.callPackage(now.props.app, name, args));
        }
    };

    const host: WindowHost = {
        callTool: async (name, args) => {
            try {
                return (await answer(name, args)) as CallToolResult;
            } catch (error) {
                return refusal(error instanceof Error && !('status' in error) ? error.message : problemOf(error)) as CallToolResult;
            }
        },
        readResource: async () => {
            throw new Error(t.appNoResources);
        },
        message: async () => false,
        modelContext: async () => undefined,
        openLink: async (url) => {
            let address: URL;
            try {
                address = new URL(url);
            } catch {
                return false;
            }
            if (!['http:', 'https:', 'mailto:'].includes(address.protocol) || asking.current) return false;
            asking.current = true;
            try {
                if (!(await ask({ title: t.linkTitle, text: t.linkText(latest.current.props.title, address.href), ok: t.linkOk }))) return false;
            } finally {
                asking.current = false;
            }
            window.open(address.href, '_blank', 'noopener,noreferrer');
            return true;
        },
        // Log lines of an app's page are dropped.
        log: () => undefined,
        size: (next) => setHeight(next <= 0 ? limits.fill : Math.min(limits.most, Math.max(LEAST, Math.ceil(next)))),
        displayMode: (asked) => {
            const next: Mode = fill || asked === 'fullscreen' ? 'fullscreen' : 'inline';
            setMode(next);
            return next;
        },
        closeAsked: () => !fill && setMode('inline'),
    };
    const hostRef = useRef(host);
    hostRef.current = host;

    const context = () => hostContext({ mode, only: fill, dark: theme.mode === 'dark', language, fullHeight });

    // The bridge: its chunk loads, it listens to the frame's own window, and only then the frame gets its page.
    useEffect(() => {
        const target = frame.current?.contentWindow;
        if (!target) return;
        let over = false;
        let made: WindowBridge | null = null;
        setSrc(undefined);
        setProblem(null);
        const relay: WindowHost = {
            callTool: (name, args) => hostRef.current.callTool(name, args),
            readResource: (uri) => hostRef.current.readResource(uri),
            message: (text) => hostRef.current.message(text),
            modelContext: (text) => hostRef.current.modelContext(text),
            openLink: (url) => hostRef.current.openLink(url),
            log: (level, logger, data) => hostRef.current.log(level, logger, data),
            size: (next) => hostRef.current.size(next),
            displayMode: (asked) => hostRef.current.displayMode(asked),
            closeAsked: () => hostRef.current.closeAsked(),
        };
        const none = { connectDomains: [], resourceDomains: [], frameDomains: [], baseUriDomains: [] };
        import('./bridge')
            .then(({ openBridge }) => openBridge(target, relay, context(), undefined, none, { talk: false }))
            .then((opened) => {
                if (over) return opened.close();
                made = opened;
                bridge.current = opened;
                setSrc(gw(page));
            })
            .catch((error: unknown) => !over && setProblem(error instanceof Error ? error.message : String(error)));
        return () => {
            over = true;
            made?.close();
            bridge.current = null;
        };
    }, [app, page]);

    // Theme, language and size as they change.
    useEffect(() => {
        if (src) bridge.current?.context(context());
    }, [src, theme.mode, theme.theme.id, language, mode, fullHeight]);

    useLayoutEffect(() => {
        const element = frame.current;
        if (mode !== 'fullscreen' || !element || typeof ResizeObserver === 'undefined') return;
        const watch = new ResizeObserver(() => setFullHeight(Math.round(element.clientHeight)));
        watch.observe(element);
        return () => watch.disconnect();
    }, [mode]);

    const full = mode === 'fullscreen' && !fill;
    const toggle = (
        <Button kind="ghost" size="sm" onClick={() => setMode(full ? 'inline' : 'fullscreen')}>
            {full ? t.inline : t.fullscreen}
        </Button>
    );
    const head = !fill && (place === 'screen' || full);
    return (
        <div class={`k-mcp-view${fill ? ' is-fill' : full ? ' k-card is-full' : place === 'screen' ? ' k-card' : ' is-flat'}`} role="group" aria-label={t.appFrameTitle(title)}>
            {head && <CardHead title={title} end={<div class="k-card-actions">{toggle}</div>} />}
            {problem && (
                <p class="k-small" role="alert">
                    {t.appFailed(problem)}
                </p>
            )}
            <iframe
                ref={frame}
                class={`k-mcp-view-frame${prefersBorder === false || place === 'tile' || fill ? ' is-bare' : ''}`}
                title={t.appFrameTitle(title)}
                sandbox="allow-scripts allow-forms"
                referrerpolicy="no-referrer"
                src={src}
                style={full || fill ? undefined : { height: `${place === 'tile' && kept ? kept : height}px` }}
            />
        </div>
    );
}
