// Who answers and how they look, as the home says it (`GET /api/v1/character/look`, docs/plans/character-look.md): all ten
// moods are always there, each with its own pictures or the nearest mood's, so nothing here knows what stands for what.

import type { MoodId } from '@duowave/mascot';

/** A picture of the look: its address never changes what is in it. */
export interface LookFile {
    url: string;
    w?: number;
    h?: number;
    frames?: number;
    /** One whole round. */
    ms?: number;
}

export interface LookMood {
    /** Whose pictures these are; `portrait` — the character has no moods, and this is its picture with a background. */
    from: MoodId | 'portrait';
    color: string | null;
    /** The first frame: for `prefers-reduced-motion` and until the loop is here. */
    still: LookFile | null;
    loop: LookFile | null;
    /** The same loop at 512 pixels, for a place over `BIG` points; none where the hub is on a speaker. */
    big: LookFile | null;
    enter: LookFile | null;
}

export interface CharacterLook {
    rev: string;
    character: { id: string | null; title: string; builtin: boolean };
    /** `deevi` — the built-in one, drawn by the mascot library; else by the files. */
    draw: 'deevi' | 'files';
    color: string | null;
    /** The still sign of a chat's line and of a list, see-through. */
    mark: LookFile | null;
    portrait: LookFile | null;
    glyph: LookFile | null;
    /** The circle round the head on the moods' canvas, in its parts: what a place under `NEAR` points shows. */
    face: { x: number; y: number; size: number } | null;
    stand: { x: number; y: number } | null;
    moods: Record<MoodId, LookMood>;
}

/** A place smaller than this (points) comes closer, to the head: a whole figure with a cup is a speck there. */
export const NEAR = 64;
/** A place bigger than this (points) takes the big loop: the usual one has 256 pixels, 2 to a point on Retina. */
export const BIG = 128;

/** Whether it has moods of its own to draw: DiVi is drawn by his code, a character of one picture by that picture. */
export const hasMoods = (look: CharacterLook): boolean => look.draw === 'files' && look.moods.idle.from !== 'portrait';

/** The mood's pictures; a mood this hub does not know is drawn as `idle`. */
export const moodOf = (look: CharacterLook, mood: MoodId): LookMood => look.moods[mood] ?? look.moods.idle;

/** The file for a place of this many points; `still` — the person asked for no motion. */
export function fileFor(mood: LookMood, size: number, still: boolean): LookFile | null {
    if (still) return mood.still;
    return (size > BIG ? mood.big : null) ?? mood.loop ?? mood.still;
}

/** Where the picture stands in its box, in the box's parts: whole, or closer, so that the circle of the head fills it. */
export function placeFor(look: CharacterLook, size: number): { side: number; left: number; top: number } {
    const near = size < NEAR ? look.face : null;
    if (!near) return { side: 1, left: 0, top: 0 };
    return { side: 1 / near.size, left: 0.5 - near.x / near.size, top: 0.5 - near.y / near.size };
}
