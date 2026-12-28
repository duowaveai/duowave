// The hub's window (docs/plans/one-interface-devices.md, stage D3; docs/plans/settings-simple.md). In sight: what is
// wrong now, what it does (who hears, thinks, speaks and does the agent's works, each row to its page or to the Turbo
// that gives it) and the home on a phone. In «Дополнительно»: its models and voices, keep-awake, start at login, how to
// talk, what is plugged into it, other homes, hubs outside, where the hub runs, its version, and «Дому можно добавить
// сил» while it is the only device. Its mark «хаб» stands only when the home has a second device. RAM and storage of a
// computer are not shown (the note for later, section 3, item 3). The hub on a speaker opens the speaker's window
// (device-speaker.tsx).

import { useState } from 'preact/hooks';

import { api, can } from '../api';
import type { Ability, HomeDevice, HomeDevices, HomeStatusRow } from '../api';
import { ABILITY_ICONS, readHelpers, useHelpers } from '../helpers';
import { tr } from '../i18n';
import { KPlus } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Row, Section, Tile, Toggle } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { VIA } from '../via';
import { onComputer } from '../voice-input';
import { PhoneLine } from './connect';
import { DevSection, DevState, DevStateButton, DevSub, DevWindow, deviceName, roleChip, useSub } from './device-parts';
import { Plugged } from './device-plugged';
import { HubNameWindow, TalkWindow, giverOf } from './helpers';
import { useKeepAwake, useLaunchAtLogin } from './this-computer';
import { ComputerModels, OtherHomesWindow } from './device-this';
import { DialHubsWindow } from './dial';
import { useHomeStatus } from './home-status';
import { Updates } from './house';
import { HubPlaceSection, useHub } from './hub-move';
import { useTalkChoiceHere } from './voice-input';

type Sub = 'models' | 'phone' | 'version' | 'plugged' | 'homes' | 'name' | 'talk' | 'dials' | 'where';

/** The first problem of the home's state (`GET /api/v1/home/status`) and where its fix is. */
function firstProblem(rows: HomeStatusRow[] | undefined): HomeStatusRow | undefined {
    return rows?.find((row) => row.state === 'bad') ?? rows?.find((row) => row.state === 'warn' && row.id !== 'wifi');
}

