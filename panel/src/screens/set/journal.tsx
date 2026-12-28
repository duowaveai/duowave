// «Журнал» (docs/plans/settings-simple.md): what DuoWave heard, answered and did, a page inside «Приватность», where its
// keeping is chosen.

import { HistoryPage } from '../places';
import { SetPage } from './page';

export function JournalSetPage() {
    return (
        <SetPage id="journal">
            <HistoryPage />
        </SetPage>
    );
}
