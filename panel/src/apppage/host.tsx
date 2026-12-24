// The page of an app by itself (docs/plans/app-windows.md): asked for by the first steps, by a character chosen before
// the speaker was ready, by the pill of an install on its way. In «Каталог» and «Мои» the page opens in their window, by
// its address.

import { useEffect, useRef, useState } from 'preact/hooks';

import { type PageOpening, onInstallPage, onShowInstall } from '../magicplace/install-state';
import { prepare, voiceToChoose } from '../magicplace/plan';
import { runKey, runOf, startInstall, whenEnded } from '../magicplace/runs';
import { usePanel } from '../shell/context';
import { AppPage } from './page';

/** One for the whole panel (app.tsx): the page stands over whatever screen is open. */
export function AppPageHost() {
    const panel = usePanel();
    const [open, setOpen] = useState<PageOpening | null>(null);
    const shown = useRef(open);
    shown.current = open;

    /** The page goes, the install does not: whoever asked for it hears how it ended. */
    const close = (): void => {
        const was = shown.current;
        if (!was) return;
        void whenEnded(runKey(was.entry.id, was.station)).then((run) => was.done(!!run?.installed));
        shown.current = null;
        setOpen(null);
    };
    const show = (next: PageOpening): void => {
        close();
        setOpen(next);
    };

    useEffect(
        () =>
            onInstallPage((next) => {
                if (!next.auto) return show(next);
                void prepare(next.entry, next.station).then(async (prepared) => {
                    // Something to choose or an access to agree to: its page asks, as always.
                    if (voiceToChoose(prepared) || prepared.parts.some((part) => (part.permissions ?? []).length > 0)) return show(next);
                    const run = await whenEnded(startInstall({ prepared, station: next.station, onChanged: next.onChanged }));
                    next.done(!!run?.installed);
                });
            }),
        [],
    );
    useEffect(
        () =>
            onShowInstall((key) => {
                const run = runOf(key);
                if (run) show({ entry: run.entry, station: run.station, done: () => undefined });
            }),
        [],
    );
    // A row of the page led somewhere else in the panel: the page stands in its way no longer.
    const address = [panel.link.section, panel.link.tab, panel.link.item].join('/');
    useEffect(() => close(), [address]);

    if (!open) return null;
    return (
        <AppPage
            key={runKey(open.entry.id, open.station)}
            id={open.entry.id}
            station={open.station}
            title={open.entry.title}
            given={{ entry: open.entry, onChanged: open.onChanged }}
            onClose={close}
        />
    );
}
