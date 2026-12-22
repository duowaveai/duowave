// A page of another site whose address comes only after the hub's answer (a sign-in): its window opens on the press,
// since a browser takes one opened after an answer for a popup. The DuoWave app refuses that blank window and opens
// every other site in the system browser itself (desktop main.rs, on_navigation), so there the page is opened by going
// to it from the app's main window, as the MCP sign-in and «Доступ снаружи» do. In the app nothing opened at the press
// before (owner, 19.12): «Войти через OpenRouter» showed only «Открыть страницу … ещё раз».

import { windowKey } from '../window-key';

export interface PageOnPress {
    /** Opens the address in the window taken at the press, or in the app's browser; false — the link must do it. */
    open: (url: string) => boolean;
    /** The answer was a refusal: the blank window goes. */
    close: () => void;
}

/** Takes the window now, in the press. */
export function pageOnPress(): PageOnPress {
    const page = window.open('about:blank', '_blank');
    if (page) page.opener = null;
    return {
        open: (url) => {
            try {
                if (page && !page.closed) {
                    page.location.href = url;
                    return true;
                }
                // The app's main window: a site that is not the panel goes to the system browser, the panel stays.
                if (windowKey()) {
                    window.location.assign(url);
                    return true;
                }
            } catch {
                // Closed while the hub answered.
            }
            return false;
        },
        close: () => page?.close(),
    };
}
