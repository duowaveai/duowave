// «Выбрать другой хаб» (docs/plans/hub-and-devices.md, rule 5): the row moves with the hub, and so does this window. The
// home's devices with the hub marked: a speaker with a copy of the home becomes the hub here, a computer by its whole
// snapshot (hub-move.tsx), and the hub moves between a speaker and its computer. Under them, where a hub may be at all.

import { Fragment } from 'preact';
import { useState } from 'preact/hooks';

import { can } from '../api';
import { useHelpers } from '../helpers';
import { deviceTitle, useHome } from '../home-devices';
import { tr } from '../i18n';
import { Chip, Row, Section, Tile } from '../kit/parts';
import { usePanel } from '../shell/context';
import { DevSub, DeviceIcon, helperOfDevice } from './device-parts';
import { HubPlaceSection, TurboHubRow } from './hub-move';
import { PlacementSheet } from './placement';
import { MakeHubRow } from './stations';

export function OtherHubWindow({ onClose }: { onClose: () => void }) {
    const t = tr.device;
    const panel = usePanel();
    const { view, mine } = useHome();
    const helpers = useHelpers().view;
    /** The window of the move: «any» by its own row, a speaker's device by «Сделать хабом» in that speaker's row. */
    const [placing, setPlacing] = useState<{ to?: string } | null>(null);
    const placement = panel.health?.placement;
    const movable = can('station.view') && (placement?.role === 'station' || (placement?.stations ?? []).length > 0 || !!placement?.station);
    // A phone, a cloud and the relay never keep a home.
    const devices = (view?.devices ?? []).filter((device) => device.kind !== 'phone' && device.kind !== 'cloud' && !device.relay);
    return (
        <>
            <DevSub title={t.page.otherHub} about={t.mainLead} onClose={onClose}>
                <Section group>
                    {devices.map((device) => {
                        const hub = device.roles.includes('centre');
                        if (!hub && device.kind === 'station' && device.device) {
                            const to = device.device;
                            return <MakeHubRow key={device.id} device={device} hubOnStation={placement?.role === 'station'} onPlace={() => setPlacing({ to })} />;
                        }
                        const helper = hub ? undefined : helperOfDevice(device, helpers);
                        return (
                            <Fragment key={device.id}>
                                <Row
                                    icon={
                                        <Tile>
                                            <DeviceIcon device={device} mine={mine?.id === device.id} size={16} />
                                        </Tile>
                                    }
                                    title={deviceTitle(device)}
                                    value={hub ? <Chip tone="ok">{t.mainHere}</Chip> : undefined}
                                />
                                {helper && <TurboHubRow helper={helper} />}
                            </Fragment>
                        );
                    })}
                    {movable && <Row title={tr.setHome.placementSub} onClick={() => setPlacing({})} />}
                </Section>
                <HubPlaceSection />
            </DevSub>
            {placing && <PlacementSheet to={placing.to} onClose={() => setPlacing(null)} />}
        </>
    );
}
