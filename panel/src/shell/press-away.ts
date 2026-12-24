// A small window over a page that is not dimmed closes by a press elsewhere. A press inside an app's page never comes to
// the panel, the page is a frame: the panel only sees the focus go there.

import type { RefObject } from 'preact';
import { useEffect, useRef } from 'preact/hooks';

/** `opener`: the button that opens the window and shuts it itself, as a selector. */
export function usePressAway(box: RefObject<HTMLElement>, onClose: () => void, opener: string): void {
    const close = useRef(onClose);
    close.current = onClose;
    useEffect(() => {
        const press = (event: PointerEvent) => {
            const at = event.target as Element;
            if (!box.current?.contains(at) && !at.closest?.(opener)) close.current();
        };
        const leave = () => {
            // The frame has the focus a moment after the panel lost it.
            window.setTimeout(() => {
                const frame = document.activeElement;
                if (!(frame instanceof HTMLIFrameElement) || !box.current) return;
                close.current();
                // The closed window gives the focus back to its button: the person is in the app by now.
                window.setTimeout(() => frame.focus());
            });
        };
        window.addEventListener('pointerdown', press, true);
        window.addEventListener('blur', leave);
        return () => {
            window.removeEventListener('pointerdown', press, true);
            window.removeEventListener('blur', leave);
        };
    }, []);
}
