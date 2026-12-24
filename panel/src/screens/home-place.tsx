// «Дом» (docs/plans/simpler-hub.md, stage 4; decision 13): the round button beside the dock. From the top: the hub with
// «Поручить задачу», the summary (what needs a look, hearing, thinking, voice, connections), «Этот Mac» with its two
// switches where the app runs, the agents, and the devices with Турбо. `#/home/devices/<id>` opens a device's window,
// `#/home/devices/add` «Добавить устройство»; the former «Обзор» and «Устройства» lead here (shell/links.ts).

import { can, sessionStore } from '../api';
import { useHomeDevices, useOwnHealth, useThisDevice } from '../home-devices';
import { tr } from '../i18n';
import { KHome, KPlus } from '../kit/icons';
import { Button, Row, Section } from '../kit/parts';
import { usePanel } from '../shell/context';
import { Boundary } from '../shell/slot';
import { DevicesPage } from './devices';
import { ConnectionsList } from './set/connections';
import { OverviewPage } from './set/overview';
import { ThisComputerSection } from './this-computer';
import { useNow, useOpenCard } from './now';
import '../kit/areas/home-place.css';

export function HomePlace() {
    const panel = usePanel();
    // A device's window or «Добавить устройство» is a page of its own over «Дом».
    const adding = panel.link.tab === 'devices' && panel.link.item === 'add';
    if (adding)
        return (
            <div class="k-place k-home-place">
                <Boundary name="дом устройства" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.hub.devices)}</p>}>
                    <DevicesPage />
                </Boundary>
            </div>
        );
    return (
        <div class="k-place k-home-place">
            <h1 class="k-h1 k-phone-title">{tr.hub.home}</h1>
            <HubCard />
            <Boundary name="дом обзор" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.hub.home)}</p>}>
                <OverviewPage place />
            </Boundary>
            {can('settings.edit') && <WaitsHere />}
            <ThisComputerSection />
            {can('connectors.view') && (
                <Boundary name="дом агенты" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.hub.agents)}</p>}>
                    <ConnectionsList agents />
                </Boundary>
            )}
            <Boundary name="дом устройства" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.hub.devices)}</p>}>
                <DevicesPage />
            </Boundary>
        </div>
    );
}

/** The hub as in the sketch (owner 18.12): where it runs, whether it is online and who you are, «Поручить задачу». */
function HubCard() {
    const panel = usePanel();
    const devices = useHomeDevices();
    const self = useThisDevice(devices.view, useOwnHealth() ?? panel.health);
    const list = devices.view?.devices ?? [];
    const hub = list.find((device) => device.itself) ?? list.find((device) => device.id === devices.view?.centre);
    const title =
        panel.health?.placement?.role === 'station'
            ? tr.hub.hubTitleSpeaker
            : hub && self && hub.id !== self.id
              ? tr.hub.hubTitleOn(hub.name)
              : tr.hub.hubTitleHere;
    const me = sessionStore.get();
    const role = me?.role ? (tr.shell.roleWords[me.role] ?? me.role) : null;
    const sub = [panel.offline ? tr.hub.footAway : tr.hub.hubOnline, role].filter(Boolean).join(' · ');
    return (
        <div class="k-home-hub">
            <span class={`k-home-hub-tile${panel.offline ? ' is-away' : ''}`} aria-hidden="true">
                <KHome size={22} />
            </span>
            <div class="k-home-hub-main">
                <b>{title}</b>
                <small>{sub}</small>
            </div>
            <Button kind="dark" size="sm" icon={<KPlus size={16} />} onClick={() => (can('settings.edit') ? panel.go('tasks', '', undefined, { give: '' }) : panel.go('chat', ''))}>
                {tr.hub.giveTask}
            </Button>
        </div>
    );
}

/** What waits for the person, the first three, as in the sketch: a row each, and the way to all of them in «Задачи». */
function WaitsHere() {
    const panel = usePanel();
    const open = useOpenCard();
    const { now } = useNow();
    const asking = [...(now?.sections.find((section) => section.id === 'asking')?.cards ?? [])].sort((a, b) => a.updatedAt - b.updatedAt);
    if (asking.length === 0) return null;
    return (
        <Section title={<>{tr.face.waiting} <em class="k-home-count">{asking.length}</em></>} aside={<button type="button" class="k-text-link" onClick={() => panel.go('tasks', '')}>{tr.hub.allInTasks}</button>} group>
            {asking.slice(0, 3).map((item) => (
                <Row
                    key={item.id}
                    icon={<span class="k-home-ring" aria-hidden="true" />}
                    title={item.title}
                    sub={<span class="k-home-asks">{item.thread ? `${tr.hub.needsAnswer} · ${item.thread.title}` : tr.hub.needsAnswer}</span>}
                    onClick={() => open(item)}
                />
            ))}
        </Section>
    );
}
