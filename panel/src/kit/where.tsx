// The label beside a heading that says where a setting works, and the card behind it (docs/plans/hub-and-devices.md, rule
// 2; board `Label`): a pill, in the theme's colour where the setting is shared by all devices, grey where it is one
// device's own, amber where what is chosen now waits for a device that sleeps. A press opens the card under the heading:
// what changes, when, who may change it, where it is kept. Here is only the look; the words of this home are put in by
// screens/set/where.tsx.

import { useState } from 'preact/hooks';

import type { KIcon } from './icons';
import { useUid } from './uid';
import './areas/where.css';

export interface WhereLine {
    /** «Когда». */
    cap: string;
    /** «Сразу». */
    text: string;
}

export function WhereLabel({ icon: Icon, label, tone, lines }: { icon: KIcon; label: string; tone?: 'shared' | 'waits'; lines: WhereLine[] }) {
    const card = useUid();
    const [open, setOpen] = useState(false);
    return (
        <>
            <button type="button" class={`k-where${tone ? ` is-${tone}` : ''}`} aria-expanded={open} aria-controls={open ? card : undefined} onClick={() => setOpen(!open)}>
                <Icon size={14} />
                <span>{label}</span>
            </button>
            {open && (
                <dl id={card} class="k-where-card">
                    {lines.map(({ cap, text }) => (
                        <div key={cap}>
                            <dt>{cap}</dt>
                            <dd>{text}</dd>
                        </div>
                    ))}
                </dl>
            )}
        </>
    );
}
