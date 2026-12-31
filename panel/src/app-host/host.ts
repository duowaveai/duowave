// The page's side of a package's window in a program of its own: one function, `mountPackage`, for pages written without
// a framework and without a build. It makes the frame (frame.tsx) without rights, `sandbox="allow-scripts"`, gives it what
// it may know and answers what it asks. Nothing of the program is decided here: the calls, the settings, the questions and
// the ways to other pages are the caller's.
//
//     import { mountPackage } from '/frame/host.js';
//     const window = mountPackage(box, { module: '/media/packages/<id>/panel.js', section: 'feed', title, state, call, … });
//     window.state({ locale: 'de' });

import type { FramePlace, FrameState, FrameTask, FromFrame, ToFrame } from '../frame/protocol';
import { ours } from '../frame/protocol';
import { MINIMAL, activeCss } from '../shell/themes';
import type { Covered, PressedKey } from './messages';

/** What the window is told of the program around it. */
export interface PackageState {
    /** The package's id. */
    app: string;
    /** The language of the program: `en`, `ru`… The window speaks it. */
    locale: string;
    /** Something of the package's own state is another when this number is: the window reads it again. */
    version: number;
    /** The package's settings by its manifest. */
    settings: Record<string, unknown>;
    /** What stands before a path of the package's folder to make an address of it: `/media/v/<key>/`. */
    media: string;
    /** Which of its own places is open. */
    place: FramePlace;
    /** A page of the program lies over the window: its films stop, as in a tab nobody looks at. */
    covered: boolean;
}

type Asked<Type extends FromFrame['type']> = Extract<FromFrame, { type: Type }>;

export interface PackageOptions {
    /** The package's module: `/media/packages/<id>/panel.js`. */
    module: string;
    /** Its styles, when they lie in a file of their own. */
    styles?: string | null;
    /** The section of the package that is opened. Its own `go()` there moves it among its own places. */
    section: string;
    /** What a screen reader calls the window. */
    title: string;
    state: Omit<PackageState, 'version' | 'place' | 'covered'> & Partial<PackageState>;
    /** A function of the package. */
    call: (name: string, input: unknown) => Promise<unknown>;
    /** `saveSettings()` of the SDK. */
    settings: (values: Record<string, unknown>) => Promise<boolean>;
    /** The way to a page that is not the package's own. */
    go: (section: string, tab: string | null, item: string | null) => void;
    share: (request: Asked<'duowave:share'>['request']) => Promise<{ where: string | null; saved?: string | null }>;
    record: (options: Asked<'duowave:record'>['options']) => Promise<{ file: string; seconds: number }>;
    ask: (options: Asked<'duowave:ask'>['options']) => Promise<boolean>;
    openMedia: (items: Asked<'duowave:open-media'>['items'], options: Asked<'duowave:open-media'>['options']) => Promise<{ index: number; at: number | null }>;
    cancelTask: (id: string) => Promise<unknown>;
    /** Escape, an F key or something with Ctrl or Cmd was pressed in the window, and the package left it alone. */
    onKey?: (key: PressedKey) => void;
    /** The package has drawn itself. */
    onShown?: () => void;
    /** The window did not open or fell, and why. */
    onFailed?: (why: string) => void;
}

export interface PackageWindow {
    /** The frame itself, for its place on the page. */
    frame: HTMLIFrameElement;
    /** Something of what the window knows is another. */
    state: (part: Partial<PackageState>) => void;
    /** The long tasks of the package, all of them. */
    tasks: (list: FrameTask[]) => void;
    /** A word for the package's window (`useWord`). */
    word: (value: string) => void;
    /** Gives the keyboard to the window. */
    focus: () => void;
    leave: () => void;
}

/** A window that has said nothing for so long will not open. */
const SILENT_MS = 30_000;

/** What such a program has nothing for: the SDK's promise fails with these words, which no person is to see. */
const NOT_HERE = 'This program has nothing for that.';

const text = (value: unknown): string | null => (value === undefined || value === null || value === '' ? null : String(value));

