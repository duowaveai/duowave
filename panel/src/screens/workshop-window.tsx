// «Мастерская» as a window of its own (owner 19.12), as «Настройки»: over the place where the person was, an editor's
// look inside (screens/workshop.tsx). The address stays `#/apps/workshop/<draft>`; the cross, Esc and a tap beside the
// window go back to the place under it. «Примерка» stands in the same window (owner 19.12): `PlaceWindow` is the frame,
// a title over what the place draws, and the place scrolls inside it.

import type { ComponentChildren } from 'preact';
import { useRef } from 'preact/hooks';

import { tr } from '../i18n';
import { KClose } from '../kit/icons';
import { IconButton } from '../kit/parts';
import { Overlay, useDialogFocus } from '../ui/sheet';
import '../kit/areas/set-window.css';
import '../kit/areas/workshop.css';
import '../kit/areas/fitting.css';

export function PlaceWindow({ title, kind, onClose, children }: { title: string; kind: string; onClose: () => void; children: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    useDialogFocus(box, onClose);
    return (
        <Overlay scrim="is-settings" onDismiss={onClose}>
            <div ref={box} class={`k-setwin ${kind}`} role="dialog" aria-modal="true" aria-label={title}>
                <header class="k-ide-head">
                    <h2>{title}</h2>
                    <IconButton kind="plain" class="k-ide-close" icon={KClose} size={18} label={tr.common.close} onClick={onClose} />
                </header>
                {children}
            </div>
        </Overlay>
    );
}

export const WorkshopWindow = ({ onClose, children }: { onClose: () => void; children: ComponentChildren }) => (
    <PlaceWindow title={tr.workshop.title} kind="k-ide-win" onClose={onClose}>
        {children}
    </PlaceWindow>
);

/** «Примерка» over the place: the fitting scrolls in the window's body. */
export const FittingWindow = ({ onClose, children }: { onClose: () => void; children: ComponentChildren }) => (
    <PlaceWindow title={tr.core.sectionFitting} kind="k-fit-win" onClose={onClose}>
        <div class="k-fit-win-body">{children}</div>
    </PlaceWindow>
);
