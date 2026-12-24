// The installs and updates on their way (docs/plans/app-windows.md, stage 2). A run lives here, not in a window: the
// app's page shows it in its button and may be closed, the card in the catalog says «Ставится, 10 %», the pill of the top
// bar and «Сейчас» say it on any screen, and a press on them opens the page again. Several may go at once: the hub puts
// the packages in one after another by itself. The steps are of plan.ts, the percent of progress.ts.

import { useEffect, useRef, useState } from 'preact/hooks';

import { CatalogEntry, installApi, problemOf } from '../api';
import { busChanged } from '../bus/state';
import { tr } from '../i18n';
import { voiceFits } from '../ui/voice-plan';
import { CharacterChoice, EVERYTHING, Outcome, Prepared, Step, StepPlan, installPlan, updatePlan } from './plan';
import { percentOf } from './progress';
import { settleVoice } from './settling';
import { InstallProgress, setInstallProgress } from './install-state';

export interface Run {
    key: string;
    entry: CatalogEntry;
    /** The home's centre it goes to through this computer; none: this hub. */
    station?: string;
    /** `choose`: a character that stands here becomes the one who answers. */
    what: 'install' | 'choose' | 'update';
    steps: Step[];
    /** 0–100; it never goes back. */
    percent: number;
    state: 'run' | 'failed' | 'done';
    /** The package itself came in, whatever became of the rest. */
    installed: boolean;
}

interface Live {
    run: Run;
    plans: StepPlan[];
    /** Its page was on the screen after it ended: the pill has nothing more to say. */
    seen: boolean;
    waiting: Array<(run: Run) => void>;
}

const runs = new Map<string, Live>();
const listeners = new Set<() => void>();
/** How many pages of a run stand on the screen now, and how many cards tell of it. */
const pages = new Map<string, number>();
const cards = new Map<string, number>();
let ticking: number | undefined;

/** How often the percent is counted anew while something goes. */
const TICK_MS = 250;
/** A run that ended under the eyes of a card is let go after this: by then the catalog says «Установлено» itself. */
const LET_GO_MS = 6000;

export const runKey = (id: string, station?: string): string => `${station ?? ''}/${id}`;

function tell(): void {
    setInstallProgress(front());
    for (const listener of [...listeners]) listener();
}

function patch(key: string, change: Partial<Run>): void {
    const live = runs.get(key);
    if (!live) return;
    live.run = { ...live.run, ...change };
    live.run.percent = percentOf(live.run.steps, Date.now(), live.run.percent);
    tell();
}

function tick(): void {
    let moved = false;
    for (const live of runs.values()) {
        if (live.run.state !== 'run') continue;
        const percent = percentOf(live.run.steps, Date.now(), live.run.percent);
        if (percent === live.run.percent) continue;
        live.run = { ...live.run, percent };
        moved = true;
    }
    if (moved) tell();
    if (![...runs.values()].some((live) => live.run.state === 'run')) {
        window.clearInterval(ticking);
        ticking = undefined;
    }
}

/**
 * An app just installed or switched on starts and in its first seconds reaches for what it asked. Where the «yes» did
 * not go with the install (not an admin at home, the speaker's window through a computer), the hub asks, and the sheet
 * learns of it by the live channel; the channel may not bring it there, so the sheet reads the questions again itself.
 */
export function soonAsked(): void {
    for (const after of [2000, 5000, 10_000]) window.setTimeout(busChanged, after);
}

/**
 * Runs the steps in order, those that are not done yet. A failure stops them there; of a character's word or voice, only
 * its own part: the voice comes though the word did not, and the other way round.
 */
