// Ready manners of the character (docs/plans/one-interface.md, «What the design shows and the code does not have»):
// each chip is a set of the built-in character's three regulators, «Ирония», «Теплота» and «Подробность»
// (crates/duowave-brain/src/dialog/system_prompt.rs: ids irony, warmth, detail, three steps each, the middle one by
// default). The sets are kept in the panel, so the page «Персонаж» and the short setup of the character (board
// `PcPersona`) show the same five chips. The regulators stand right under the chips (screens/characters.tsx,
// `MannerBlock`). A character whose regulators are other ones has no chips, only its regulators.

import type { CharacterTone } from '../api';
import { tr } from '../i18n';

export type MannerId = 'usual' | 'shorter' | 'longer' | 'jokes' | 'stricter';

/** The three regulators the chips move. */
export const MANNER_TONES = ['irony', 'warmth', 'detail'] as const;
export type MannerTone = (typeof MANNER_TONES)[number];

/** The chips in the order of the board: «Обычный · Короче · Подробнее · С шутками · Строже». */
export const MANNERS: ReadonlyArray<{ id: MannerId; tones: Readonly<Record<MannerTone, number>> }> = [
    { id: 'usual', tones: { irony: 1, warmth: 1, detail: 1 } },
    { id: 'shorter', tones: { irony: 1, warmth: 1, detail: 0 } },
    { id: 'longer', tones: { irony: 1, warmth: 1, detail: 2 } },
    { id: 'jokes', tones: { irony: 2, warmth: 1, detail: 1 } },
    { id: 'stricter', tones: { irony: 0, warmth: 0, detail: 1 } },
];

/** The chip's word, read at render time. */
export function mannerTitle(id: MannerId): string {
    return tr.setChar.manners[id];
}

/** The character has the three regulators of three steps each: the chips apply to it. */
export function hasManners(tones: CharacterTone[]): boolean {
    return MANNER_TONES.every((id) => tones.find((tone) => tone.id === id)?.options.length === 3);
}

/** Every regulator's step: the one chosen, else the one by default. */
export function positionsOf(tones: CharacterTone[], chosen?: Record<string, number> | null): Record<string, number> {
    return Object.fromEntries(tones.map((tone) => [tone.id, chosen?.[tone.id] ?? tone.default]));
}

/** The chip these steps make, or null when the regulators were set by hand to something else. */
export function mannerOf(positions: Record<string, number>): MannerId | null {
    return MANNERS.find((manner) => MANNER_TONES.every((id) => positions[id] === manner.tones[id]))?.id ?? null;
}

/** The steps after a chip: its three regulators, the character's other regulators as they were. */
export function withManner(positions: Record<string, number>, id: MannerId): Record<string, number> {
    const manner = MANNERS.find((entry) => entry.id === id);
    return manner ? { ...positions, ...manner.tones } : positions;
}
