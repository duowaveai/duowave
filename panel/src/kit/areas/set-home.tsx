// Parts of stage 8 (docs/plans/one-interface.md: «Устройства» and the rest of the settings) that the kit has no part
// for. They are laid out with the kit's own classes and the area stylesheet `set-home.css` (prefix `k-set-home-`), and
// are named in the stage's report, so the kit can take them over: a row one picks from a few, a row whose control goes
// under its title on a narrow place, several lines under a row's title.

import type { ComponentChildren } from 'preact';

import type { Station } from '../../api';
import { MachineArt, PhoneArt, SpeakerArt } from '../../machines';
import { KCheck, type KIconProps } from '../icons';
import './set-home.css';

// ─── Icons of the boards `SetDevices`, `SetDevice`, `SetAdd` that the kit has not got ───

const draw =
    (children: ComponentChildren) =>
    ({ size = 18, class: cls }: KIconProps) => (
        <svg aria-hidden="true" class={cls} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            {children}
        </svg>
    );
/** A speaker as the boards draw it: a tall pill with a line. */
export const KSpeakerPill = draw(
    <>
        <rect x="6" y="3" width="12" height="18" rx="6" />
        <path d="M9.5 15h5" />
    </>,
);
export const KServer = draw(
    <>
        <rect x="4" y="4" width="16" height="7" rx="2" />
        <rect x="4" y="13" width="16" height="7" rx="2" />
        <path d="M8 7.5h.5M8 16.5h.5" />
    </>,
);
export const KHomeIcon = draw(<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1v-8z" />);
/** «Устройство DuoWave» of the plans: a circle with a line. */
export const KOwnDevice = draw(
    <>
        <circle cx="12" cy="12" r="8" />
        <path d="M9 12h6" />
    </>,
);

/** A row one picks from a few («Только дома · Дом и моё облако · Любые облака»): a round mark on the right. */
export function ChoiceRow({
    checked,
    onPick,
    disabled,
    icon,
    title,
    sub,
}: {
    checked: boolean;
    onPick: () => void;
    disabled?: boolean;
    icon?: ComponentChildren;
    title: ComponentChildren;
    sub?: ComponentChildren;
}) {
    return (
        <button type="button" role="radio" aria-checked={checked} class="k-row k-row-link k-set-home-choice" disabled={disabled} onClick={onPick}>
            {icon}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </span>
            <span class="k-set-home-radio" aria-hidden="true">
                {checked && <KCheck size={14} />}
            </span>
        </button>
    );
}

/** The frame of a few `ChoiceRow`s: one group, read as one choice. */
export function ChoiceGroup({ label, children }: { label: string; children: ComponentChildren }) {
    return (
        <div class="k-group" role="radiogroup" aria-label={label}>
            {children}
        </div>
    );
}

/**
 * A row of a group with a control on the right that goes under the title when the place is narrow: segments, a list,
 * a field (board `SetDevice`, «Кто отвечает»).
 */
export function ControlRow({ icon, title, sub, children }: { icon?: ComponentChildren; title: ComponentChildren; sub?: ComponentChildren; children: ComponentChildren }) {
    return (
        <div class="k-row k-set-home-wrap">
            {icon}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </span>
            <div class="k-set-home-control">{children}</div>
        </div>
    );
}

export interface Line {
    id: string;
    text: ComponentChildren;
    /** Needs a look: the warning colour. */
    warn?: boolean;
}

/** Several lines under a row's title: facts plain, warnings in the warning colour. */
export function Lines({ lines }: { lines: Line[] }) {
    if (lines.length === 0) return null;
    return (
        <span class="k-set-home-lines">
            {lines.map((line) => (
                <span key={line.id} class={line.warn ? 'k-set-home-warn' : undefined}>
                    {line.text}
                </span>
            ))}
        </span>
    );
}

/** A done message of a page or a window: grey words read out once. */
export function Done({ children }: { children: ComponentChildren }) {
    return (
        <p class="k-sub" role="status">
            {children}
        </p>
    );
}

/**
 * Pictures of the cards on «Добавить устройство» (owner 19.12: «картинки, все же было лучше когда были карточки»), since
 * 29.12 photographs of 3D models as the speakers are (machines/index.tsx). `lit`: the card is picked, or its device is
 * connected: the phone's QR and the speaker's light come on. `speaker`: the connected one, drawn as it is.
 */
export function KindArt({ kind, lit, speaker }: { kind: 'computer' | 'server' | 'station' | 'phone' | 'own'; lit?: boolean; speaker?: Station }) {
    const place = 'k-set-home-kind-art';
    if (kind === 'station') return <SpeakerArt class={place} look={speaker?.look} model={speaker?.deviceModel} lit={lit} />;
    if (kind === 'phone') return <PhoneArt class={place} lit={lit} />;
    // A strong computer at home: a tower behind, a mini PC in front (owner 19.12: «сильный ПК, мини-ПК, Mac mini»).
    return <MachineArt machine={kind === 'computer' ? 'pair' : kind} class={place} />;
}
