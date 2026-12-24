// The width of the window, as the panel's places ask about it.

import { useEffect, useState } from 'preact/hooks';

/** From this width a second thing stands beside the talk: a try-on of a widget, a task of the chat. */
export const PANE_WIDE = '(min-width: 1100px)';

export function useWide(query = PANE_WIDE): boolean {
    const [wide, setWide] = useState(() => matchMedia(query).matches);
    useEffect(() => {
        const list = matchMedia(query);
        const update = () => setWide(list.matches);
        update();
        list.addEventListener('change', update);
        return () => list.removeEventListener('change', update);
    }, [query]);
    return wide;
}
