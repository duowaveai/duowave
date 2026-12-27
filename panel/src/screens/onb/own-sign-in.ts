// Whether the first steps show DuoWave's own sign-in (docs/plans/onboarding-simple.md, the owner's word of 26.12). The
// sign-in itself stays as it is; one flag shows it on the first screen, in its «Расширенные настройки», in the window of
// the key, on «Кто отвечает на колонке» and where a person goes on without a sign-in. Shown for everybody is one line:
// OWN_SIGN_IN_SHOWN = true.

import { useEffect, useState } from 'preact/hooks';

import { onPanelMemory, recalled, remember } from '../../shell/memory';

export const OWN_SIGN_IN_SHOWN: boolean = false;

/** Presses in a row on DiVi's face that show it for this person, and how long between them. */
export const SIGN_IN_TAPS = 8;
const TAP_GAP_MS = 1500;
const KEY = 'ownSignIn';

let taps = 0;
let lastTap = 0;

export function ownSignInShown(): boolean {
    return OWN_SIGN_IN_SHOWN || recalled<boolean>(KEY) === true;
}

/** One press on the face: the eighth in a row shows the sign-in and is remembered. */
export function tapOwnSignIn(now = Date.now()): boolean {
    if (ownSignInShown()) return true;
    taps = now - lastTap <= TAP_GAP_MS ? taps + 1 : 1;
    lastTap = now;
    if (taps < SIGN_IN_TAPS) return false;
    taps = 0;
    remember(KEY, true);
    return true;
}

/** Whether our sign-in shows; drawn again when the presses opened it. `works`: DuoWave already answers in this home. */
export function useOwnSignIn(works = false): boolean {
    const [, rerender] = useState(0);
    useEffect(() => onPanelMemory(() => rerender((n) => n + 1)), []);
    return works || ownSignInShown();
}
