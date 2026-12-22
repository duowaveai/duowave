// Parts of stage 8 (docs/plans/one-interface.md: «Устройства» and the rest of the settings) that the kit has no part
// for. They are laid out with the kit's own classes and the area stylesheet `set-home.css` (prefix `k-set-home-`), and
// are named in the stage's report, so the kit can take them over: a row one picks from a few, a row whose control goes
// under its title on a narrow place, several lines under a row's title.

import type { ComponentChildren } from 'preact';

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
 * Pictures of the cards on «Добавить устройство» (owner 19.12: «картинки, все же было лучше когда были карточки»): one
 * flat style for all, a body in the chip colour, lines in the quiet colour, one detail in the accent while its card
 * is picked. The phone shows a QR on its screen: the DuoWave app pairs by it.
 */
export function KindArt({ kind }: { kind: 'computer' | 'server' | 'station' | 'phone' | 'own' }) {
    const body = { fill: 'var(--k-chip)', stroke: 'var(--k-sub)', 'stroke-opacity': 0.55, 'stroke-width': 1.5 };
    return (
        <svg class="k-set-home-kind-art" viewBox="0 0 120 72" aria-hidden="true" fill="none" stroke-linecap="round" stroke-linejoin="round">
            {kind === 'computer' && (
                <>
                    {/* A strong computer at home: a tower behind, a mini PC in front (owner 19.12: «сильный ПК, мини-ПК,
                        Mac mini»), so the card says why it is there. */}
                    <ellipse cx="60" cy="65" rx="40" ry="3" fill="var(--k-line-soft)" />
                    <rect x="66" y="6" width="26" height="58" rx="4" {...body} />
                    <path d="M72 14h14M72 19h14" stroke="var(--k-sub)" stroke-width="1.5" />
                    <circle cx="79" cy="54" r="2.2" fill="var(--k-sub)" />
                    <rect x="22" y="40" width="50" height="24" rx="6" {...body} />
                    <rect x="22" y="40" width="50" height="5" rx="2.5" fill="var(--k-surface)" />
                    <path d="M30 55h3" class="k-set-home-kind-art-hi" stroke-width="3" />
                    <path d="M56 55h8" stroke="var(--k-sub)" stroke-width="1.5" />
                </>
            )}
            {kind === 'server' && (
                <>
                    {/* A rack of three units, their lights on: a server that is never switched off. */}
                    <ellipse cx="60" cy="66" rx="30" ry="3" fill="var(--k-line-soft)" />
                    <rect x="32" y="6" width="56" height="18" rx="3" {...body} />
                    <rect x="32" y="26" width="56" height="18" rx="3" {...body} />
                    <rect x="32" y="46" width="56" height="18" rx="3" {...body} />
                    <path d="M40 15h3M40 35h3M40 55h3" class="k-set-home-kind-art-hi" stroke-width="3" />
                    <path d="M62 12v6M67 12v6M72 12v6M77 12v6M62 32v6M67 32v6M72 32v6M77 32v6M62 52v6M67 52v6M72 52v6M77 52v6" stroke="var(--k-sub)" stroke-width="1.5" />
                </>
            )}
            {kind === 'station' && (
                <>
                    <ellipse cx="60" cy="64" rx="17" ry="3" fill="var(--k-line-soft)" />
                    <rect x="44" y="6" width="32" height="58" rx="16" {...body} />
                    <ellipse cx="60" cy="14" rx="10" ry="3.2" class="k-set-home-kind-art-hi" stroke-width="2" />
                    <path d="M54 46h12M54 51h12M54 56h12" stroke="var(--k-sub)" stroke-width="1.5" />
                </>
            )}
            {kind === 'phone' && (
                <>
                    <rect x="42" y="4" width="36" height="64" rx="7" {...body} />
                    <rect x="46" y="12" width="28" height="48" rx="3" fill="var(--k-surface)" />
                    <path d="M56 8h8" stroke="var(--k-sub)" stroke-width="1.5" />
                    <g class="k-set-home-kind-art-qr">
                        <rect x="50" y="24" width="8" height="8" rx="1.5" />
                        <rect x="62" y="24" width="8" height="8" rx="1.5" />
                        <rect x="50" y="36" width="8" height="8" rx="1.5" />
                        <rect x="62" y="36" width="3.5" height="3.5" rx="0.8" />
                        <rect x="66.5" y="40.5" width="3.5" height="3.5" rx="0.8" />
                    </g>
                </>
            )}
            {kind === 'own' && (
                <>
                    {/* DuoWave's own devices (owner 19.12): a round puck with DiVi on its round screen, buttons on its
                        side and a speaker's holes in the rim; a watch and earbuds beside it. */}
                    <ellipse cx="64" cy="67" rx="52" ry="3" fill="var(--k-line-soft)" />
                    <rect x="63.5" y="24" width="3.5" height="9" rx="1.75" {...body} />
                    <rect x="64" y="38" width="3.5" height="6" rx="1.75" {...body} />
                    <circle cx="40" cy="36" r="25" {...body} />
                    <circle cx="40" cy="36" r="19.5" fill="var(--k-text)" />
                    <rect x="32" y="29" width="5" height="13" rx="2.5" fill="var(--k-accent)" />
                    <rect x="43" y="29" width="5" height="13" rx="2.5" fill="var(--k-accent)" />
                    <circle cx="57" cy="49" r="0.9" fill="var(--k-sub)" />
                    <circle cx="54" cy="53" r="0.9" fill="var(--k-sub)" />
                    <circle cx="50" cy="56" r="0.9" fill="var(--k-sub)" />
                    <rect x="76" y="14" width="12" height="46" rx="4" {...body} />
                    <rect x="72" y="26" width="20" height="22" rx="7" {...body} />
                    <rect x="75.5" y="29.5" width="13" height="15" rx="4.5" fill="var(--k-text)" />
                    <rect x="78.8" y="33.5" width="2.4" height="6" rx="1.2" fill="var(--k-accent)" />
                    <rect x="82.8" y="33.5" width="2.4" height="6" rx="1.2" fill="var(--k-accent)" />
                    <rect x="100.5" y="45" width="4" height="15" rx="2" {...body} />
                    <circle cx="103" cy="42" r="5.5" {...body} />
                    <rect x="110.5" y="49" width="4" height="13" rx="2" {...body} />
                    <circle cx="113" cy="46" r="5.5" {...body} />
                </>
            )}
        </svg>
    );
}
