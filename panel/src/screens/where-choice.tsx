// «Где работает» as a choice (docs/plans/one-interface.md, stage 10, item 6; boards `SetVoice`, `SetModel`): the device
// that hears, speaks or thinks for the home. «Как решит дом» keeps today's order of the Turbos; a chosen device is
// taken while it gives the ability, the order otherwise. «Не брать у него» still wins: a device without the ability
// is not offered. A gateway before this choice sends no `chosen`: then the row only leads to the device.

import { useState } from 'preact/hooks';

import { ChosenAbility, HelperView, api, can, problemOf } from '../api';
import { noteHelpersNews, useHelpers } from '../helpers';
import { tr } from '../i18n';
import { Note } from '../kit/parts';
import { Sheet } from '../ui/sheet';
import { OptionRow, Options } from './brain';

/** The Turbos that give this ability now (or could: their link is up and they declared it). */
export function candidatesFor(helpers: HelperView[] | undefined, ability: ChosenAbility): HelperView[] {
    return (helpers ?? []).filter(
        (helper) => helper.enabled && helper.allowed && !helper.without.includes(ability) && helper.abilities.some((entry) => entry.id === ability),
    );
}

/** Whether the choice can be offered here: the gateway knows it and there is more than this computer to choose. */
export function useWhereChoice(ability: ChosenAbility): { offered: boolean; open: () => void; window: preact.ComponentChildren } {
    const { view } = useHelpers();
    const [shown, setShown] = useState(false);
    const offered = !!view && view.chosen !== undefined && candidatesFor(view.helpers, ability).length > 0 && can('connectors.manage');
    return {
        offered,
        open: () => setShown(true),
        window: shown && view ? <WhereWindow ability={ability} onClose={() => setShown(false)} /> : null,
    };
}

function WhereWindow({ ability, onClose }: { ability: ChosenAbility; onClose: () => void }) {
    const t = tr.setMain;
    const { view } = useHelpers();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    if (!view) return null;
    const chosen = view.chosen?.[ability] ?? null;
    const now = view.now.find((row) => row.ability === ability);
    const pick = async (device: string | null) => {
        setBusy(true);
        setProblem(null);
        try {
            await api.chooseHelperDevice(ability, device);
            // The list of the Turbos and «Где сейчас» are read again by everyone who shows them.
            noteHelpersNews('helpers.changed');
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const title = ability === 'hearing' ? t.whereHearing : ability === 'voice' ? t.whereVoice : t.whereModel;
    return (
        <Sheet title={title} about={t.whereAbout} onClose={onClose}>
            <Options label={title}>
                <OptionRow checked={chosen === null} title={t.whereHome} sub={t.whereHomeSub} disabled={busy} onPick={() => void pick(null)} />
                <OptionRow checked={chosen === 'self'} title={tr.one.thisComputer} disabled={busy} onPick={() => void pick('self')} />
                {candidatesFor(view.helpers, ability).map((helper) => (
                    <OptionRow
                        key={helper.id}
                        checked={chosen === helper.id}
                        title={helper.name}
                        sub={helper.state === 'up' ? (now?.helper === helper.id ? t.whereNow : undefined) : t.whereAway}
                        disabled={busy}
                        onPick={() => void pick(helper.id)}
                    />
                ))}
            </Options>
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}
