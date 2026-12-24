// Where an app is on its way (docs/plans/app-windows.md, «The model»): one word that decides what the page's main button
// says and what stands beside it. Pure: tested by stage.test.ts.

/** What the page knows of the app now. */
export interface Now {
    /** Its install or update, as runs.ts has it. */
    run?: 'run' | 'failed' | 'done' | null;
    installed: boolean;
    /** It cannot be put in here: not for this home, or no signature. */
    blocked?: boolean;
    /** It stands and does not start. */
    broken?: boolean;
    /** It stands and waits for something of the person's: a key, a link, a program. */
    waits?: boolean;
    /** It stands and is switched off. */
    off?: boolean;
    /** The catalog has a newer version. */
    update?: boolean;
}

export type Stage =
    /** Not here: it can be put in, or it cannot. */
    | 'before'
    | 'blocked'
    /** On its way: it goes, it stopped, it has just ended. */
    | 'run'
    | 'failed'
    | 'done'
    /** Here: what is most in the way first. */
    | 'broken'
    | 'waits'
    | 'off'
    | 'update'
    | 'have';

export function stageOf(now: Now): Stage {
    if (now.run) return now.run;
    if (!now.installed) return now.blocked ? 'blocked' : 'before';
    if (now.broken) return 'broken';
    if (now.waits) return 'waits';
    if (now.off) return 'off';
    if (now.update) return 'update';
    return 'have';
}

/**
 * The settings an app cannot work without now, by their keys: not filled in yet, or filled in and refused by the service.
 * The hub names the first ones by their titles (`waits`), in the same words as the fields' own.
 */
export const waitsFor = (view: { waits?: string[]; settings?: { key: string; title: string; refused?: unknown }[] } | null | undefined): string[] =>
    (view?.settings ?? []).filter((field) => !!field.refused || !!view?.waits?.includes(field.title)).map((field) => field.key);

/** The stages of a thing that is not here or has just come: the page tells what it is, not how to keep it. */
export const isFirst = (stage: Stage, what?: 'install' | 'choose' | 'update' | null): boolean =>
    stage === 'before' || stage === 'blocked' || (what === 'install' && (stage === 'run' || stage === 'failed' || stage === 'done'));
