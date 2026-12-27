// What a kind of content is given to show its marks and to take a new place (docs/plans/file-marks.md, section 11). The
// thing itself is drawn by whoever has it (results/view.tsx); the kinds lie over it and know nothing of each other.

import type { Draft, MarkPlace, Shown, TimePlace } from '../model';

/** The second a film or a sound is at: the line names it, and the first letter typed stops there. */
export interface Seconds {
    at: number;
    hear: Set<() => void>;
    /** Stops where it is, as a place with its small picture. None: nothing plays here. */
    stop?: () => { place: TimePlace; shot?: Promise<Blob | null> };
}

export const newSeconds = (): Seconds => ({ at: 0, hear: new Set() });

export interface Layer {
    /** «Отметить» is on: a press shows a place. */
    on: boolean;
    shown: Shown[];
    /** The one that is looked at. */
    now: string | null;
    /** Each look at one is a new wish to see it, also of the same one. */
    looked: number;
    /** The place shown and not in the list yet. */
    ghost?: MarkPlace;
    /** A place was shown; `shot`: its small picture. */
    pick: (place: MarkPlace, shot?: Promise<Blob | null>) => void;
    /** A number was pressed. */
    press: (key: string) => void;
    /** Those of this version whose small picture is not made yet, and the way to give one. */
    bare: (has: (place: MarkPlace) => boolean) => Draft[];
    give: (key: string, shot: Blob) => void;
    seconds: Seconds;
}

/** Whether anything of the marks is on the thing: without it the thing is drawn as it always was. */
export const isMarked = (layer: Layer | undefined): layer is Layer => !!layer && (layer.on || layer.shown.length > 0 || !!layer.ghost);

/** The number of the place that is not in the list yet has none; it is drawn as the one looked at. */
export const GHOST = 'ghost';

/** What stands there with the place being shown, last. */
export const allOf = (layer: Layer): Shown[] => (layer.ghost ? [...layer.shown, { key: GHOST, n: 0, place: layer.ghost, words: '' }] : layer.shown);

export const isNow = (layer: Layer, key: string): boolean => key === GHOST || (key === layer.now && !layer.ghost);
