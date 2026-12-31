// An id no other element of the page has: what a caption, a heading or a button names by `for`, `aria-labelledby`, `form`.
// Preact's own `useId` counts anew inside a window (a portal) once the window is drawn again, and its ids met those of the
// screen under it: a caption then named a field of another screen.

import { useState } from 'preact/hooks';

let last = 0;

export const useUid = (): string => useState(() => `k${++last}`)[0];
