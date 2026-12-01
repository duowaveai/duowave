// «Устройства» (boards `SetDevices`, `SetDevice`, `SetAdd`): the home's devices, one page shape for each, adding a
// device. Stage 8 builds it by the boards; until then the former «Устройства» stand here.

import { useLinkedItem } from '../../shell/context';
import { ADD, DevicesPage } from '../devices';
import { SetPage } from './page';

export function DevicesSetPage() {
    const linked = useLinkedItem('settings', 'devices');
    // «Добавить устройство» is a page of its own with «‹ Устройства» (board `SetAdd`): the list's title stays away.
    if (linked.item === ADD)
        return (
            <div class="k-page">
                <DevicesPage />
            </div>
        );
    return (
        <SetPage id="devices">
            <DevicesPage />
        </SetPage>
    );
}
