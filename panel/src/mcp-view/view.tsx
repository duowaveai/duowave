// A server's window (MCP Apps, docs/plans/mcp-apps.md, stages 2 and 3): the frame of one tool call and the bridge to
// it. The page comes from the gateway (`/mcp-view/<id>`, its content policy in the header) into a frame with scripts
// and forms only: no origin of its own, no popups, no way to move the panel. The bridge and its package load as a
// chunk of their own the first time a window opens (bridge.ts); this file holds no code of the package, only its
// types. What a window asks goes through the gateway's view routes, which check it again:
//
// - tools of its own server, the confirm sheet first for one that changes data or costs money;
// - its words into the talk right after the person touched the window (the panel saw the focus move into its frame),
//   else after the person's yes; once a touch, three a minute, past that the gateway stops the window;
// - context for the model's next answer, links after a yes, log lines into the gateway's log.
//
// «Во весь экран» puts the same element over DuoWave's window (the frame never moves, so the window keeps what it
// holds). Closing sends `ui/resource-teardown`, then the gateway forgets the view. The place keeps its line: a gone
// window shows the tool's text and «Окно закрыто».

import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import type { McpUiHostContext, McpUiStyleVariableKey, McpUiStyles } from '@modelcontextprotocol/ext-apps/app-bridge';
import type { CallToolResult, ReadResourceResult, Tool } from '@modelcontextprotocol/client';

import { ApiError, McpWindowView, api, can, problemOf } from '../api';
import { onPhone } from '../chat/state';
import { formatList, tr, useLanguage } from '../i18n';
import { KClose } from '../kit/icons';
import { Button, CardHead, IconButton } from '../kit/parts';
import { useTheme } from '../shell/theme';
import { ask } from '../ui/confirm';
import { gw } from '../via';
import type { WindowBridge, WindowHost } from './bridge';
import './view.css';

type Mode = 'inline' | 'fullscreen';

/** Inline, a window grows up to this; past it, its page scrolls inside. */
const MAX_INLINE = 600;
/** The height before the window says its own. */
const FIRST_HEIGHT = 160;
const MIN_HEIGHT = 48;
/** A touch counts for a message this long (the gateway's `TOUCH_MS`). */
const TOUCH_MS = 3000;
/** The window's teardown answer is waited for no longer. */
const TEARDOWN_MS = 1500;
/** Log lines a window may send a minute; the gateway takes as many. */
const LOGS_A_MINUTE = 20;

/** The palette as the spec names it, from the kit's tokens: the window draws in the panel's colours. */
const STYLES: Array<[McpUiStyleVariableKey, string]> = [
    ['--color-background-primary', '--k-surface'],
    ['--color-background-secondary', '--k-card'],
    ['--color-background-tertiary', '--k-ground'],
    ['--color-background-inverse', '--k-ink'],
    ['--color-background-ghost', '--k-hover'],
    ['--color-text-primary', '--k-text'],
    ['--color-text-secondary', '--k-sub'],
    ['--color-text-tertiary', '--k-mute'],
    ['--color-text-inverse', '--k-on-ink'],
    ['--color-text-danger', '--k-danger'],
    ['--color-text-success', '--k-ok'],
    ['--color-text-warning', '--k-warn'],
    ['--color-text-disabled', '--k-mute'],
    ['--color-border-primary', '--k-line'],
    ['--color-border-secondary', '--k-line-soft'],
    ['--color-border-danger', '--k-danger'],
    ['--color-ring-primary', '--k-text'],
    ['--font-sans', '--k-font'],
    ['--font-mono', '--k-font-mono'],
    ['--border-radius-xs', '--k-r-tile'],
    ['--border-radius-sm', '--k-r-seg'],
    ['--border-radius-md', '--k-r-inner'],
    ['--border-radius-lg', '--k-r-card'],
    ['--border-radius-xl', '--k-r-dock'],
    ['--border-radius-full', '--k-r-pill'],
    ['--shadow-sm', '--k-shadow-tab'],
    ['--shadow-md', '--k-shadow-widget'],
    ['--shadow-lg', '--k-shadow-window'],
];

/** The kit's tokens as they are now, in the theme and the mode on screen. */
export function stylesNow(): McpUiStyles {
    const css = getComputedStyle(document.documentElement);
    const variables: Partial<McpUiStyles> = {};
    for (const [spec, ours] of STYLES) {
        const value = css.getPropertyValue(ours).trim();
        if (value) variables[spec] = value;
    }
    return variables as McpUiStyles;
}

const media = (query: string): boolean => typeof matchMedia === 'function' && matchMedia(query).matches;

