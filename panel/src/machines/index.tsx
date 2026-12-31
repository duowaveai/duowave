// Pictures of what a home has beside its speakers: this computer, a server, a strong computer that helps, a phone and
// DuoWave's own things. They come from the same studio as the speakers (stations/photo.tsx): one light, one angle, 3D
// models photographed in Blender. A file is 400 by 240 points, twice the largest place it has, and holds the body only:
// its shadow is drawn here, paler in a light theme, and so is what the panel puts on a display (the QR, the microphone).

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import type { Station, StationLook } from '../api';
import { KComputer, KPhone } from '../kit/icons';
import { useUid } from '../kit/uid';
import { usePanel } from '../shell/context';
import { drawingOf } from '../stations';
import laptop from './pictures/laptop.webp?no-inline';
import imac from './pictures/imac.webp?no-inline';
import pc from './pictures/pc.webp?no-inline';
import server from './pictures/server.webp?no-inline';
import mini from './pictures/mini.webp?no-inline';
import pair from './pictures/pair.webp?no-inline';
import phone from './pictures/phone.webp?no-inline';
import iphone from './pictures/iphone.webp?no-inline';
import android from './pictures/android.webp?no-inline';
import own from './pictures/own.webp?no-inline';
import './machines.css';

/** A file, and in the units of its frame (280 by 168): how wide the body with its shadow is, where it touches the table. */
interface Photo {
    src: string;
    wide: number;
    /** The height of the frame, 168 if not said. */
    high?: number;
    foot: string;
    /** The display of a computer: dark while it sleeps. */
    display?: string;
}

const PHOTOS = {
    /** A laptop with DuoWave open on it. */
    laptop: { src: laptop, wide: 204, display: 'M59.9 27.6L173.2 19.1L180.9 93.1L68.1 106.3Z', foot: 'M90 148L93 150L97 150L100 150L222 133L225 132L189 107L185 106L182 105L179 105L71 119L67 119L65 121Z' },
    /** A Mac that stands on a table. */
    imac: { src: imac, wide: 150, display: 'M86.3 26.7L194.5 19.2L195 88.2L89.3 100Z', foot: 'M130 150L133 151L165 146L156 137L153 136L122 140Z' },
    /** A Mac mini, a mini PC: lower than the others, so air above it. */
    mini: { src: mini, wide: 300, high: 210, foot: 'M65 138L68 140L71 141L75 143L79 144L84 146L90 147L96 148L102 149L108 149L115 149L122 149L129 149L135 149L142 148L199 141L205 140L211 139L216 137L220 136L224 134L227 133L231 129L232 125L230 122L226 118L201 103L198 101L195 100L191 99L187 98L182 97L177 96L172 95L166 94L161 94L155 94L149 94L144 94L138 94L133 95L81 101L76 101L71 102L66 103L61 104L57 106L54 107L50 109L46 112L44 115L45 119Z' },
    /** A computer with its monitor. */
    pc: { src: pc, wide: 220, display: 'M50.8 41.9L181.1 30.6L180.9 109.9L53.3 125.3Z', foot: 'M188 137L191 138L194 138L229 134L195 109L191 109L156 113ZM98 149L101 150L105 150L149 144L152 143L139 132L136 131L133 132L90 137L87 138Z' },
    /** A server of three units. */
    server: { src: server, wide: 212, foot: 'M92 146L95 147L99 147L204 133L207 132L178 111L175 111L172 110L74 122L71 123Z' },
    /** A strong computer: a tower behind, a mini PC in front of it. */
    pair: { src: pair, wide: 146, foot: 'M142 130L145 131L149 131L191 126L194 125L162 102L158 101L155 101L117 106L114 107ZM101 146L103 148L107 149L111 150L114 150L118 150L121 149L147 146L150 145L154 144L156 142L155 139L145 130L141 129L137 128L133 127L130 127L127 127L101 131L98 131L94 133L92 135Z' },
    /** A phone with an empty display: the QR goes there. */
    phone: { src: phone, wide: 100, foot: 'M118 151L122 152L126 151L162 146L165 145L169 144L165 143L120 149L117 150Z' },
    /** A phone of the home, with a talk open on it. */
    iphone: { src: iphone, wide: 100, foot: 'M118 151L122 152L126 151L162 146L165 145L169 144L165 143L120 149L117 150Z' },
    android: { src: android, wide: 100, foot: 'M115 151L119 151L122 151L165 145L169 144L116 149Z' },
    /** DuoWave's own things: a round fob, a watch, earbuds. */
    own: { src: own, wide: 280, foot: 'M46 148L54 154L60 154L66 154L72 154L78 153L84 153L90 153L96 152L102 152L106 146L99 145L93 145L59 146L53 147L47 147ZM162 144L189 144L184 133L181 132L157 133L161 143ZM227 138L230 139L233 139L231 136L228 137ZM243 129L246 130L249 130L247 128L244 128Z' },
} satisfies Record<string, Photo>;

export type Machine = keyof typeof PHOTOS;

const PHONES = new Set<Machine>(['phone', 'iphone', 'android', 'own']);

