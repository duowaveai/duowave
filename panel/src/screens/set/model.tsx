// «Мышление» (docs/plans/settings-simple.md): who thinks and who decides fast, the AI accounts it comes from, the spend; the
// rest is in «Дополнительно» (screens/brain.tsx). «Расход» is a page of its own under it, `#/settings/thinking/spend`.

import { useEffect, useState } from 'preact/hooks';

import { api, can } from '../../api';
import { Note } from '../../kit/parts';
import { tr } from '../../i18n';
import { usePanel } from '../../shell/context';
import { BrainTab } from '../brain';
import { SpendPage, SpendRow } from '../spend';
import { SetPage } from './page';

export function ModelPage() {
    const panel = usePanel();
    // The frame's «‹ Мышление» leads back.
    if (panel.link.item === 'spend' && can('settings.edit')) return <SpendPage />;
    return (
        <SetPage id="thinking">
            <WeakComputerNote />
            <BrainTab spend={can('settings.edit') && <SpendRow onOpen={() => panel.openItem('settings', 'thinking', 'spend')} />} />
        </SetPage>
    );
}

/**
 * On a weak computer (`GET /api/v1/machine`, tier `weak`) the models on this computer itself are not taken away: a
 * warning says they will be slow (decision 20). An older gateway has no such route: nothing is said.
 */
export function WeakComputerNote() {
    const [weak, setWeak] = useState(false);
    useEffect(() => {
        let alive = true;
        api.machine().then(
            (machine) => alive && setWeak(machine.kind === 'computer' && machine.tier === 'weak'),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, []);
    return weak ? <Note tone="warn">{tr.hub.weakComputer}</Note> : null;
}
