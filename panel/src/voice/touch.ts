// «Управление экраном» in the panel (docs/plans/touch.md): what this computer's gateway says of it, read once and kept for every
// screen. The routes answer only a caller on this computer with the settings right. «Управление экраном» is a Mac's with the
// DuoWave app (`app`): «Настройки» shows its page there, and the page has its own switch.

import { useEffect, useState } from 'preact/hooks';

import { ApiError, type TouchView, api } from '../api';
import { TOP_VIA, VIA } from '../via';

let view: TouchView | null = null;
let reading: Promise<TouchView | null> | null = null;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** For the first 1.5 s of a session its «Хватит» does nothing: it stands where the button that began it stood, and the
 * second click of a double click would end what the first began (docs/plans/continuous-talk.md, А1). */
export const ENOUGH_AFTER_MS = 1500;

/** A station's page through the pass, in a frame, is about the station: «Управление экраном» is this computer's own. */
const ELSEWHERE = !!VIA && !TOP_VIA;

/** Whether this computer can have «Управление экраном» at all: a Mac whose DuoWave app gave its hands. */
export function touchHere(): boolean {
    return !ELSEWHERE && !!view?.app && view.os === 'mac';
}

/** Whether «Настройки» shows «Управление экраном»: here, on or off; its page has the switch. */
export function touchShown(): boolean {
    return touchHere();
}

/** Whether a command could act now (on, the model downloaded, the permissions given): the pill's «Экран» shows then. */
export function touchReady(): boolean {
    return touchHere() && !!view?.ready;
}

/** What the gateway says now. A refusal (another computer, no settings right, a gateway without «Управление экраном») hides the
 * page; a gateway that did not answer keeps what was known. */
export function readTouch(): Promise<TouchView | null> {
    if (ELSEWHERE) return Promise.resolve(null);
    reading ??= api
        .touch()
        .then(
            (next) => (view = next),
            (error) => {
                if (error instanceof ApiError && error.status >= 400 && error.status < 500) view = null;
                return view;
            },
        )
        .finally(() => {
            reading = null;
            tell();
        });
    return reading;
}

/** A view a change answered with. */
export function setTouchView(next: TouchView): void {
    view = next;
    tell();
}

/** What the gateway says of «Управление экраном», for a screen: read on the first look, drawn again on each change. */
export function useTouch(): TouchView | null {
    const [now, setNow] = useState(view);
    useEffect(() => {
        const listener = () => setNow(view);
        listeners.add(listener);
        void readTouch();
        return () => void listeners.delete(listener);
    }, []);
    return now;
}

/** For the list of «Настройки»: draws it again when «Управление экраном» comes or goes. */
export function useTouchShown(): boolean {
    const [shown, setShown] = useState(touchShown());
    useEffect(() => {
        const listener = () => setShown(touchShown());
        listeners.add(listener);
        if (!view) void readTouch();
        return () => void listeners.delete(listener);
    }, []);
    return shown;
}
