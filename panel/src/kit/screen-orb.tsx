// ScreenWave's round live mark (owner, 22.12): a drop of moving light with the pointer in it. One mark for every place
// that names ScreenWave: the button at the foot of the ☰ list, its row in «Настройки», its card and the voice pill. The
// colour is `--orb`: the mode's blue, or on the pill the colour of the work's state (ui/pill.css, `--screen-edge`).

import type { KIcon } from './icons';
import './areas/screen-orb.css';

export function ScreenOrb({ size = 20, class: cls }: { size?: number; class?: string }) {
    return (
        <span class={`k-orb${size >= 28 ? ' is-big' : ''}${cls ? ` ${cls}` : ''}`} style={{ '--orb-size': `${size}px` }} aria-hidden="true">
            <span class="k-orb-light" />
            <svg viewBox="0 0 24 24">
                <path d="M7.4 5.6l11.2 6.5-4.9 1.3 2.8 5.2-2.3 1.2-2.8-5.2-3.7 3.4z" fill="currentColor" stroke="currentColor" stroke-width="1" stroke-linejoin="round" />
            </svg>
        </span>
    );
}

/** The same mark where the kit takes an icon (a row of the settings): a little bigger than a line icon, in its place. */
export const KScreenOrb: KIcon = ({ size = 18, class: cls }) => <ScreenOrb size={size + 2} class={`is-icon${cls ? ` ${cls}` : ''}`} />;
