// «Для разработчиков»: the developer layer and its hidden options. Not drawn: built in stage 8 from the kit. With the
// developer layer on, the kit's own page (stage 1) opens from here: `#/settings/developer/kit`.

import { tr } from '../../i18n';
import { KCode } from '../../kit/icons';
import { Row, Section, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { useDevMode } from '../../shell/dev';
import { KitPage } from '../kit-page';
import { DevPage } from '../places';
import { SetPage } from './page';

export function DeveloperPage() {
    const panel = usePanel();
    const dev = useDevMode();
    if (dev && panel.link.item === 'kit')
        return (
            <SetPage id="developer" lead={tr.kit.page.lead}>
                <KitPage />
            </SetPage>
        );
    return (
        <SetPage id="developer">
            <DevPage />
            {dev && (
                <Section group>
                    <Row icon={<Tile><KCode size={16} /></Tile>} title={tr.kit.page.title} sub={tr.kit.page.lead} onClick={() => panel.go('settings', 'developer', 'kit')} />
                </Section>
            )}
        </SetPage>
    );
}
