// «Приватность»: what leaves the home («Что уходит из дома») and the way out to the internet («Выход в интернет»). The
// talk's history is «Журнал» under «Тонкие настройки» now (docs/plans/simpler-hub.md, stage 5). Not drawn: built in stage 8 from the kit by the page shape.

import { can } from '../../api';
import { tr } from '../../i18n';
import { KGlobe, KShield } from '../../kit/icons';
import { Row, Section, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { EgressScreen } from '../egress';
import { AwayPage } from '../helpers';
import { SetPage } from './page';

export function PrivacyPage() {
    const panel = usePanel();
    const item = panel.link.item;
    if (item === 'egress' && can('connectors.view')) return <EgressScreen />;
    if (item === 'away' && can('connectors.view'))
        return (
            <SetPage id="privacy">
                <AwayPage />
            </SetPage>
        );
    return (
        <SetPage id="privacy">
            <Section title={tr.one.privacyWhat} group>
                {can('connectors.view') && <Row icon={<Tile><KShield size={16} /></Tile>} title={tr.devices.awayTitle} sub={tr.devices.awaySub} onClick={() => panel.go('settings', 'privacy', 'away')} />}
                {can('connectors.view') && <Row icon={<Tile><KGlobe size={16} /></Tile>} title={tr.egress.title} sub={tr.egress.sub} onClick={() => panel.go('settings', 'privacy', 'egress')} />}
            </Section>
        </SetPage>
    );
}
