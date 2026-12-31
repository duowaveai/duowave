// A phone's page (docs/plans/hub-and-devices.md; board `PhMe`; docs/plans/self-host-phone-spec.md) and the page of the
// home's relay (docs/plans/self-host-stage3.md, 2.1). Neither takes any work, so neither has a computer's rows. What a phone
// does by itself (its sound, its notices, its theme) is changed in its app; here is its name, its version, the link and
// «Отключить телефон».

import { api, can } from '../api';
import type { HelperView, HomeDevice } from '../api';
import { applyHelpers } from '../helpers';
import { deviceTitle, useHome } from '../home-devices';
import { tr } from '../i18n';
import { KPhone, KUpdates } from '../kit/icons';
import { DangerRow, Note, Row, Section, State, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { LinkWindow, reachWords } from './device-computer';
import { DevDanger, DevPage, DevSection, DevState, DevStateButton, DeviceMarks, troubleTitle, useSub } from './device-parts';
import { NameWindow, stateTone, stateWords, useHelpersChange } from './helpers';
import { Where } from './set/where';

type Sub = 'link' | 'name';

const firstOf = (sub: string | undefined): Sub | null => (sub === 'link' || sub === 'name' ? sub : null);

/** «Связь»: the way the hub reaches it while it answers, else what is wrong. */
const linkValue = (helper: HelperView) => (helper.state === 'up' ? reachWords(helper.kind, !!helper.link) : <State tone={stateTone(helper)}>{stateWords(helper)}</State>);

/** «Переименовать» of a device the hub keeps a record of. */
function RenameWindow({ helper, onClose }: { helper: HelperView; onClose: () => void }) {
    return <NameWindow title={tr.helpers.nameTitle} name={helper.name} onSave={async (value) => applyHelpers(await api.updateHelper(helper.id, { name: value }))} onClose={onClose} />;
}

/** Whether the device does not answer now. */
const away = (device: HomeDevice): boolean => device.state === 'asleep' || device.state === 'offline';

export function PhonePage({ device, helper, mine, sub }: { device: HomeDevice; helper?: HelperView; mine: boolean; sub?: string }) {
    const panel = usePanel();
    const t = tr.device;
    const p = t.page;
    const { several } = useHome();
    const change = useHelpersChange();
    const [open, setOpen] = useSub<Sub>(firstOf(sub));
    const manage = can('connectors.manage') && !!helper;
    const remove = async (): Promise<void> => {
        if (!helper || !(await ask({ title: t.phoneRemoveTitle(helper.name), text: t.phoneRemoveText, ok: t.phoneRemoveOk, danger: true }))) return;
        if (await change.run(() => api.removeHelper(helper.id))) panel.go('home', 'devices');
    };
    return (
        <DevPage
            title={deviceTitle(device)}
            marks={<DeviceMarks device={device} mine={mine} several={several} tone={away(device) ? 'off' : undefined} />}
            lead={p.phoneLead}
            menu={manage ? [{ label: t.rename, act: () => setOpen('name') }] : undefined}
            // A phone in a pocket is off the line most of the day: said, not warned of.
            state={!mine && away(device) ? <DevState tone="off" title={troubleTitle(device)} text={t.phoneDown} /> : undefined}
        >
            <Section title={mine ? p.phoneOwn : p.phoneFar} where={<Where at={device} />} group>
                <Row
                    icon={
                        <Tile>
                            <KPhone size={16} />
                        </Tile>
                    }
                    title={p.phoneRow}
                    sub={mine ? p.phoneRowHere : p.phoneRowFar}
                />
                <Row
                    icon={
                        <Tile>
                            <KUpdates size={16} />
                        </Tile>
                    }
                    title={p.phoneApp}
                    sub={p.phoneAppSub}
                    value={helper?.version ? p.version(helper.version) : undefined}
                />
            </Section>
            {helper && <DevSection title={p.link}>{<Row title={t.link} value={linkValue(helper)} onClick={() => setOpen('link')} />}</DevSection>}
            {change.error && <Note tone="danger">{change.error}</Note>}
            {manage && (
                <DevDanger>
                    <DangerRow sub={p.phoneRemoveSub} disabled={change.busy} onClick={() => void remove()}>
                        {t.phoneRemove}
                    </DangerRow>
                </DevDanger>
            )}
            {open === 'link' && helper && <LinkWindow helper={helper} onClose={() => setOpen(null)} />}
            {open === 'name' && helper && <RenameWindow helper={helper} onClose={() => setOpen(null)} />}
        </DevPage>
    );
}

/** The relay: it carries the panel from outside and takes no work. */
export function RelayPage({ device, helper, sub }: { device: HomeDevice; helper: HelperView; sub?: string }) {
    const panel = usePanel();
    const t = tr.device;
    const { several } = useHome();
    const change = useHelpersChange();
    const [open, setOpen] = useSub<Sub>(firstOf(sub));
    const manage = can('connectors.manage');
    const check = (): void => void change.run(() => api.checkHelper(helper.id));
    const remove = async (): Promise<void> => {
        if (!(await ask({ title: t.relayRemoveTitle(helper.name), text: t.relayRemoveText, ok: t.relayRemoveOk, danger: true }))) return;
        if (await change.run(() => api.removeHelper(helper.id))) panel.go('home', 'devices');
    };
    return (
        <DevPage
            title={deviceTitle(device)}
            marks={<DeviceMarks device={device} mine={false} several={several} />}
            menu={
                manage
                    ? [
                          { label: t.rename, act: () => setOpen('name') },
                          { label: t.checkLink, act: check },
                      ]
                    : undefined
            }
            state={
                away(device) ? (
                    <DevState
                        title={troubleTitle(device)}
                        text={t.relayDown}
                        action={
                            manage && (
                                <DevStateButton busy={change.busy} onClick={check}>
                                    {t.checkNow}
                                </DevStateButton>
                            )
                        }
                    />
                ) : undefined
            }
        >
            <DevSection title={t.relaySection}>
                <Row title={t.relayOutside} sub={t.relayOutsideSub} onClick={() => panel.openItem('settings', 'access', 'outside')} />
                {helper.version && <Row title={t.relayVersion} value={`DuoWave ${helper.version}`} />}
                <Row title={t.link} value={linkValue(helper)} onClick={() => setOpen('link')} />
            </DevSection>
            {change.error && <Note tone="danger">{change.error}</Note>}
            {manage && (
                <DevDanger>
                    <DangerRow disabled={change.busy} onClick={() => void remove()}>
                        {t.relayRemove}
                    </DangerRow>
                </DevDanger>
            )}
            {open === 'link' && <LinkWindow helper={helper} onClose={() => setOpen(null)} />}
            {open === 'name' && <RenameWindow helper={helper} onClose={() => setOpen(null)} />}
        </DevPage>
    );
}
