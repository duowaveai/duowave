// «Мышление», formerly «Модель» (docs/plans/simpler-hub.md, decision 16; board `SetModel`): which model thinks first, then the AI
// accounts it comes from, where it runs, the spend (owner 19.12, variant Б: «Модели по ролям» moved here, its rows apart in the fine
// settings). «Расход» is a page of its own under it, `#/settings/thinking/spend`, with «‹ Мышление».

import { useEffect, useState } from 'preact/hooks';

import { api, can } from '../../api';
import { Note } from '../../kit/parts';
import { tr } from '../../i18n';
import { useNarrow } from '../../chat/state';
import { usePanel } from '../../shell/context';
import { BrainTab } from '../brain';
import { SpendPage, SpendRow } from '../spend';
import { SetPage } from './page';

export function ModelPage() {
    const panel = usePanel();
    const small = useNarrow();
    if (panel.link.item === 'spend' && can('settings.edit'))
        // On a phone the frame's «‹ Модель» leads back; on a computer the page has its own.
        return small ? <SpendPage /> : <SpendPage back={tr.one.pages.thinking.title} onBack={() => panel.openItem('settings', 'thinking', null)} />;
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
