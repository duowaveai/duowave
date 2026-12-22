// Steps of a setup as a list in a card: «Добавить устройство» (screens/devices.tsx) and «Настроить внешний пульт»
// (screens/outside-guide.tsx). The look is set-home.css.

import type { ComponentChildren } from 'preact';

import { tr } from '../i18n';
import '../kit/areas/set-home.css';

/** One step of a list: its mark (a number, a tick when done, dark when it is the step now), words and what to press. */
export function Step({ mark, state, title, sub, top, children, end }: { mark: number; state: 'done' | 'now' | 'next'; title: ComponentChildren; sub?: ComponentChildren; top?: boolean; children?: ComponentChildren; end?: ComponentChildren }) {
    return (
        <li class={`k-set-home-step${top ? ' is-top' : ''}`}>
            <span class={`k-set-home-step-mark${state === 'done' ? ' is-done' : state === 'now' ? ' is-now' : ''}`} aria-hidden="true">
                {state === 'done' ? (
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round">
                        <path d="M5 12.5l4.5 4.5L19 7.5" />
                    </svg>
                ) : (
                    mark
                )}
            </span>
            <div class="k-set-home-step-main">
                <div class="k-set-home-step-head">
                    <span class="k-set-home-step-t">{title}</span>
                    {sub && <span class="k-set-home-step-s">{sub}</span>}
                </div>
                {children}
            </div>
            {state === 'done' && !end ? <span class="k-set-home-step-done">{tr.setHome.stepDone}</span> : end}
        </li>
    );
}

/** `row`: the steps side by side, each a column (variant Б of «Добавить устройство», owner 19.12); the title is then
 * only the list's name for a screen reader. */
export function Steps({ title, children, row = false }: { title: string; children: ComponentChildren; row?: boolean }) {
    return (
        <section class={`k-set-home-steps${row ? ' is-row' : ''}`} aria-label={title}>
            <h2 class="k-set-home-steps-title">{title}</h2>
            <ol class="k-set-home-steps-list">{children}</ol>
        </section>
    );
}