export function mountPackage(box: Element, options: PackageOptions): PackageWindow {
    const now: PackageState = { version: 0, place: { tab: null, item: null }, covered: false, ...options.state };
    let tasks: FrameTask[] = [];
    let started = false;
    let shown = false;
    let gone = false;

    const dark = matchMedia('(prefers-color-scheme: dark)');
    const frame = document.createElement('iframe');
    frame.setAttribute('sandbox', 'allow-scripts');
    frame.setAttribute('referrerpolicy', 'no-referrer');
    // A press on the program's pages counts for the films in the window, else the first one would be silent.
    frame.setAttribute('allow', 'autoplay');
    frame.title = options.title;
    frame.src = new URL(/* @vite-ignore */ './frame.html', import.meta.url).href;

    const post = (message: ToFrame | Covered): void => {
        if (started && !gone) frame.contentWindow?.postMessage(message, '*');
    };
    const known = (): FrameState => {
        const mode = dark.matches ? 'dark' : 'light';
        return {
            app: now.app,
            version: now.version,
            settings: now.settings,
            locale: now.locale,
            place: now.place,
            permissions: [],
            station: { device: null, name: '', online: false, mode: null, role: 'gateway' },
            live: { connected: true, presence: {} },
            theme: { css: activeCss(MINIMAL, mode), attrs: { theme: mode, themeId: MINIMAL.id, look: 'minimal', shell: 'desk' } },
            draft: false,
            fill: true,
        };
    };
    const tell = (): void => post({ type: 'duowave:state', state: known() });
    const cover = (): void => post({ type: 'duowave:covered', on: now.covered });
    const media = (name: string): string => new URL(now.media + name.split('/').filter(Boolean).map(encodeURIComponent).join('/'), location.href).href;
    const bytes = async (name: string): Promise<Response> => {
        const answer = await fetch(media(name));
        if (!answer.ok) throw new Error(`${name}: ${answer.status}`);
        return answer;
    };
    const fail = (why: string): void => {
        if (gone) return;
        leave();
        options.onFailed?.(why);
    };

    /** What was asked is answered once, by its number: a value or why not. */
    const answer = (seq: number, work: () => unknown): void => {
        Promise.resolve()
            .then(work)
            .then(
                (value) => post({ type: 'duowave:answer', seq, ok: true, value }),
                (error: unknown) => post({ type: 'duowave:answer', seq, ok: false, error: error instanceof Error ? error.message : String(error) }),
            );
    };

    const heard = (message: FromFrame | PressedKey): void => {
        switch (message.type) {
            case 'duowave:ready':
                // It loaded itself again: a second time it is given nothing, as in the panel.
                if (started) return fail('The window opened itself anew.');
                started = true;
                clearTimeout(silent);
                post({ type: 'duowave:init', module: new URL(options.module, location.href).href, styles: options.styles ? new URL(options.styles, location.href).href : null, part: { kind: 'section', id: options.section }, state: known() });
                if (now.covered) cover();
                break;
            case 'duowave:size':
                if (!shown) options.onShown?.();
                shown = true;
                break;
            case 'duowave:failed':
                fail(String(message.message));
                break;
            case 'duowave:key':
                options.onKey?.(message);
                break;
            case 'duowave:call':
                answer(message.seq, () => options.call(String(message.fn), message.input ?? {}));
                break;
            case 'duowave:settings-save':
                answer(message.seq, () => options.settings(message.values));
                break;
            case 'duowave:rights':
                // The program gives the package what it has and asks nobody.
                answer(message.seq, () => ({ asked: [], pending: 0 }));
                break;
            case 'duowave:media':
                answer(message.seq, () => media(String(message.name)));
                break;
            case 'duowave:file':
                answer(message.seq, async () => {
                    if (message.address) throw new Error(NOT_HERE);
                    return (await bytes(String(message.name))).blob();
                });
                break;
            case 'duowave:go': {
                const [tab, item] = [text(message.tab), text(message.item)];
                if (message.section !== options.section) return options.go(String(message.section), tab, item);
                now.place = { tab, item: tab && item };
                tell();
                break;
            }
            case 'duowave:share':
                answer(message.seq, () => options.share(message.request ?? {}));
                break;
            case 'duowave:record':
                answer(message.seq, () => options.record(message.options ?? {}));
                break;
            case 'duowave:ask':
                answer(message.seq, () => options.ask(message.options));
                break;
            case 'duowave:open-media':
                answer(message.seq, () => options.openMedia(message.items ?? [], message.options));
                break;
            case 'duowave:tasks':
                if (message.op === 'retain') post({ type: 'duowave:tasks-state', tasks });
                break;
            case 'duowave:task-cancel':
                answer(message.seq, () => options.cancelTask(String(message.id)));
                break;
            case 'duowave:model-bytes':
            case 'duowave:midi-file':
                answer(message.seq, () => Promise.reject(new Error(NOT_HERE)));
                break;
            // No instrument, no menu to stand in, and nobody asks what the package brings: its section is known.
            case 'duowave:midi':
            case 'duowave:places':
            case 'duowave:shape':
                break;
        }
    };

    // The window is known by its frame, not by what it says of itself.
    const onMessage = (event: MessageEvent): void => {
        if (event.source === frame.contentWindow && ours(event.data)) heard(event.data as FromFrame | PressedKey);
    };
    const silent = window.setTimeout(() => fail('The window does not answer.'), SILENT_MS);
    function leave(): void {
        if (gone) return;
        gone = true;
        clearTimeout(silent);
        window.removeEventListener('message', onMessage);
        dark.removeEventListener('change', tell);
        frame.remove();
    }

    window.addEventListener('message', onMessage);
    dark.addEventListener('change', tell);
    box.append(frame);

    return {
        frame,
        state: (part) => {
            const { covered } = now;
            Object.assign(now, part);
            tell();
            if (now.covered !== covered) cover();
        },
        tasks: (list) => {
            tasks = list;
            post({ type: 'duowave:tasks-state', tasks });
        },
        word: (value) => post({ type: 'duowave:word', word: value }),
        focus: () => frame.focus(),
        leave,
    };
}