export function HubWindow({ device, devices, mine, sub, onClose, onOpen }: { device: HomeDevice; devices: HomeDevices; mine: boolean; sub?: string; onClose: () => void; onOpen: (id: string) => void }) {
    const panel = usePanel();
    const t = tr.device;
    const { view } = useHelpers();
    const status = useHomeStatus();
    const awake = useKeepAwake();
    const login = useLaunchAtLogin();
    const [place] = useHub();
    const talkHere = useTalkChoiceHere() && can('station.view') && devices.devices.some((entry) => entry.kind === 'station');
    const [open, setOpen] = useSub<Sub>((sub as Sub) ?? null);
    const several = devices.devices.length > 1;
    const computer = device.kind === 'computer';
    const placement = panel.health?.placement;
    const name = deviceName(device, mine);
    const gatewayName = view?.gateway?.name ?? panel.health?.gateway?.name;
    const go = (section: string, tab?: string, item?: string): void => {
        onClose();
        panel.go(section, tab, item);
    };
    // Who gives each thing now: «микрофон компьютера», a Turbo's name, a cloud.
    const giver = (ability: Ability): { text: string; turbo?: string } => {
        if (!view) return { text: '' };
        const row = view.now.find((entry) => entry.ability === ability);
        const words = giverOf(row, ability, view, placement?.role === 'station');
        const helper = row?.by === 'helper' ? view.helpers.find((entry) => entry.id === row.helper) : undefined;
        return { text: words.text, turbo: helper && !helper.builtin ? `turbo:${helper.id}` : undefined };
    };
    const [agent, setAgent] = useState<boolean | null>(null);
    usePoll({
        on: can('connectors.view'),
        every: 30_000,
        read: (signal) =>
            api.ownAgent(signal).then(
                (answer) => !signal.aborted && setAgent(answer.supported ? answer.on : null),
                () => !signal.aborted && setAgent(null),
            ),
    });
    const problem = firstProblem(status.view?.rows);
    const fix = problem ? fixOf(problem, devices) : null;
    const state = problem ? (
        <DevState
            tone={problem.state === 'bad' ? 'danger' : 'warn'}
            title={problem.text}
            action={
                fix && (
                    <DevStateButton
                        onClick={() => {
                            if (fix.device) onOpen(fix.device);
                            else go(fix.section, fix.tab);
                        }}
                    >
                        {fix.label}
                    </DevStateButton>
                )
            }
        />
    ) : null;
    const row = (ability: Ability, title: string, page: [string, string]) => {
        const Icon = ABILITY_ICONS[ability];
        const who = giver(ability);
        return (
            <Row
                key={ability}
                icon={
                    <Tile>
                        <Icon size={16} />
                    </Tile>
                }
                title={title}
                value={who.text || undefined}
                onClick={() => (who.turbo ? onOpen(who.turbo) : go(page[0], page[1]))}
            />
        );
    };
    const AgentIcon = ABILITY_ICONS.works;
    const adds = can('stations.manage') || can('connectors.manage');
    const power = !several && adds && (
        <div class="k-dev-more">
            <span class="k-dev-more-main">
                <span class="k-dev-more-t">{t.addPowerTitle}</span>
                <span class="k-dev-more-s">{t.addPowerText}</span>
            </span>
            <Button kind="dark" icon={<KPlus size={16} />} onClick={() => go('settings', 'devices', 'add')}>
                {tr.setHome.addDevice}
            </Button>
        </div>
    );
    return (
        <>
            <DevWindow
                device={device}
                name={name}
                mine={mine}
                chip={several ? roleChip(device) : null}
                stateWords={status.view?.green ? t.allWorks : undefined}
                tone={status.view ? (status.view.green ? 'ok' : 'warn') : undefined}
                menu={gatewayName && can('settings.edit') ? [{ label: t.rename, act: () => setOpen('name') }] : undefined}
                state={state}
                onClose={onClose}
            >
                <DevSection title={t.does}>
                    {row('hearing', t.doesHears, ['settings', 'voice'])}
                    {row('model', t.doesThinks, ['settings', 'model'])}
                    {row('voice', t.doesSpeaks, ['settings', 'voice'])}
                    {can('connectors.view') && (
                        <Row
                            icon={
                                <Tile>
                                    <AgentIcon size={16} />
                                </Tile>
                            }
                            title={t.doesWorks}
                            value={agent === null ? undefined : agent ? t.agentOn : t.agentOff}
                            onClick={() => go('settings', 'agent')}
                        />
                    )}
                </DevSection>
                {computer && can('settings.edit') && !VIA && (
                    <Section group>
                        <Row title={t.phone} value={t.phoneValue} onClick={() => setOpen('phone')} />
                    </Section>
                )}
                {computer ? (
                    <More id="hub" inside={t.foldHub} open={!!sub}>
                        <DevSection title={t.ownComputer}>
                            {can('station.view') && !VIA && <Row title={t.models} onClick={() => setOpen('models')} />}
                            {awake.shown && (
                                <Row
                                    title={tr.setHome.keepAwake}
                                    sub={t.keepAwakeHubSub}
                                    end={<Toggle checked={awake.on} label={tr.setHome.keepAwake} busy={awake.busy} disabled={!can('settings.edit')} onChange={awake.set} />}
                                />
                            )}
                            {login.shown && (
                                <Row
                                    title={tr.setMain.launchAtLogin}
                                    end={<Toggle checked={login.on} label={tr.setMain.launchAtLogin} busy={login.busy} disabled={!can('settings.edit')} onChange={login.set} />}
                                />
                            )}
                            {talkHere && <Row title={t.talk} value={onComputer() ? tr.setHome.talkComputer : tr.setHome.talkStation} onClick={() => setOpen('talk')} />}
                            {several && <Row title={t.plugged} onClick={() => setOpen('plugged')} />}
                            {!VIA && placement?.role === 'pc' && <Row title={tr.device.otherHomes} onClick={() => setOpen('homes')} />}
                            {!VIA && placement?.role === 'pc' && can('users.manage') && <Row title={tr.dial.hubsRow} onClick={() => setOpen('dials')} />}
                            {place && <Row title={t.hubWhere} onClick={() => setOpen('where')} />}
                            {can('station.view') && (
                                <Row title={t.version} value={panel.health?.build?.version ? `DuoWave ${panel.health.build.version}` : undefined} onClick={() => setOpen('version')} />
                            )}
                        </DevSection>
                        {power}
                    </More>
                ) : (
                    power
                )}
            </DevWindow>
            {open === 'models' && <ComputerModels onClose={() => setOpen(null)} />}
            {open === 'phone' && (
                <DevSub title={t.phone} onClose={() => setOpen(null)}>
                    <PhoneLine />
                </DevSub>
            )}
            {open === 'version' && (
                <DevSub title={t.version} onClose={() => setOpen(null)}>
                    <Updates />
                </DevSub>
            )}
            {open === 'plugged' && (
                <DevSub title={t.plugged} about={tr.devices.pluggedSub} onClose={() => setOpen(null)}>
                    <Plugged place="" bare />
                </DevSub>
            )}
            {open === 'homes' && <OtherHomesWindow onClose={() => setOpen(null)} />}
            {open === 'dials' && <DialHubsWindow onClose={() => setOpen(null)} />}
            {open === 'where' && (
                <DevSub title={t.hubWhere} onClose={() => setOpen(null)}>
                    <HubPlaceSection />
                </DevSub>
            )}
            {open === 'name' && gatewayName && (
                <HubNameWindow
                    name={gatewayName}
                    onClose={() => {
                        setOpen(null);
                        void readHelpers(true);
                    }}
                />
            )}
            {open === 'talk' && <TalkWindow onClose={() => setOpen(null)} />}
        </>
    );
}

/** Where the fix of a problem of the home is: a page, or a device's window. */
function fixOf(row: HomeStatusRow, devices: HomeDevices): { label: string; section: string; tab?: string; device?: string } | null {
    const t = tr.device;
    const open = tr.common.open;
    switch (row.action) {
        case 'brain':
            return { label: open, section: 'settings', tab: 'model' };
        case 'voice':
        case 'windowsVoice':
            return { label: open, section: 'settings', tab: 'voice' };
        case 'turbo':
        case 'firewall': {
            // The home's relay is listed with the Turbos but takes no work: a row about a Turbo never opens it.
            const turbo = devices.devices.find((entry) => entry.roles.includes('turbo') && !entry.relay && (!row.turbo || entry.gatewayId === row.turbo));
            return turbo ? { label: open, section: 'settings', tab: 'devices', device: turbo.id } : null;
        }
        case 'mode':
        case 'station': {
            const speaker = devices.devices.find((entry) => entry.kind === 'station');
            return speaker ? { label: open, section: 'settings', tab: 'devices', device: speaker.id } : null;
        }
        case 'addStations':
            return { label: t.addSpeaker, section: 'settings', tab: 'devices' };
        default:
            return null;
    }
}