async function go(key: string): Promise<void> {
    const live = runs.get(key);
    if (!live) return;
    const { entry, station } = live.run;
    const left = new Set(live.run.steps.filter((step) => step.state === 'wait' || step.state === 'fail').map((step) => step.key));
    const broken = new Set<Step['part']>();
    const set = (step: string, change: Partial<Step>): void =>
        patch(key, { steps: (runs.get(key)?.run.steps ?? []).map((one) => (one.key === step ? { ...one, ...change } : one)) });
    for (const step of live.plans) {
        if (!left.has(step.key) || (step.part && broken.has(step.part))) continue;
        set(step.key, { state: 'run', note: undefined, percent: undefined, since: Date.now() });
        let outcome: Outcome;
        try {
            outcome = await step.run((note, percent) => set(step.key, { note, percent }));
        } catch (e) {
            outcome = { state: 'fail', note: e instanceof Error && !('status' in e) ? e.message : problemOf(e) };
        }
        set(step.key, outcome);
        if (step.key === `pkg:${entry.id}` && outcome.state === 'done') {
            patch(key, { installed: true });
            soonAsked();
        }
        // The voice is left to catch up by itself: the pill says so until it speaks, long after this run ended.
        if (step.part === 'voice' && outcome.state === 'later' && !outcome.told) settleVoice(entry, station);
        if (outcome.state !== 'fail') continue;
        if (step.part !== 'word' && step.part !== 'voice') return end(key, 'failed');
        broken.add(step.part);
    }
    end(key, broken.size > 0 ? 'failed' : 'done');
}

function end(key: string, state: 'failed' | 'done'): void {
    const live = runs.get(key);
    if (!live) return;
    live.seen = !!pages.get(key);
    patch(key, { state });
    for (const done of live.waiting.splice(0)) done(live.run);
    // A card says «Открыть» itself by then; an updated app says it by its version, and its row in the list is gone.
    if (state === 'done' && !pages.get(key) && (cards.get(key) || live.run.what === 'update'))
        window.setTimeout(() => {
            if (runs.get(key) === live && live.run.state === 'done' && !pages.get(key)) forgetRun(key);
        }, LET_GO_MS);
}

function start(run: Omit<Run, 'key' | 'steps' | 'percent' | 'state' | 'installed'>, plans: StepPlan[]): string {
    const key = runKey(run.entry.id, run.station);
    const going = runs.get(key);
    if (going?.run.state === 'run') return key;
    const steps = plans.map(({ key, title, seconds, part }): Step => ({ key, title, seconds, part, state: 'wait' }));
    runs.set(key, { run: { ...run, key, steps, percent: 0, state: 'run', installed: false }, plans, seen: false, waiting: [] });
    ticking ??= window.setInterval(tick, TICK_MS);
    tell();
    void go(key);
    return key;
}

/**
 * Puts a package in, with what comes with it. One already on its way goes on as it goes. A character that stands here
 * is chosen by the same steps (`what: 'choose'`): what is there already takes no time, its voice and its word come too.
 */
export function startInstall({
    prepared,
    what = 'install',
    station,
    choice = EVERYTHING,
    engine,
    onChanged,
}: {
    prepared: Prepared;
    what?: 'install' | 'choose';
    station?: string;
    choice?: CharacterChoice;
    engine?: string | null;
    onChanged?: () => void;
}): string {
    const { entry, voice } = prepared;
    // The voice comes to the home's computer (gigabytes): the pill tells of it until it speaks, after this run and after
    // a reload of the page too.
    if (entry.kind === 'character' && choice.voice && voice?.turbo && voiceFits(voice) && !voice.plan?.voiceOn) settleVoice(entry, station);
    return start({ entry, station, what }, installPlan({ prepared, station, choice, engine, onChanged }));
}

export function startUpdate(input: { entry: CatalogEntry; station?: string; on: boolean; rights?: boolean; onChanged?: () => void }): string {
    return start({ entry: input.entry, station: input.station, what: 'update' }, updatePlan(input));
}

/** «Попробовать ещё раз»: what failed, and what waited for it. */
export function retryRun(key: string): void {
    const live = runs.get(key);
    if (live?.run.state !== 'failed') return;
    live.seen = false;
    patch(key, { state: 'run' });
    ticking ??= window.setInterval(tick, TICK_MS);
    void go(key);
}

export function forgetRun(key: string): void {
    if (runs.delete(key)) tell();
}

export const runOf = (key: string): Run | null => runs.get(key)?.run ?? null;

/** Why it stopped, in the words of the step that failed. */
export const failNote = (run: Run | null): string | undefined => run?.steps.find((step) => step.state === 'fail')?.note;

