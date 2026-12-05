// Call notes in the panel (docs/plans/hearing-core-and-apps.md, stage 3): what this computer's gateway says of them,
// read once and kept for every screen, and the stream of their events. As dictation's (voice/dictation.ts): the routes
// answer only a caller on this computer with the settings right, and there are meetings only when the DuoWave app gave
// its ears (`app`): «Настройки» → «Встречи» shows only then.

import { useEffect, useRef, useState } from 'preact/hooks';

import { ApiError, type MeetingEvent, type MeetingsSettings, type MeetingsView, api, meetingEvents } from '../api';
import { tr } from '../i18n';
import { TOP_VIA, VIA } from '../via';
import { followStream } from './dictation';

let view: MeetingsView | null = null;
let reading: Promise<MeetingsView | null> | null = null;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** A station's page through the pass, in a frame, is about the station: meetings are this computer's own. */
const ELSEWHERE = !!VIA && !TOP_VIA;

/** Whether «Настройки» shows «Встречи»: the app here gave its ears, and its gateway lets this caller in. */
export function meetingsShown(): boolean {
    return !ELSEWHERE && !!view?.app;
}

/** What the gateway says now. A refusal (another computer, no settings right, a gateway without call notes) hides the
 * page; a gateway that did not answer keeps what was known. */
export function readMeetings(): Promise<MeetingsView | null> {
    if (ELSEWHERE) return Promise.resolve(null);
    reading ??= api
        .meetings()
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
export function setMeetingsView(next: MeetingsView): void {
    view = next;
    tell();
}

/** What the gateway says of call notes, for a screen: read on the first look, drawn again on each change. */
export function useMeetings(): MeetingsView | null {
    const [now, setNow] = useState(view);
    useEffect(() => {
        const listener = () => setNow(view);
        listeners.add(listener);
        void readMeetings();
        return () => void listeners.delete(listener);
    }, []);
    return now;
}

/** For the list of «Настройки»: draws it again when «Встречи» comes or goes. */
export function useMeetingsShown(): boolean {
    const [shown, setShown] = useState(meetingsShown());
    useEffect(() => {
        const listener = () => setShown(meetingsShown());
        listeners.add(listener);
        if (!view) void readMeetings();
        return () => void listeners.delete(listener);
    }, []);
    return shown;
}

let saving: Promise<unknown> = Promise.resolve();

/** The settings with a change: the gateway takes the whole object and answers with the new view. One change at a time,
 * each on the view the one before answered with. */
export function saveMeetings(change: Partial<MeetingsSettings>): Promise<MeetingsView> {
    const run = saving.then(async () => {
        const base = view?.settings;
        if (!base) throw new ApiError(409, tr.meetings.notHere);
        const next = await api.setMeetings({ ...base, ...change });
        setMeetingsView(next);
        return next;
    });
    saving = run.catch(() => undefined);
    return run;
}

/** Call notes' events for a screen while `on`; `opened` each time the gateway takes the stream. */
export function useMeetingEvents(onEvent: (event: MeetingEvent) => void, on = true, opened?: () => void): void {
    const handler = useRef(onEvent);
    handler.current = onEvent;
    const open = useRef(opened);
    open.current = opened;
    useEffect(() => {
        if (!on) return;
        const stop = new AbortController();
        void followStream(meetingEvents, (event) => handler.current(event), stop.signal, () => open.current?.());
        return () => stop.abort();
    }, [on]);
}
