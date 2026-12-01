// The character on top and its panel (docs/plans/one-interface.md, stages 2 and 4): whether the panel is open, which
// tab, whether the short setup of the character is open, and which tab a work's full page came from. The face is the
// same on every screen; its panel opens next to the chat and the projects, and floats over the other places.

import { useEffect, useState } from 'preact/hooks';

import { api, CHARACTER_CHOSEN } from '../api';

export type FaceTab = 'works' | 'can' | 'history' | 'persona';

let open = false;
let tab: FaceTab = 'works';
let persona = false;
const listeners = new Set<() => void>();

function tell(): void {
    for (const listener of [...listeners]) listener();
}

/** Open the character's panel, on a tab if named. */
export function openFace(next?: FaceTab): void {
    open = true;
    if (next) tab = next;
    tell();
}

export function closeFace(): void {
    if (!open) return;
    open = false;
    tell();
}

export function toggleFace(): void {
    open = !open;
    tell();
}

export function setFaceTab(next: FaceTab): void {
    tab = next;
    tell();
}

/** The short setup of the character (board `PcPersona`): a window over the screen. */
export function openPersona(): void {
    persona = true;
    tell();
}

export function closePersona(): void {
    persona = false;
    tell();
}

/** The panel's tab a work's page was opened from: its «‹ Работы» comes back to it. */
let workFrom: FaceTab | null = null;

/** A work's full page opens from the panel: the panel closes (the page takes the screen) and remembers its tab. */
export function leaveForWork(): void {
    workFrom = tab;
    open = false;
    tell();
}

/** The tab the open work's page came from, once; null — the page was opened by a link. */
export function takeWorkFrom(): FaceTab | null {
    const from = workFrom;
    workFrom = null;
    return from;
}

export function useFace(): { open: boolean; tab: FaceTab; persona: boolean } {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((value) => value + 1);
        listeners.add(listener);
        return () => {
            listeners.delete(listener);
        };
    }, []);
    return { open, tab, persona };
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
