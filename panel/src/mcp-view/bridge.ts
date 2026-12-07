// The bridge of a server's window (MCP Apps, docs/plans/mcp-apps.md, stage 2): the official `AppBridge` of
// `@modelcontextprotocol/ext-apps` with DuoWave's handlers. view.tsx loads this file by a dynamic import the first
// time a window opens, so the package and its peers (`@modelcontextprotocol/client`, `core`, `zod`) are a chunk of
// their own and the panel starts as fast as without them. Here is the protocol only: what a window may do is decided
// by view.tsx and checked again by the gateway's view routes.

import { AppBridge, PostMessageTransport, type McpUiDisplayMode, type McpUiHostContext, type McpUiResourceCsp } from '@modelcontextprotocol/ext-apps/app-bridge';
import type { CallToolResult, ContentBlock, ReadResourceResult } from '@modelcontextprotocol/client';

/** What the panel does for a window: view.tsx answers each of its requests. */
export interface WindowHost {
    callTool(name: string, args: Record<string, unknown>): Promise<CallToolResult>;
    readResource(uri: string): Promise<ReadResourceResult>;
    /** The window's words into the talk; false: they did not go. */
    message(text: string): Promise<boolean>;
    /** The window's context for the model's next answer; empty forgets it. */
    modelContext(text: string): Promise<void>;
    /** A link the window asks to open; false: it was not opened. */
    openLink(url: string): Promise<boolean>;
    log(level: string, logger: string | undefined, data: unknown): void;
    /** The height the window's page needs. */
    size(height: number): void;
    /** The display mode the window asks for; the answer is the mode it gets. */
    displayMode(mode: McpUiDisplayMode): McpUiDisplayMode;
    /** The window asked to be closed. */
    closeAsked(): void;
}

/** The open bridge, as view.tsx holds it. */
export interface WindowBridge {
    /** The host context now, whole: only what changed goes to the window. */
    context(next: McpUiHostContext): void;
    /** `ui/resource-teardown`: the window may keep what it holds. Answered or not, it ends after `ms`. */
    teardown(ms: number): Promise<void>;
    close(): void;
}

/** The call the window shows: its input and its result, sent once the window says it is ready. */
export interface WindowCall {
    arguments: Record<string, unknown>;
    result: Record<string, unknown>;
}

/** The host's name for the window. The protocol's version is agreed by the bridge itself. */
const HOST = { name: 'DuoWave', version: '1.0.0' };

/** A message's words: the text blocks, one after another. The host takes text only (`message: {text}`). */
function wordsOf(content: ContentBlock[] | undefined): string {
    return (content ?? [])
        .map((block) => (block.type === 'text' ? block.text : ''))
        .filter(Boolean)
        .join('\n')
        .trim();
}

/** How the bridge opens: `talk: false` (an app's own window) offers neither `ui/message` nor model context. */
export interface BridgeOptions {
    talk?: boolean;
}

/**
 * Opens the bridge to a window's frame: `frame` is the frame's own window, the only source whose messages are taken
 * (`PostMessageTransport` checks `event.source`, never the origin: the frame has none). Connected before the frame
 * gets its page, so the window's `ui/initialize` is never missed. Without `call` no tool input or result is sent.
 */
export async function openBridge(
    frame: Window,
    host: WindowHost,
    context: McpUiHostContext,
    call: WindowCall | undefined,
    csp: McpUiResourceCsp,
    options: BridgeOptions = {},
): Promise<WindowBridge> {
    const talk = options.talk ?? true;
    const bridge = new AppBridge(
        null,
        HOST,
        {
            openLinks: {},
            serverTools: {},
            serverResources: {},
            logging: {},
            sandbox: { csp },
            ...(talk ? { updateModelContext: { text: {}, structuredContent: {} }, message: { text: {} } } : {}),
        },
        { hostContext: context },
    );
    bridge.oncalltool = (params) => host.callTool(params.name, params.arguments ?? {});
    bridge.onreadresource = (params) => host.readResource(params.uri);
    if (talk) {
        bridge.onmessage = async (params) => ({ isError: !(await host.message(wordsOf(params.content))) });
        bridge.onupdatemodelcontext = async (params) => {
            const text = wordsOf(params.content) || (params.structuredContent ? JSON.stringify(params.structuredContent) : '');
            await host.modelContext(text);
            return {};
        };
    }
    bridge.onopenlink = async (params) => ({ isError: !(await host.openLink(params.url)) });
    bridge.onrequestdisplaymode = async (params) => ({ mode: host.displayMode(params.mode) });
    bridge.addEventListener('sizechange', (params) => {
        if (typeof params.height === 'number' && Number.isFinite(params.height)) host.size(params.height);
    });
    bridge.addEventListener('loggingmessage', (params) => host.log(params.level, params.logger, params.data));
    bridge.addEventListener('requestteardown', () => host.closeAsked());
    // The window is ready: the call's input, then its result (a window opened again gets them again).
    if (call)
        bridge.addEventListener('initialized', () => {
            void bridge.sendToolInput({ arguments: call.arguments }).catch(() => undefined);
            void bridge.sendToolResult(call.result as CallToolResult).catch(() => undefined);
        });
    await bridge.connect(new PostMessageTransport(frame, frame));
    return {
        context: (next) => bridge.setHostContext(next),
        teardown: async (ms) => {
            try {
                await bridge.teardownResource({}, { timeout: ms });
            } catch {
                // No answer in time, or a window that never said it was ready: it closes all the same.
            }
        },
        close: () => void bridge.close().catch(() => undefined),
    };
}
