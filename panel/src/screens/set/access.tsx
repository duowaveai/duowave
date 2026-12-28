// «Люди и доступ» (docs/plans/settings-simple.md): who is here and what they may do. In sight: the people, as whom a voice is
// taken, the way in from outside, one's own sign-in. In the fold: who may allow a dangerous step, the keys of programs, how
// the apps ask each other, the system's permissions, the home's networks, the history of changes.
// The address names a page inside: `#/settings/access/<outside|me|keys|links|permissions|networks>`.

import { useState } from 'preact/hooks';

import { can } from '../../api';
import { tr } from '../../i18n';
import { KGlobe, KKey, KWarn } from '../../kit/icons';
import { More } from '../../kit/more';
import { Badge, Note, Row, Section, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { usePermissions } from '../../ui/permissions';
import { VIA } from '../../via';
import { CodesSection, OutsideSection } from '../outside-access';
import { Account, AgentVoiceRow, AppLinks, History, HomeNetworks, Keys, People, Permissions, VoiceRow, useHouseholdVoice } from '../settings';
import { YesFromSection } from '../yes-from';
import { SetPage } from './page';
import '../../kit/areas/set-access.css';

export function AccessSetPage() {
    const panel = usePanel();
    const t = tr.setPages.access;
    const perms = usePermissions(!VIA);
    const permsShown = !VIA && !!perms.view?.app && perms.view.items.length > 0;
    const inner: Record<string, { title: string; lead?: string; shown: boolean; body: () => preact.ComponentChildren }> = {
        outside: { title: t.outside, lead: t.outsideSub, shown: !VIA, body: () => <OutsidePage /> },
        me: { title: t.me, lead: t.meSub, shown: true, body: () => <Account onSignOut={panel.signOut} /> },
        keys: { title: t.keys, lead: t.keysSub, shown: can('users.manage'), body: () => <Keys catalog={panel.catalog} /> },
        links: { title: tr.bus.appLinks, shown: can('plugins.manage'), body: () => <AppLinks cloudAsks={false} /> },
        permissions: { title: tr.permissions.sectionTitle, shown: true, body: () => <Permissions perms={perms} /> },
        networks: { title: tr.settings.homeNetworksTitle, shown: can('settings.edit') && !VIA, body: () => <HomeNetworks /> },
    };
    const page = panel.link.item ? inner[panel.link.item] : undefined;
    if (page?.shown)
        return (
            <SetPage id="access" title={page.title} lead={page.lead ?? ''}>
                <div class="k-access">{page.body()}</div>
            </SetPage>
        );
    return <Main permsShown={permsShown} missing={permsShown ? perms.view!.items.filter((row) => row.state === 'denied').length : 0} />;
}

/** The panel from outside through the home's relay (docs/plans/self-host-stage3.md, 2.5): the hub's own, a hub on a station
 * refuses it. The sign-in codes are everyone's own. */
function OutsidePage() {
    const panel = usePanel();
    // «Настроить внешний пульт» changes the relay and the codes both: after it they are read again.
    const [round, setRound] = useState(0);
    const relay = can('users.manage') && !panel.health?.build?.station;
    return (
        <>
            {relay && <OutsideSection key={`outside-${round}`} onGuideClosed={() => setRound((n) => n + 1)} />}
            <CodesSection key={`codes-${round}`} />
        </>
    );
}

function Main({ permsShown, missing }: { permsShown: boolean; missing: number }) {
    const panel = usePanel();
    const t = tr.setPages.access;
    const open = (item: string) => () => panel.openItem('settings', 'access', item);
    const people = can('users.manage');
    const links = can('plugins.manage');
    const networks = can('settings.edit') && !VIA;
    const history = can('audit.view');
    return (
        <SetPage id="access">
            {missing > 0 && (
                <Section label={tr.permissions.sectionTitle} group>
                    <Row
                        icon={
                            <Tile>
                                <KWarn size={16} />
                            </Tile>
                        }
                        title={tr.permissions.sectionTitle}
                        sub={tr.settings.permissionsMissing(missing)}
                        onClick={open('permissions')}
                    />
                </Section>
            )}
            {people && <People catalog={panel.catalog} />}
            <Section label={tr.one.pages.access.title} group>
                {people && <VoicePart row="voice" />}
                {!VIA && (
                    <Row
                        icon={
                            <Tile>
                                <KGlobe size={16} />
                            </Tile>
                        }
                        title={t.outside}
                        sub={t.outsideSub}
                        onClick={open('outside')}
                    />
                )}
                <Row
                    icon={
                        <Tile>
                            <KKey size={16} />
                        </Tile>
                    }
                    title={t.me}
                    sub={t.meSub}
                    onClick={open('me')}
                />
            </Section>
            {(people || links || permsShown || networks || history) && (
                <More id="access" inside={people ? t.more : t.moreMember}>
                    {people && <YesFromSection />}
                    {people && (
                        <Section label={tr.settings.agentByVoice} group>
                            <VoicePart row="agent" />
                        </Section>
                    )}
                    {(people || links || permsShown) && (
                        <Section title={t.programs} group>
                            {people && <Row title={t.keys} sub={t.keysSub} onClick={open('keys')} />}
                            {links && <Row title={tr.bus.appLinks} sub={t.linksSub} onClick={open('links')} />}
                            {permsShown && (
                                <Row
                                    title={tr.permissions.sectionTitle}
                                    sub={t.permissionsSub}
                                    value={missing > 0 ? <Badge count={missing} label={tr.settings.permissionsMissing(missing)} /> : t.permissionsAll}
                                    onClick={open('permissions')}
                                />
                            )}
                        </Section>
                    )}
                    {networks && (
                        <Section title={t.home} group>
                            <Row title={tr.settings.homeNetworksTitle} sub={t.networksSub} onClick={open('networks')} />
                        </Section>
                    )}
                    {history && <History />}
                </More>
            )}
        </SetPage>
    );
}

/** One of the two rows about requests by voice; each reads the rule for itself. */
function VoicePart({ row }: { row: 'voice' | 'agent' }) {
    const voice = useHouseholdVoice();
    return (
        <>
            {row === 'voice' ? <VoiceRow voice={voice} /> : <AgentVoiceRow voice={voice} />}
            {voice.error && <Note tone="danger">{voice.error}</Note>}
        </>
    );
}
