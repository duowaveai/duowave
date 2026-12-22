// «Люди и доступ» (docs/plans/simpler-hub.md, decision 39, variant Б): one page with the tabs «Люди», «Снаружи»,
// «Разрешения», «Мой вход». The address names the tab: `#/settings/access/<tab>`; with none, the first one shown.

import { AccessSections } from '../settings';
import { SetPage } from './page';

export function AccessSetPage() {
    return (
        <SetPage id="access">
            <AccessSections />
        </SetPage>
    );
}
