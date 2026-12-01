// «Память» (docs/plans/one-interface.md, stage 6): what it remembers, the pause, the night. Not drawn on the canvas:
// built from the kit by the page shape of the drawn pages (title, one line, groups of rows). The parts and the windows
// have addresses of their own: `#/settings/memory/<overview|house|night|settings>`, `?e=<id>` a person or a thing,
// `?n=<id>` a night (screens/recall.tsx).

import { can } from '../../api';
import { MemoryScreen } from '../recall';
import { SetPage } from './page';

export function MemoryPage() {
    return <SetPage id="memory">{can('memory.view') && <MemoryScreen />}</SetPage>;
}