/** What a window is told about its host: theme and palette, language, time zone, its size and modes. */
export function hostContext({
    mode,
    only,
    dark,
    language,
    fullHeight,
    toolInfo,
}: {
    mode: Mode;
    /** It stands in this mode only: an app's page of the whole place. */
    only?: boolean;
    dark: boolean;
    language: string;
    fullHeight: number;
    toolInfo?: Record<string, unknown> | null;
}): McpUiHostContext {
    return {
        ...(toolInfo ? { toolInfo: { tool: toolInfo as unknown as Tool } } : {}),
        theme: dark ? 'dark' : 'light',
        styles: { variables: stylesNow() },
        displayMode: mode,
        availableDisplayModes: only ? [mode] : ['inline', 'fullscreen'],
        containerDimensions: mode === 'fullscreen' && fullHeight > 0 ? { height: fullHeight } : { maxHeight: MAX_INLINE },
        locale: language,
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        userAgent: 'DuoWave',
        platform: onPhone() ? 'mobile' : 'web',
        deviceCapabilities: { touch: media('(pointer: coarse)'), hover: media('(hover: hover)') },
    };
}

/** A tool call's window: its tool's description goes with the context. */
const contextOf = (info: McpWindowView, mode: Mode, dark: boolean, language: string, fullHeight: number): McpUiHostContext =>
    hostContext({ mode, dark, language, fullHeight, toolInfo: info.toolInfo });

/** A tool's answer that did not run, for the window. */
const refused = (text: string): CallToolResult => ({ content: [{ type: 'text', text }], isError: true });

const statusOf = (error: unknown): number => (error instanceof ApiError ? error.status : 0);

export interface McpViewProps {
    /** The view's id: the gateway knows the call by it. */
    id: string;
    /** The place already knows the window is gone (the chat line says so): no frame, the tool's text. */
    alive?: boolean;
    /** The tool's text as the place keeps it: shown once the window is gone. */
    text?: string;
    /** The server's and the tool's names as the place knows them, for a gone window. */
    server?: string;
    tool?: string;
    /** Inside a card already (an agent's work, the test chat): no card of its own. */
    flat?: boolean;
    mode?: Mode;
    /** The window's words go into the talk: the chat says them into its thread, the test chat asks them. */
    onPhrase: (phrase: string) => void;
    /** At an agent's work the words went to the agent: the place reads its talk again. */
    onSent?: () => void;
    /** The place forgets its windows when it goes (the test chat): the gateway forgets the view as well. */
    closeOnLeave?: boolean;
}

