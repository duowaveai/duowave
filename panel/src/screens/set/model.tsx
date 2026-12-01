// «Модель» (docs/plans/one-interface.md, stage 6; board `SetModel`): AI accounts, the fast and the smart model, the
// backup, where it runs, the spend. «Расход» is a page of its own under it, `#/settings/model/spend`, with «‹ Модель».

import { can } from '../../api';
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
        return small ? <SpendPage /> : <SpendPage back={tr.one.pages.model.title} onBack={() => panel.openItem('settings', 'model', null)} />;
    return (
        <SetPage id="model">
            <BrainTab spend={can('settings.edit') && <SpendRow onOpen={() => panel.openItem('settings', 'model', 'spend')} />} />
        </SetPage>
    );
}
