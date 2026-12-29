// The character on top (docs/plans/simpler-hub.md, H4): whether her quick settings are open under the pill, and which of
// their windows: a part of the short setup, «Язык», «Что ДиВи можно». The face is the same on every screen. Her former
// panel with its tabs is gone: the works are «Задачи», the rest are the quick settings' links.

import { useEffect, useState } from 'preact/hooks';

import { api, ApiError, CHARACTER_CHOSEN } from '../api';
import { tr } from '../i18n';
import { onHomeChange } from '../live';
import { type CharacterLook, hasMoods } from './look';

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
let look: CharacterLook | null = null;
let asked = 0;
let askedAt = -1;
/** The last request: an earlier answer that comes later is not the word of the home any more. */
let turn = 0;
const nameListeners = new Set<() => void>();

function show(next: { name: string | null; avatar: string | null; look: CharacterLook | null }): void {
    if (next.name === name && next.avatar === avatar && next.look?.rev === look?.rev) return;
    name = next.name;
    avatar = next.avatar;
    look = next.look;
    for (const listener of [...nameListeners]) listener();
}

/**
 * Read who answers now and how they look: after a change of the home (`version`), and for the same version not more than
 * once in 10 s. A choice made here, the home's word of another look and a channel opened anew read at once (`force`): the
 * face, the panel's head and the chat's marks changed only on the next click before (owner's hand check 01.12).
 */
function readLook(version = askedAt, force = false): void {
    if (!force && version === askedAt && Date.now() - asked < 10_000) return;
    asked = Date.now();
    askedAt = version;
    const mine = ++turn;
    const say = (next: Parameters<typeof show>[0]): void => {
        if (mine === turn) show(next);
    };
    void api
        .characterLook()
        .then((next) => {
            // The built-in one is named in the panel's language; no character chosen — each place has its own word.
            const title = next.character.builtin ? tr.core.assistant : next.character.title.trim();
            say({ name: next.character.id ? title || null : null, avatar: next.portrait?.url ?? null, look: next });
        })
        .catch((error: unknown) => {
            if (!(error instanceof ApiError) || error.status !== 404) return;
            // A hub older than the look (a speaker's, seen through this computer): a name and one picture.
            return api.characters().then((view) => {
                const current = view.characters.find((entry) => entry.id === view.active?.id);
                say({ name: current?.title?.trim() || null, avatar: current?.avatar ?? null, look: null });
            });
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
        if (on) readLook(version);
    }, [version, on]);
    return name ?? fallback;
}

/** Redraws with the character on top; `on` — whether this place may ask the home who it is. */
function useFaceTick(on: boolean): void {
    const [, setTick] = useState(0);
    useEffect(() => {
        const listener = () => setTick((value) => value + 1);
        nameListeners.add(listener);
        return () => {
            nameListeners.delete(listener);
        };
    }, []);
    useEffect(() => {
        if (on) readLook();
    }, [on]);
}

/** The picture of the character who answers now (an address on the gateway); null — DiVi's mark stands for it. */
export function useFaceAvatar(on = true): string | null {
    useFaceTick(on);
    return avatar;
}

/** The set of pictures of the character who answers now, by mood; null — it has none, or DiVi answers. */
export function useFaceLook(on = true): CharacterLook | null {
    useFaceTick(on);
    return look && hasMoods(look) ? look : null;
}

if (typeof window !== 'undefined') {
    window.addEventListener(CHARACTER_CHOSEN, () => readLook(askedAt, true));
    // Another character, here or on a phone, or new pictures of the same one; the channel opened anew — it may have been
    // missed. Nothing is asked before a place on the screen asked first.
    onHomeChange((change) => {
        if (asked && (change === 'character.look' || change === 'hello')) readLook(askedAt, true);
    });
}
