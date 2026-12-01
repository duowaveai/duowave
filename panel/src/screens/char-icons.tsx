// Icons the pages «Персонаж» and «Память» need and the kit has not (docs/plans/one-interface.md, stage 6): drawn like
// the kit's own (kit/icons.tsx): 24 × 24, stroke 1.75, round ends. If another page needs one, it moves into the kit.

import type { ComponentChildren } from 'preact';

import type { KIcon, KIconProps } from '../kit/icons';

const make =
    (children: ComponentChildren): KIcon =>
    ({ size = 18, class: cls }: KIconProps) => (
        <svg
            aria-hidden="true"
            class={cls}
            width={size}
            height={size}
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.75"
            stroke-linecap="round"
            stroke-linejoin="round"
        >
            {children}
        </svg>
    );

/** The home: a house (board `SetAgent`, «Заходить в домашнюю сеть»). */
export const KHome = make(<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1v-8z" />);
/** The night of the memory: a moon. */
export const KMoon = make(<path d="M19.5 14.5A7.5 7.5 0 0 1 9.5 4.5a7.5 7.5 0 1 0 10 10z" />);
/** Undo one change. */
export const KUndo = make(
    <>
        <path d="M9 14L4 9l5-5" />
        <path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" />
    </>,
);
/** A pet: a paw. */
export const KPaw = make(
    <>
        <circle cx="6.5" cy="10.5" r="1.6" />
        <circle cx="10" cy="6.5" r="1.6" />
        <circle cx="14" cy="6.5" r="1.6" />
        <circle cx="17.5" cy="10.5" r="1.6" />
        <path d="M12 12c-2.6 0-4.8 2.6-4.8 5 0 1.5 1.1 2.5 2.5 2.5.9 0 1.4-.5 2.3-.5s1.4.5 2.3.5c1.4 0 2.5-1 2.5-2.5 0-2.4-2.2-5-4.8-5z" />
    </>,
);
/** A room: a door. */
export const KDoor = make(<path d="M6 20V5a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v15M4 20h16M14.5 12h.01" />);
/** A thing: a box (board `SetVoice`, a hearing model). */
export const KBox = make(
    <>
        <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z" />
        <path d="M4 7.5l8 4.5 8-4.5M12 12v9" />
    </>,
);
