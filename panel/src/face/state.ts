// The character on top (docs/plans/simpler-hub.md, H4): whether her quick settings are open under the pill, and which of
// their windows: a part of the short setup, «Язык», «Что ДиВи можно». The face is the same on every screen. Her former
// panel with its tabs is gone: the works are «Задачи», the rest are the quick settings' links.

import { useEffect, useState } from 'preact/hooks';

import { api, CHARACTER_CHOSEN } from '../api';

/** A part of the character's setup a row of the quick settings opens (screens/persona-quick.tsx); 'all' — the whole. */
export type PersonaOpen = false | 'all' | 'persona' | 'voice' | 'think';

/** The quick settings under DiVi's pill (docs/plans/simpler-hub.md, H4). */
let quick = false;
let persona: PersonaOpen = false;
/** The windows «Язык» and «Что ДиВи можно» of the quick settings. */
let language = false;
let canOpen = false;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

export function toggleQuick(): void {
    quick = !quick;
    tell();
}

export function closeQuick(): void {
    if (!quick) return;
    quick = false;
    tell();
}

/** The short setup of the character (board `PcPersona`): a window over the screen, or one part of it. */
export function openPersona(part: Exclude<PersonaOpen, false> = 'all'): void {
    persona = part;
    quick = false;
    tell();
}

export function closePersona(): void {
    persona = false;
    tell();
}

export function openLanguage(): void {
    language = true;
    quick = false;
    tell();
}

export function closeLanguage(): void {
    language = false;
    tell();
}

export function openCan(): void {
    canOpen = true;
    quick = false;
    tell();
}

export function closeCan(): void {
    canOpen = false;
    tell();
}

export function useFace(): { quick: boolean; persona: PersonaOpen; language: boolean; can: boolean } {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((value) => value + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return { quick, persona, language, can: canOpen };
}

// ─── The name on top ─────────────────────────────────────────

let name: string | null = null;
let avatar: string | null = null;
let asked = 0;
let askedAt = -1;
const nameListeners = new Set<() => void>();

/**
 * Read the name of the character who answers now: after a change of the home (`version`), and for the same version not
 * more than once in 10 s. A new version, or a choice made here (`force`), reads at once: the face, the panel's head and
 * the chat's marks changed only on the next click before (owner's hand check 01.12).
 */
function readName(version = askedAt, force = false): void {
    if (!force && version === askedAt && Date.now() - asked < 10_000) return;
    asked = Date.now();
    askedAt = version;
    void api
        .characters()
        .then((view) => {
            const current = view.characters.find((entry) => entry.id === view.active?.id);
            const next = current?.title?.trim() || null;
            // The character's own picture stands for it on top and in the chat (owner's hand check 01.12); a character
            // without one keeps DiVi's mark.
            const look = current?.avatar ?? null;
            if (next === name && look === avatar) return;
            name = next;
            avatar = look;
            for (const listener of [...nameListeners]) listener();
        })
        .catch(() => undefined);
}

/** The name of the character on top; `fallback` while it is not known (or the home has none chosen). */
export function useFaceName(version: number, fallback: string, on = true): string {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((value) => value + 1);
        nameListeners.add(listener);
        return () => {
            nameListeners.delete(listener);
        };
    }, []);
    useEffect(() => {
        if (on) readName(version);
    }, [version, on]);
    return name ?? fallback;
}

/** The picture of the character who answers now (an address on the gateway); null — DiVi's mark stands for it. */
export function useFaceAvatar(on = true): string | null {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((value) => value + 1);
        nameListeners.add(listener);
        return () => {
            nameListeners.delete(listener);
        };
    }, []);
    useEffect(() => {
        if (on) readName();
    }, [on]);
    return avatar;
}

if (typeof window !== 'undefined') window.addEventListener(CHARACTER_CHOSEN, () => readName(askedAt, true));
