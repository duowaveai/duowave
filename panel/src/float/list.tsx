// «На рабочем столе»: the widgets that stand on this computer's desktop, each with «Убрать» (the owner, 22.12: a window
// there had nothing to press and no name to find it by). A button in the desk's top line while there is at least one; the
// list is this computer's own, so only a panel on it, where the DuoWave app is, has the button (float/floats.ts).

import { useState } from 'preact/hooks';

import { type FloatWidget, problemOf } from '../api';
import { tr } from '../i18n';
import { IconMonitor } from '../icons';
import { Button } from '../kit/parts';
import type { Icon } from '../shell/sections';
import { Sheet, WinRow, WinSection } from '../ui/sheet';
import { VIA } from '../via';
import { takeOffScreen, useScreenWidgets } from './floats';
import { missingWords, useScreenWidget } from './known';

export function ScreenWidgetsButton() {
    const { available, widgets } = useScreenWidgets();
    const [open, setOpen] = useState(false);
    const label = tr.ui.onScreenCount(widgets.length);
    return (
        <>
            {available && widgets.length > 0 && (
                <button type="button" class="desk-grid-btn desk-on-screen" aria-label={label} title={label} onClick={() => setOpen(true)}>
                    <IconMonitor size={14} />
                    <span class="desk-on-screen-words">{tr.ui.onScreen}</span>
                    <span class="desk-on-screen-count">{widgets.length}</span>
                </button>
            )}
            {open && <ScreenWidgetsSheet widgets={widgets} onClose={() => setOpen(false)} />}
        </>
    );
}

function ScreenWidgetsSheet({ widgets, onClose }: { widgets: FloatWidget[]; onClose: () => void }) {
    const [problem, setProblem] = useState<string | null>(null);
    const off = (id: string): void =>
        void takeOffScreen(id).then(
            () => setProblem(null),
            (error) => setProblem(problemOf(error)),
        );
    return (
        <Sheet title={tr.ui.onScreen} about={tr.ui.onScreenAbout} onClose={onClose}>
            <WinSection group>
                {widgets.map((entry) =>
                    // Another home's widget is known by its name only: this panel does not read that home.
                    (entry.via ?? null) === VIA ? (
                        <OwnRow key={entry.id} entry={entry} off={off} />
                    ) : (
                        <ScreenRow key={entry.id} entry={entry} words={tr.ui.onScreenOtherHome} off={off} />
                    ),
                )}
                {widgets.length === 0 && <WinRow title={tr.ui.onScreenNone} />}
            </WinSection>
            {problem && (
                <p class="k-small" role="alert">
                    {problem}
                </p>
            )}
        </Sheet>
    );
}

function OwnRow({ entry, off }: { entry: FloatWidget; off: (id: string) => void }) {
    const { widget, missing } = useScreenWidget(entry.widget);
    return <ScreenRow entry={entry} icon={widget?.icon} words={missingWords(missing) ?? undefined} off={off} />;
}

function ScreenRow({ entry, icon: Mark = IconMonitor, words, off }: { entry: FloatWidget; icon?: Icon; words?: string; off: (id: string) => void }) {
    const where = entry.layer === 'top' ? tr.ui.onScreenOver : tr.ui.onScreenUnder;
    return (
        <WinRow icon={<Mark size={18} />} title={entry.title} sub={words ?? where}>
            <Button size="sm" onClick={() => off(entry.id)}>
                {tr.ui.onScreenOff}
            </Button>
        </WinRow>
    );
}
