// «Управление экраном» in the panel (docs/plans/touch.md): what this computer's gateway says of it, read once and kept for every
// screen. The routes answer only a caller on this computer with the settings right. «Управление экраном» is a computer's with
// the DuoWave app (`app`): «Настройки» shows its page there, and the page has its own switch, or says what the computer
// lacks (docs/plans/touch-windows-linux.md).

import { useEffect, useState } from 'preact/hooks';

import { ApiError, type TouchView, api } from '../api';
import { TOP_VIA, VIA } from '../via';

let view: TouchView | null = null;
let reading: Promise<TouchView | null> | null = null;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** Its name, the same in every language (the owner, 21.12): the row of «Настройки», the page's title, the site and the
 * videos say ScreenWave; the page tells in plain words what it is, and the call words of the talk packs take it too. */
export const SCREEN_NAME = 'ScreenWave';

/** For the first 1.5 s of a session its «Хватит» does nothing: it stands where the button that began it stood, and the
 * second click of a double click would end what the first began (docs/plans/continuous-talk.md, А1). */
export const ENOUGH_AFTER_MS = 1500;

/** A station's page through the pass, in a frame, is about the station: «Управление экраном» is this computer's own. */
const ELSEWHERE = !!VIA && !TOP_VIA;

/** Whether the DuoWave app gave this computer its hands. */
export function touchHere(): boolean {
    return !ELSEWHERE && !!view?.app;
}

/** Whether «Настройки» shows «Управление экраном»: here, on or off; its page has the switch. A computer that cannot run
 * the model has the page too: a person finds out there what it lacks. */
export function touchShown(): boolean {
    return touchHere();
}

/** Whether it is turned on: only then its page has more than the switch. */
export function touchOn(): boolean {
    return touchHere() && !!view?.settings.on;
}

/** Whether it is offered outside its page: on the island, over the list of talks, at the end of «Первые шаги». Not on a
 * computer that cannot run the model. */
export function touchOffered(): boolean {
    return touchHere() && view?.machine.fit !== 'no';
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

/** An answer about the view, drawn again when it changes. */
function useAnswer(question: () => boolean): boolean {
    const [answer, setAnswer] = useState(question());
    useEffect(() => {
        const listener = () => setAnswer(question());
        listeners.add(listener);
        if (!view) void readTouch();
        return () => void listeners.delete(listener);
    }, []);
    return answer;
}

/** For the list of «Настройки»: draws it again when «Управление экраном» comes or goes. */
export const useTouchShown = (): boolean => useAnswer(touchShown);

/** For a button that offers it. */
export const useTouchOffered = (): boolean => useAnswer(touchOffered);

/** The window of ScreenWave's first steps (screens/touch-setup.tsx) was asked for: by the island while it is not ready
 * (`settings:touch-setup`, chat/state.ts), by the page's card, by the offer at the end of «Первые шаги». The page opens
 * it once and forgets the ask. */
let setupAskedAt = 0;
/** An ask kept for the page that is not open yet: it opens within this time, else the ask is old and forgotten. */
const SETUP_ASK_KEPT_MS = 10_000;
const setupListeners = new Set<() => void>();

export function askTouchSetup(): void {
    // The page is open: it opens the window now. Else the page that opens next takes the ask.
    if (setupListeners.size > 0) {
        setupAskedAt = 0;
        for (const listener of [...setupListeners]) listener();
        return;
    }
    setupAskedAt = Date.now();
}

/** The page hears asks for the window while it is open; an ask made just before it opened is taken at once. Returns
 * the unsubscribe. */
export function onTouchSetup(listener: () => void): () => void {
    const asked = setupAskedAt > 0 && Date.now() - setupAskedAt < SETUP_ASK_KEPT_MS;
    setupAskedAt = 0;
    setupListeners.add(listener);
    if (asked) listener();
    return () => void setupListeners.delete(listener);
}

/** The steps the window shows that are not done yet: the try is the window's own, never counted here. */
export function touchStepsLeft(view: TouchView): number {
    return (view.setup ?? []).filter((step) => step.id !== 'try' && !step.done).length;
}
