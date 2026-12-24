// A page in a window (docs/plans/app-windows.md): an app's page takes the place of the catalog in the same big window
// and goes back to it («‹ Каталог»). A bar stands on top: the way back, «⋯» and the cross, and once the head is out of
// sight the app's small picture with its name and its main button. The page scrolls under the bar.

import type { ComponentChildren } from 'preact';
import { useRef, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { KBackIcon, KClose } from '../kit/icons';
import { IconButton } from '../kit/parts';
import { MoreMenu, Overlay, type SheetMenuItem, useDialogFocus, useStacked } from './sheet';
import '../kit/areas/set-window.css';
import '../kit/areas/app-page.css';

/** Something of the page is under the bar from here on: the bar covers it. */
const UNDER = 8;
/** The head of the page is out of sight from here on: its name and its button come to the bar. */
const HEAD_GONE = 120;

export function PageSheet({
    title,
    icon,
    action,
    menu,
    tint,
    footer,
    onClose,
    children,
}: {
    title: string;
    /** The small picture beside the name in the bar of a scrolled page. */
    icon?: ComponentChildren;
    /** The page's main button for the bar of a scrolled page, small. */
    action?: ComponentChildren;
    /** Rare actions behind «⋯». */
    menu?: SheetMenuItem[];
    /** The colour behind the head, taken from the app's picture. */
    tint?: string | null;
    /** The foot stands only while there is something to save (SaveBar). */
    footer?: ComponentChildren;
    onClose: () => void;
    children: ComponentChildren;
}) {
    const panel = useRef<HTMLElement>(null);
    const [under, setUnder] = useState(false);
    const [scrolled, setScrolled] = useState(false);
    useDialogFocus(panel, onClose);
    const { hidden, below, closeAll } = useStacked(true, title, onClose);
    const closing = below ? closeAll : onClose;
    return (
        // Over another window it takes its place without a blink: only what is on the page slides in.
        <Overlay scrim={below ? 'is-inside' : undefined} hidden={hidden} onDismiss={closing} onClose={onClose}>
            <section ref={panel} role="dialog" aria-modal="true" aria-label={title} class={`k-win is-big is-page${below ? ' is-inside' : ''}`}>
                <div class={`k-ap-bar${under ? ' is-under' : ''}${scrolled ? ' is-scrolled' : ''}`}>
                    {below ? (
                        <button type="button" class="k-ap-back" aria-label={tr.kit.backTo(below)} onClick={onClose}>
                            <KBackIcon size={16} />
                            <span>{below}</span>
                        </button>
                    ) : (
                        <span />
                    )}
                    <span class="k-ap-mini" aria-hidden="true">
                        {icon}
                        <b>{title}</b>
                    </span>
                    <span class="k-ap-tools">
                        {action && (
                            <span class="k-ap-mini-go" inert={!scrolled}>
                                {action}
                            </span>
                        )}
                        {menu && <MoreMenu title={title} items={menu} />}
                        <IconButton icon={KClose} kind="plain" label={tr.ui.close} onClick={closing} />
                    </span>
                </div>
                <div
                    class="k-ap-scroll"
                    onScroll={(event) => {
                        setUnder(event.currentTarget.scrollTop > UNDER);
                        setScrolled(event.currentTarget.scrollTop > HEAD_GONE);
                    }}
                >
                    <div class="k-ap-tint" style={tint ? { '--tint': tint } : undefined} aria-hidden="true" />
                    <div class="k-ap-col">{children}</div>
                </div>
                {footer && <div class="k-win-foot">{footer}</div>}
            </section>
        </Overlay>
    );
}
