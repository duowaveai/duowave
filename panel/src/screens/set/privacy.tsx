// «Приватность» (docs/plans/settings-simple.md): what may leave the home and how long the talk is kept, then the journal and
// the VPN. In the fold: what stands in when a Turbo sleeps, whether apps may ask each other through a cloud, what DuoWave
// cannot do yet, where the hub runs with the copies its moves left. `#/settings/privacy/egress` is the VPN's page.

import { can } from '../../api';
import { tr } from '../../i18n';
import { KChat, KShield } from '../../kit/icons';
import { More } from '../../kit/more';
import { Row, Section, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { EgressScreen, useEgressLine } from '../egress';
import { AwayChoice, FallPart } from '../helpers';
import { HubPlaceSection } from '../hub-move';
import { KeepRow } from '../journal';
import { CloudAsksRow } from '../settings';
import { SetPage } from './page';
import { ROW } from './rows';

export function PrivacyPage() {
    const panel = usePanel();
    const t = tr.setPages.privacy;
    const services = can('connectors.view');
    const journal = can('journal.view');
    if (panel.link.item === 'egress' && services)
        return (
            <SetPage id="privacy" title={t.vpn} lead={tr.egress.sub}>
                <EgressScreen />
            </SetPage>
        );
    return (
        <SetPage id="privacy">
            {services && <AwayChoice />}
            <Section label={tr.one.pages.privacy.title} group>
                {journal && <KeepRow />}
                {journal && (
                    <Row
                        icon={
                            <Tile>
                                <KChat size={16} />
                            </Tile>
                        }
                        title={t.history}
                        sub={tr.one.pages.journal.lead}
                        onClick={() => panel.go('settings', 'journal')}
                    />
                )}
                {services && <VpnRow />}
            </Section>
            {(services || journal) && (
                <More id="privacy" inside={services ? t.more : t.moreJournal}>
                    {services && <FallPart />}
                    <Section label={t.more} group>
                        {can('plugins.manage') && <CloudAsksRow />}
                        {journal && <Row title={tr.journal.unsupported} sub={t.unsupportedSub} onClick={() => panel.openItem('settings', 'journal', null, { [ROW]: 'unsupported' })} />}
                    </Section>
                    {services && <HubPlaceSection />}
                </More>
            )}
        </SetPage>
    );
}

function VpnRow() {
    const panel = usePanel();
    const line = useEgressLine();
    return (
        <Row
            icon={
                <Tile>
                    <KShield size={16} />
                </Tile>
            }
            title={tr.setPages.privacy.vpn}
            sub={line ?? tr.egress.sub}
            onClick={() => panel.openItem('settings', 'privacy', 'egress')}
        />
    );
}
