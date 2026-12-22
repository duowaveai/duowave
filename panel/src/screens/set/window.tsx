// «Настройки» as a window of their own (owner 18.12): over the place where the person was, with the cross at the top
// right, as on the phone. The list of pages stands at the window's left from top to bottom, the page at its right. The
// address stays `#/settings/<page>/<item>`; the cross, Esc and a tap beside the window go back to the place under it.

import type { ComponentChildren } from 'preact';
import { useRef } from 'preact/hooks';

import { tr } from '../../i18n';
import { KClose } from '../../kit/icons';
import { IconButton } from '../../kit/parts';
import { Overlay, useDialogFocus } from '../../ui/sheet';
import '../../kit/areas/set-window.css';

export function SettingsWindow({ onClose, children }: { onClose: () => void; children: ComponentChildren }) {
    const box = useRef<HTMLDivElement>(null);
    useDialogFocus(box, onClose);
    return (
        <Overlay scrim="is-settings" onDismiss={onClose}>
            <div ref={box} class="k-setwin" role="dialog" aria-modal="true" aria-label={tr.one.settings}>
                <IconButton kind="plain" class="k-setwin-close" icon={KClose} size={18} label={tr.hub.closeSettings} onClick={onClose} />
                {children}
            </div>
        </Overlay>
    );
}