/** A window of a tool's call: inline under its answer, or over DuoWave's window. */
export function McpView(props: McpViewProps) {
    const { id, alive = true, flat, mode: firstMode = 'inline' } = props;
    const t = tr.mcpView;
    const theme = useTheme();
    const language = useLanguage();
    const [info, setInfo] = useState<McpWindowView | null>(null);
    const [gone, setGone] = useState(!alive);
    const [stopped, setStopped] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [src, setSrc] = useState<string | undefined>(undefined);
    const [height, setHeight] = useState(FIRST_HEIGHT);
    const [mode, setMode] = useState<Mode>(firstMode);
    const [fullHeight, setFullHeight] = useState(0);
    // The line's height while the window is over the screen: the talk under it does not jump.
    const [kept, setKept] = useState(0);
    const [closing, setClosing] = useState(false);
    const box = useRef<HTMLDivElement>(null);
    const frame = useRef<HTMLIFrameElement>(null);
    const bridge = useRef<WindowBridge | null>(null);
    // The latest props and state for the bridge's handlers, made once.
    const latest = useRef({ props, info, mode });
    latest.current = { props, info, mode };
    // When the focus last went into the frame, and the touch a message already took.
    const touch = useRef({ at: 0, spent: 0 });
    // One sheet at a time from a window: what it asks meanwhile is refused at once.
    const asking = useRef(false);
    const logs = useRef<number[]>([]);

    useEffect(() => {
        if (!alive) setGone(true);
    }, [alive]);

    // What the window is opened with. Gone: only the text.
    useEffect(() => {
        if (!alive) return;
        const abort = new AbortController();
        api.mcpWindow(id, abort.signal)
            .then((view) => {
                if (abort.signal.aborted) return;
                if (view.stopped) setStopped(true);
                if (!view.alive) setGone(true);
                setInfo(view);
            })
            .catch((error) => {
                if (abort.signal.aborted) return;
                if (statusOf(error) === 404) setGone(true);
                else setProblem(problemOf(error));
            });
        return () => abort.abort();
    }, [id, alive]);

    const open = !!info?.alive && !gone && !stopped && !problem;

    /** The gateway's answer said the window is gone or stopped. */
    const ended = (error: unknown): void => {
        const status = statusOf(error);
        if (status === 429) setStopped(true);
        else if (status === 404) setGone(true);
    };

    /** The focus comes back to the panel: the next press inside the window is a new touch. */
    const takeFocus = (): void => box.current?.focus({ preventScroll: true });

    /** A sheet for the window: one at a time; the focus is the panel's first, so closing it gives no false touch. */
    const sheet = async (question: Parameters<typeof ask>[0]): Promise<boolean | null> => {
        if (asking.current) return null;
        asking.current = true;
        takeFocus();
        try {
            return await ask(question);
        } finally {
            asking.current = false;
        }
    };

    const host: WindowHost = {
        callTool: async (name, args) => {
            try {
                let answer = await api.mcpWindowCall(id, name, args, false);
                if (answer.confirm) {
                    const yes = await sheet({ title: t.callTitle, text: answer.confirm.text, ok: t.callOk, danger: answer.confirm.destructive });
                    if (!yes) return refused(t.declined);
                    answer = await api.mcpWindowCall(id, name, args, true);
                }
                return (answer.result as CallToolResult | undefined) ?? refused(t.declined);
            } catch (error) {
                ended(error);
                return refused(problemOf(error));
            }
        },
        readResource: async (uri) => {
            try {
                return (await api.mcpWindowRead(id, uri)) as ReadResourceResult;
            } catch (error) {
                ended(error);
                throw new Error(problemOf(error));
            }
        },
        message: async (text) => {
            if (!text || asking.current) return false;
            const now = Date.now();
            const at = touch.current.at;
            const touched = at > 0 && at !== touch.current.spent && now - at < TOUCH_MS;
            // A touch is spent at once: the same touch twice would stop the window.
            if (touched) {
                touch.current.spent = at;
                takeFocus();
            }
            try {
                let answer = await api.mcpWindowMessage(id, touched ? { text, touched: true, touch: at } : { text });
                if (answer.ask) {
                    const yes = await sheet({ title: t.messageTitle, text: answer.ask, ok: t.messageOk });
                    if (!yes) return false;
                    answer = await api.mcpWindowMessage(id, { text, asked: true });
                }
                if (answer.phrase) latest.current.props.onPhrase(answer.phrase);
                else if (answer.sent) latest.current.props.onSent?.();
                return !!(answer.phrase || answer.sent);
            } catch (error) {
                ended(error);
                return false;
            }
        },
        modelContext: async (text) => {
            try {
                await api.mcpWindowContext(id, text);
            } catch (error) {
                ended(error);
            }
        },
        openLink: async (url) => {
            let address: URL;
            try {
                address = new URL(url);
            } catch {
                return false;
            }
            if (!['http:', 'https:', 'mailto:'].includes(address.protocol)) return false;
            const server = latest.current.info?.server ?? latest.current.props.server ?? '';
            if (!(await sheet({ title: t.linkTitle, text: t.linkText(server, address.href), ok: t.linkOk }))) return false;
            // The app's window gives a new window to the system's browser; the browser opens a tab.
            window.open(address.href, '_blank', 'noopener,noreferrer');
            return true;
        },
        log: (level, logger, data) => {
            const now = Date.now();
            logs.current = logs.current.filter((at) => now - at < 60_000);
            if (logs.current.length >= LOGS_A_MINUTE) return;
            logs.current.push(now);
            api.mcpWindowLog(id, { level, logger, data }).catch(ended);
        },
        size: (next) => setHeight(Math.min(MAX_INLINE, Math.max(MIN_HEIGHT, Math.ceil(next)))),
        displayMode: (asked) => {
            const next: Mode = asked === 'fullscreen' ? 'fullscreen' : 'inline';
            toMode(next);
            return next;
        },
        closeAsked: () => void close(),
    };
    const hostRef = useRef(host);
    hostRef.current = host;

    // The bridge: its chunk loads, it listens to the frame's own window, and only then the frame gets its page.
    useEffect(() => {
        if (!open || !info) return;
        const target = frame.current?.contentWindow;
        if (!target) return;
        let over = false;
        let made: WindowBridge | null = null;
        // Each request goes to the host of the latest render.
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
        const allowed = info.domains?.allowed;
        import('./bridge')
            .then(({ openBridge }) =>
                openBridge(
                    target,
                    relay,
                    contextOf(info, latest.current.mode, theme.mode === 'dark', language, 0),
                    { arguments: info.arguments ?? {}, result: info.result ?? { content: [] } },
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
                setSrc(gw(`/mcp-view/${encodeURIComponent(id)}`));
            })
            .catch((error: unknown) => !over && setProblem(error instanceof Error ? error.message : String(error)));
        return () => {
            over = true;
            made?.close();
            bridge.current = null;
        };
    }, [open, info]);

    // Theme, language and size as they change: only what changed goes to the window.
    useEffect(() => {
        if (info && src) bridge.current?.context(contextOf(info, mode, theme.mode === 'dark', language, fullHeight));
    }, [src, theme.mode, theme.theme.id, language, mode, fullHeight]);

    // A touch: the focus went from the panel into this window's frame (a click or a tab into it).
    useEffect(() => {
        if (!open) return;
        const blur = (): void => {
            if (document.activeElement && document.activeElement === frame.current) touch.current.at = Date.now();
        };
        window.addEventListener('blur', blur);
        return () => window.removeEventListener('blur', blur);
    }, [open]);

    // Over the screen, the window's height is the frame's own: the window is told it.
    useLayoutEffect(() => {
        const element = frame.current;
        if (mode !== 'fullscreen' || !element || typeof ResizeObserver === 'undefined') return;
        const watch = new ResizeObserver(() => setFullHeight(Math.round(element.clientHeight)));
        watch.observe(element);
        return () => watch.disconnect();
    }, [mode, open]);

    // The test chat forgets its windows when it goes.
    useEffect(
        () => () => {
            if (latest.current.props.closeOnLeave) api.closeMcpWindow(id).catch(() => undefined);
        },
        [id],
    );

    function toMode(next: Mode): void {
        if (next === 'fullscreen' && latest.current.mode !== 'fullscreen') setKept(box.current?.offsetHeight ?? 0);
        if (next === 'inline') setKept(0);
        setMode(next);
    }

    async function close(): Promise<void> {
        if (closing) return;
        setClosing(true);
        await bridge.current?.teardown(TEARDOWN_MS);
        try {
            await api.closeMcpWindow(id);
        } catch {
            // Gone already: it closes all the same.
        }
        setMode('inline');
        setKept(0);
        setGone(true);
    }

    const server = info?.server ?? props.server ?? '';
    const tool = info?.toolTitle || info?.tool || props.tool || '';
    const words = props.text ?? info?.text;
    if (gone || stopped || problem)
        return <McpViewGone text={words} server={server} tool={tool} flat={flat} note={stopped ? t.stopped : problem ? t.failed(problem) : t.closed} />;
    if (!info)
        return (
            <div class={`k-mcp-view${flat ? ' is-flat' : ' k-card'} is-wait`} aria-busy="true">
                <span class="k-spinner" aria-hidden="true" />
            </div>
        );

    const full = mode === 'fullscreen';
    const asked = can('connectors.manage') ? (info.domains?.asked ?? []) : [];
    return (
        <>
            <div
                ref={box}
                tabIndex={-1}
                class={`k-mcp-view${flat && !full ? ' is-flat' : ' k-card'}${full ? ' is-full' : ''}`}
                role="group"
                aria-label={t.frameTitle(tool, server)}
            >
                <CardHead
                    title={tool}
                    sub={server}
                    end={
                        <div class="k-card-actions">
                            <Button kind="ghost" size="sm" onClick={() => toMode(full ? 'inline' : 'fullscreen')}>
                                {full ? t.inline : t.fullscreen}
                            </Button>
                            <IconButton label={t.close} icon={KClose} kind="plain" size={16} disabled={closing} onClick={() => void close()} />
                        </div>
                    }
                />
                <iframe
                    ref={frame}
                    class={`k-mcp-view-frame${info.prefersBorder === false ? ' is-bare' : ''}`}
                    title={t.frameTitle(tool, server)}
                    sandbox="allow-scripts allow-forms"
                    referrerpolicy="no-referrer"
                    src={src}
                    style={full ? undefined : { height: `${height}px` }}
                />
                {asked.length > 0 && <p class="k-small">{t.asked(formatList(asked))}</p>}
            </div>
            {full && kept > 0 && <div style={{ height: `${kept}px` }} aria-hidden="true" />}
        </>
    );
}

/** A window that is gone: the tool's text and «Окно закрыто» (or why it ended). */
export function McpViewGone({ text, server, tool, note, flat }: { text?: string; server?: string; tool?: string; note?: string; flat?: boolean }) {
    return (
        <div class={`k-mcp-view is-gone${flat ? ' is-flat' : ' k-card'}`}>
            {!flat && tool && <CardHead title={tool} sub={server} />}
            {text && <p class="k-mcp-view-text">{text}</p>}
            <p class="k-small">{note ?? tr.mcpView.closed}</p>
        </div>
    );
}
