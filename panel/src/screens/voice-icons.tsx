// Icons of «Голос и слух» the kit has no part for, drawn as on the board `SetVoice`: 24 × 24, stroke 1.75, round ends.

import type { ComponentChildren } from 'preact';

import type { KIcon, KIconProps } from '../kit/icons';

const draw =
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

/** «Клавиша разговора». */
export const KKeyboard = draw(
    <>
        <rect x="3" y="6" width="18" height="12" rx="2.5" />
        <path d="M7 10h.5M11 10h.5M15 10h.5M8 14h8" />
    </>,
);

/** A model of hearing or voice: GigaAM, Whisper, Parakeet. */
export const KPackage = draw(
    <>
        <path d="M12 3l8 4.5v9L12 21l-8-4.5v-9L12 3z" />
        <path d="M4 7.5l8 4.5 8-4.5M12 12v9" />
    </>,
);

/** «Где озвучивать»: a speaker with its sound. */
export const KSound = draw(<path d="M4 10v4h4l5 4V6L8 10H4zM16.5 9a4 4 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11" />);
