// Desk widgets «на экране» (crates/duowave-apps/src/screen/floats.rs, desktop/src-tauri/src/floats.rs; the 16.11
// trial, brought back 20.12): a desk widget in its own window of the DuoWave app, no frame, on the system's glass, over
// the windows or on the desktop under them. The list is this computer's: only a panel on this computer, where the
// DuoWave app is, can read it. A browser on another computer and the phone's «Пульт» are told no, and the desk offers no
// «Установить на рабочий стол» there. The panel keeps one copy of the list and reads it again when the gateway says the screen
// changed, when a window comes to the front, and when the app says a widget's window was set anew.

import { useEffect, useState } from 'preact/hooks';

import { api, FloatsView, FloatWidget } from '../api';
import type { WidgetSize } from '../shell/widgets';
import { VIA } from '../via';

let known: FloatsView = { available: false, widgets: [] };
let reading: Promise<void> | null = null;
const listeners = new Set<(view: FloatsView) => void>();

function take(view: FloatsView): void {
    known = view;
    listeners.forEach((listener) => listener(view));
}

function read(): Promise<void> {
    reading ??= api
        .floats()
        .then(take, () => {})
        .finally(() => {
            reading = null;
        });
    return reading;
}

/** The live channel (app.tsx): the screen changed, or the channel opened again. */
export function noteScreenWidgets(name: string): void {
    if ((name === 'screen.changed' || name === 'hello') && listeners.size > 0) void read();
}

/**
 * This computer's widgets on the screen, and whether this panel can put one there. Read again when this window comes to
 * the front (a widget was taken off the screen by its own menu meanwhile) and when the DuoWave app set a widget's
 * window anew (`duowave:float`, desktop/src-tauri/src/floats.rs `stand`).
 */
export function useScreenWidgets(): FloatsView {
    const [now, setNow] = useState(known);
    useEffect(() => {
        listeners.add(setNow);
        void read();
        const again = (): void => void read();
        window.addEventListener('focus', again);
        window.addEventListener('duowave:float', again);
        return () => {
            listeners.delete(setNow);
            window.removeEventListener('focus', again);
            window.removeEventListener('duowave:float', again);
        };
    }, []);
    return now;
}

/**
 * Whether this panel can put a widget on the computer's desktop (the DuoWave app on Mac, Windows or Linux, on this
 * computer's own home), read once and then as it changes: for the offers outside the desk (a widget just made).
 */
export function screenAvailable(): Promise<boolean> {
    return (known.available ? Promise.resolve() : read()).then(() => known.available);
}

/**
 * «Установить на рабочий стол»: the widget opens in its own window, the box of its size on the desk; one already there
 * stays where it is.
 */
export function putOnScreen(widget: string, title: string, size?: WidgetSize): Promise<void> {
    return api.floatPin(widget, title, size).then(take);
}

/** «Убрать с рабочего стола»: the window closes, the widget stays on the desk. */
export function takeOffScreen(id: string): Promise<void> {
    return api.floatUnpin(id).then(take);
}

/** A widget's entry in the computer's list: its key and the home it is read through. */
export function floatOf(view: FloatsView, widget: string): FloatWidget | null {
    return view.widgets.find((entry) => entry.widget === widget && (entry.via ?? null) === VIA) ?? null;
}

type Bridge = { invoke: (command: string, args?: unknown) => Promise<unknown> };

/** The DuoWave app's bridge; a browser has none. */
function bridge(): Bridge | undefined {
    return (window as unknown as { __TAURI_INTERNALS__?: Bridge }).__TAURI_INTERNALS__;
}

/**
 * The window is the box of the widget's size on the desk (docs/plans/desk-widgets.md): its edge cannot stretch it, and
 * it follows when the size changes on the desk. Gives nothing back: the box holds until the next one.
 */
export function fitWindowBox(width: number, height: number): void {
    const app = bridge();
    if (!app) return;
    const across = { Logical: width };
    const down = { Logical: height };
    // The limits first: the new box may be outside the old ones.
    void app
        .invoke('plugin:window|set_size_constraints', { value: { minWidth: across, maxWidth: across, minHeight: down, maxHeight: down } })
        .catch(() => {})
        .then(() => {
            if (Math.abs(width - window.innerWidth) > 1 || Math.abs(height - window.innerHeight) > 1)
                return app.invoke('plugin:window|set_size', { value: { Logical: { width, height } } });
        })
        .catch(() => {});
}

/**
 * The window is dragged by the widget's head: a window with no frame has no title bar, so the app drags it (its only
 * rights on these windows are this and the height, capabilities/floats.json). A browser has no such bridge.
 */
export function dragWindow(event: PointerEvent): void {
    if (event.button !== 0 || (event.target as HTMLElement).closest('button, a, input, [data-no-drag]')) return;
    const app = bridge();
    if (!app) return;
    event.preventDefault();
    void app.invoke('plugin:window|start_dragging', {}).catch(() => {});
}
