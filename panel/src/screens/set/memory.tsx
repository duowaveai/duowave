// «Память» (docs/plans/settings-simple.md): one page with «Дополнительно», and three pages behind its rows. Addresses:
// `#/settings/memory`, `…/house` everything known, `…/wishes`, `…/night` what was done by night, `…/settings` the page with
// «Дополнительно» open; `?e=<id>` a person or a thing, `?n=<id>` a night (screens/recall.tsx).

import { can } from '../../api';
import { usePanel } from '../../shell/context';
import { MemoryScreen, memoryInner } from '../recall';
import { SetPage } from './page';

export function MemoryPage() {
    const inner = memoryInner(usePanel().link.item);
    return (
        <SetPage id="memory" title={inner?.title} lead={inner?.lead}>
            {can('memory.view') && <MemoryScreen />}
        </SetPage>
    );
}
