// What the frame of a program of its own (frame.tsx) and the page around it (host.ts) say to each other besides the
// panel's own bridge (../frame/protocol.ts): whether a page of the program covers the window, and the keys that are the
// program's and not the package's.

/** The page → the window: a page of the program lies over it, or no longer does. */
export interface Covered {
    type: 'duowave:covered';
    on: boolean;
}

/** The window → the page: a key the package left alone. Only Escape, the F keys and what is pressed with Ctrl or Cmd. */
export interface PressedKey {
    type: 'duowave:key';
    key: string;
    code: string;
    ctrl: boolean;
    meta: boolean;
    alt: boolean;
    shift: boolean;
}
