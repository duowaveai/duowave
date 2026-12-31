// The window of a package in a program of its own (app-host/frame.html): the same window as in the panel
// (../frame/boot.tsx), in a frame without an origin. The page around it (host.ts) is not the panel but the pages of a
// small program with one package in it; a hub on this computer gives the files.
//
// What is different here:
// - the module comes from the package's folder, `/media/packages/<id>/panel.js`;
// - the package may hold a frame of its own (`<iframe src="/media/packages/<id>/player/index.html">`): a page of the
//   package with no origin either, they speak by `postMessage`;
// - while a page of the program covers the window, `document.hidden` is true here, as in a tab nobody looks at: a package
//   stops its films by that already;
// - the SDK has no `readMidiFile`, no `openPlaces` and no `Model3D`: there is nobody behind them in such a program.

import { bootFrame } from '../frame/boot';
import type { Covered, PressedKey } from './messages';

const OWN = new URL(location.href).origin;
const PACKAGES = `${OWN}/media/packages/`;

/** The module and the styles of a package, out of its own folder and nothing else. */
function allowed(module: string): string | null {
    try {
        const url = new URL(module, location.href);
        if (url.search || url.hash || !url.href.startsWith(PACKAGES)) return null;
        return /^[a-z][a-z0-9-]{0,31}\/panel\.(js|css)$/.test(url.href.slice(PACKAGES.length)) ? url.href : null;
    } catch {
        return null;
    }
}

/**
 * The doors of this page: the frame's own files, the files of the packages and their media, all from the address of this
 * program. No request, no other place on this computer or in the network. The address has a port of its own at every
 * start, so the rule is written here; it stands before the package's code is loaded.
 */
function fence(): void {
    const frame = `${OWN}/frame/`;
    const media = `${OWN}/media/`;
    const rule = document.createElement('meta');
    rule.httpEquiv = 'Content-Security-Policy';
    rule.content = [
        "default-src 'none'",
        `script-src ${frame} ${PACKAGES}`,
        `style-src ${frame} ${PACKAGES} 'unsafe-inline'`,
        `img-src ${frame} ${media} data: blob:`,
        `media-src ${media} data: blob:`,
        `font-src ${frame} ${PACKAGES} data:`,
        `frame-src ${PACKAGES}`,
        "connect-src 'none'",
        "object-src 'none'",
        "base-uri 'none'",
        "form-action 'none'",
    ].join('; ');
    document.head.append(rule);
}

let covered = false;

/** `document.hidden` and `document.visibilityState` say what a person sees, a page of the program over the window too. */
function coverable(): void {
    const own = Object.getOwnPropertyDescriptor(Document.prototype, 'hidden')?.get;
    const hidden = (): boolean => covered || !!own?.call(document);
    Object.defineProperty(document, 'hidden', { get: hidden, configurable: true });
    Object.defineProperty(document, 'visibilityState', { get: () => (hidden() ? 'hidden' : 'visible'), configurable: true });
    window.addEventListener('message', (event: MessageEvent<Covered>) => {
        if (event.source !== window.parent || event.origin !== location.origin || event.data?.type !== 'duowave:covered') return;
        if (covered === event.data.on) return;
        covered = event.data.on;
        document.dispatchEvent(new Event('visibilitychange'));
    });
}

/** Keys pressed here never reach the page around: those that may be the program's are told to it, never what is typed. */
function keys(): void {
    window.addEventListener('keydown', (event) => {
        const programs = event.key === 'Escape' || event.ctrlKey || event.metaKey || /^F\d{1,2}$/.test(event.key);
        if (!programs || event.defaultPrevented || event.repeat || event.isComposing) return;
        const { key, code, ctrlKey: ctrl, metaKey: meta, altKey: alt, shiftKey: shift } = event;
        window.parent.postMessage({ type: 'duowave:key', key, code, ctrl, meta, alt, shift } satisfies PressedKey, '*');
    });
}

fence();
coverable();
keys();
bootFrame({ allowed, sdk: { readMidiFile: null, openPlaces: null, Model3D: null } });