/** A device in its place on a card; `children` lie over it. The place gives the size, the body fills it. `off`: asleep. */
export function MachineArt({ machine, class: cls, off, children }: { machine: Machine; class: string; off?: boolean; children?: ComponentChildren }) {
    const soft = `mch-${useUid()}`;
    const [state, setState] = useState<'waiting' | 'ready' | 'missing'>('waiting');
    const { src, wide, high = 168, foot, display }: Photo = PHOTOS[machine];
    // The picture did not come (the hub was restarting): an icon in its place, never an empty card.
    if (state === 'missing') {
        const Icon = PHONES.has(machine) ? KPhone : KComputer;
        return <Icon class={cls} />;
    }
    return (
        <svg class={`${cls} machine-art${state === 'waiting' ? ' is-waiting' : ''}`} viewBox={`${140 - wide / 2} ${168 - high} ${wide} ${high}`} aria-hidden="true">
            <filter id={soft} x="-30%" y="-60%" width="160%" height="220%">
                <feGaussianBlur stdDeviation="5" />
            </filter>
            <path d={foot} transform="translate(0 3)" filter={`url(#${soft})`} style={{ opacity: 'var(--station-shadow)' }} />
            <image width="280" height="168" onLoad={() => setState('ready')} onError={() => setState('missing')} href={src} />
            {off && display && <path d={display} class="machine-display" />}
            {children}
        </svg>
    );
}

/** The phone shows a QR, by which it joins the home; `lit`: its card is picked, or it has joined. */
export function PhoneArt({ class: cls, lit }: { class: string; lit?: boolean }) {
    return (
        <MachineArt machine="phone" class={cls}>
            {/* Millimetres from the middle of the display, turned as it is. */}
            <g transform="matrix(0.8004 -0.08311 0.03384 0.8511 141.9 81.9)" class={lit ? 'machine-qr is-lit' : 'machine-qr'}>
                <rect x="-25" y="-31" width="50" height="50" rx="7" class="machine-qr-paper" />
                <path d="M-19.1 -25.1h11.4v11.4h-11.4zM7.7 -25.1h11.4v11.4h-11.4zM-19.1 1.7h11.4v11.4h-11.4z" class="machine-qr-eyes" />
                <path d="M-15.8 -21.8h4.8v4.8h-4.8zM11.0 -21.8h4.8v4.8h-4.8zM-15.8 5.0h4.8v4.8h-4.8zM-1.8 -26.9h3.6v3.6h-3.6zM-1.8 -23.1h3.6v3.6h-3.6zM-1.8 -15.4h3.6v3.6h-3.6zM-20.9 -7.8h3.6v3.6h-3.6zM-13.3 -7.8h3.6v3.6h-3.6zM-5.6 -7.8h3.6v3.6h-3.6zM-1.8 -7.8h3.6v3.6h-3.6zM5.8 -7.8h3.6v3.6h-3.6zM13.5 -7.8h3.6v3.6h-3.6zM17.3 -7.8h3.6v3.6h-3.6zM-1.8 -0.2h3.6v3.6h-3.6zM5.8 -0.2h3.6v3.6h-3.6zM17.3 -0.2h3.6v3.6h-3.6zM2.0 3.7h3.6v3.6h-3.6zM9.7 3.7h3.6v3.6h-3.6zM-1.8 7.5h3.6v3.6h-3.6zM13.5 7.5h3.6v3.6h-3.6zM-1.8 11.3h3.6v3.6h-3.6zM5.8 11.3h3.6v3.6h-3.6zM17.3 11.3h3.6v3.6h-3.6z" />
            </g>
        </MachineArt>
    );
}

/** This computer listens: a microphone on its display. */
export function MicArt({ class: cls }: { class: string }) {
    return (
        <MachineArt machine="laptop" class={cls} off>
            <g transform="matrix(0.4064 -0.03895 0.04489 0.4321 120.5 61.5)" class="machine-mic">
                <circle r="78" class="machine-mic-light" />
                <rect x="-21" y="-64" width="42" height="76" rx="21" class="machine-mic-body" />
                <path d="M-40 -14a40 40 0 0 0 80 0M0 26v24M-20 52h40" />
            </g>
        </MachineArt>
    );
}

/** The speaker the first steps speak of: the hub's own, else the only one of the home. */
export function useOwnSpeaker(): Station | undefined {
    const { stations, health } = usePanel();
    return stations?.find((entry) => entry.device === health?.placement?.device) ?? (stations?.length === 1 ? stations[0] : undefined);
}

/** A speaker among them: this very one where the home knows it, else a Lite 2. `lit`: its light is on. */
export function SpeakerArt({ class: cls, look, model, lit }: { class: string; look?: StationLook | null; model?: string | null; lit?: boolean }) {
    const { Art, color, clock, sticker } = drawingOf(look, model);
    return (
        <span class={`${cls} machine-speaker`} aria-hidden="true">
            <Art skin={color} clock={clock} sticker={sticker} ring="var(--k-accent)" stage="idle" offline={!lit} />
        </span>
    );
}