/**
 * What a closed page leaves of a run that has ended: why an install did not come in. Whatever stands here says itself
 * how it is, and an old end would hide that.
 */
const keepsWhy = (run: Run): boolean => run.state === 'failed' && run.what === 'install' && !run.installed;

/** What stopped: the whole, or only the word or the voice of a character that answers already. */
export function failTitle(run: Run | null): string {
    const t = tr.appPage;
    const part = run?.steps.find((step) => step.state === 'fail')?.part;
    if (part === 'voice') return t.voiceFailed;
    if (part === 'word') return t.wordFailed;
    if (run?.what === 'update') return t.notUpdated;
    if (run?.what === 'choose') return t.notChosen;
    return run?.installed ? t.notStarted : t.notInstalled;
}

/** The run as it ended; null: there is none. */
export function whenEnded(key: string): Promise<Run | null> {
    const live = runs.get(key);
    if (!live || live.run.state !== 'run') return Promise.resolve(live?.run ?? null);
    return new Promise((done) => live.waiting.push(done));
}

/** How a run stands for those who tell of it in one line: the pill, «Сейчас», the first steps. */
function progressOf({ run }: Live): InstallProgress {
    const { entry, steps, station } = run;
    return {
        key: run.key,
        title: entry.title,
        percent: run.percent,
        done: steps.filter((step) => step.state !== 'wait' && step.state !== 'run').length,
        finished: run.state === 'done',
        failed: run.state === 'failed' ? failTitle(run) : null,
        hidden: !pages.get(run.key),
        kind: entry.kind,
        id: entry.id,
        image: entry.preview?.image ? installApi(station).mediaPath(entry.preview.image) : null,
    };
}

/** Every run that still has something to say, the ones that go first. */
export function runsNow(): InstallProgress[] {
    const order = { run: 0, failed: 1, done: 2 };
    return [...runs.values()]
        .filter((live) => live.run.state === 'run' || !live.seen || !!pages.get(live.run.key))
        .sort((a, b) => order[a.run.state] - order[b.run.state])
        .map(progressOf);
}

/** The one the pill tells of: what goes now, then what did not work out, then what is ready. */
const front = (): InstallProgress | null => runsNow()[0] ?? null;

const count = (all: Map<string, number>, key: string, by: number): void => {
    const next = (all.get(key) ?? 0) + by;
    if (next > 0) all.set(key, next);
    else all.delete(key);
};

/** Draws again only when what is read here changed: a list of sixty cards does not follow the percent of one. */
function useRuns<T>(read: () => T): T {
    const now = read();
    const last = useRef({ now, read });
    last.current = { now, read };
    const [, again] = useState(0);
    useEffect(() => {
        const listener = () => {
            if (last.current.read() !== last.current.now) again((n) => n + 1);
        };
        listeners.add(listener);
        listener();
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return now;
}

/** The run of a package for its page: while the page stands, the pill keeps quiet, and an end seen here is let go. */
export function usePageRun(id: string, station?: string): Run | null {
    const key = runKey(id, station);
    useEffect(() => {
        count(pages, key, 1);
        const live = runs.get(key);
        if (live && live.run.state !== 'run') live.seen = true;
        tell();
        return () => {
            count(pages, key, -1);
            const left = runs.get(key)?.run;
            if (left && left.state !== 'run' && !keepsWhy(left)) runs.delete(key);
            tell();
        };
    }, [key]);
    return useRuns(() => runs.get(key)?.run ?? null);
}

/** What is on its way to this hub: «Мои» follows which ones, not how far each is. */
export function useGoing(): Run[] {
    const keys = useRuns(() =>
        [...runs.values()]
            .filter(({ run }) => run.state === 'run' && !run.station)
            .map(({ run }) => run.key)
            .join('\n'),
    );
    return keys.split('\n').flatMap((key) => runs.get(key)?.run ?? []);
}

/** The run of a package for its card in a list. */
export function useCardRun(id: string, station?: string): Run | null {
    const key = runKey(id, station);
    useEffect(() => {
        count(cards, key, 1);
        return () => count(cards, key, -1);
    }, [key]);
    return useRuns(() => runs.get(key)?.run ?? null);
}
