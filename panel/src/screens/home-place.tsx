// «Дом» (docs/plans/simpler-hub.md, stage 4; docs/plans/hub-and-devices.md, board `AHome`): the round button beside the dock.
// From the top: the hub with «Поручить задачу», what needs a look and who does what for all devices, what waits for the
// person, the devices with their work, the agents, the connections and what leaves the home. A device opens its page of the
// settings; the former «Обзор» and «Устройства» lead here (shell/links.ts). In a home with several devices who does what
// and the devices are one section with two looks: the scheme of the home (docs/plans/home-scheme.md) and the list.

import { useState } from 'preact/hooks';

import { can, type HomeDevices } from '../api';
import { centreOf, nameInside, useHome } from '../home-devices';
import { tr } from '../i18n';
import { KHome, KPlus } from '../kit/icons';
import { Button, Row, Section, Segments, StatusDot } from '../kit/parts';
import { usePanel } from '../shell/context';
import { Boundary } from '../shell/slot';
import { sentence } from '../voice/talk-key';
import { DevicesList, DevicesPage, JoinRows, SpeakersNear, WaitingSpeakers, useWaitingSpeakers } from './devices';
import { HomeScheme } from './home-scheme';
import { useNow, useOpenCard } from './now';
import { type SchemeView, viewOf } from './scheme-model';
import { ConnectionsList } from './set/connections';
import { type Connected, type WorksNow, HomeFaults, HomeRows, WhoDoes, useConnected, useWorksNow } from './who-does';
import '../kit/areas/home-place.css';

export function HomePlace() {
    const connected = useConnected();
    return (
        <div class="k-place k-home-place">
            <h1 class="k-h1 k-phone-title">{tr.hub.home}</h1>
            <HubCard />
            <Boundary
                name="дом обзор"
                fallback={
                    <>
                        <p class="k-sub">{tr.core.sectionFailed(tr.hub.home)}</p>
                        <DevicesPage />
                    </>
                }
            >
                <Overview connected={connected} />
            </Boundary>
            {can('connectors.view') && (
                <Boundary name="дом агенты" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.hub.agents)}</p>}>
                    <ConnectionsList agents />
                </Boundary>
            )}
            <HomeRows connected={connected} />
        </div>
    );
}

/** What needs a look, who does what, what waits for the person and the devices. One device: no scheme and no switch. */
function Overview({ connected }: { connected: Connected }) {
    const works = useWorksNow();
    const { view, several } = useHome();
    return (
        <>
            <HomeFaults status={works.status} />
            {several && view ? (
                <>
                    {can('settings.edit') && <WaitsHere />}
                    <JoinRows />
                    <Devices view={view} works={works} connected={connected} />
                    <SpeakersNear view={view} />
                </>
            ) : (
                <>
                    <WhoDoes works={works} />
                    {can('settings.edit') && <WaitsHere />}
                    <Boundary name="дом устройства" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.hub.devices)}</p>}>
                        <DevicesPage />
                    </Boundary>
                </>
            )}
        </>
    );
}

/** Which look of the devices the person chose on this device. */
const VIEW = 'duowave-home-view';

function keptView(): SchemeView {
    try {
        return viewOf(localStorage.getItem(VIEW));
    } catch {
        return viewOf(null);
    }
}

function keepView(view: SchemeView): void {
    try {
        localStorage.setItem(VIEW, view);
    } catch {
        // A private window: until the page is loaded again.
    }
}

/** «Устройства и связи»: the scheme of the home or the list; the list says everything the scheme says. */
function Devices({ view, works, connected }: { view: HomeDevices; works: WorksNow; connected: Connected }) {
    const s = tr.scheme;
    const [look, setLook] = useState<SchemeView>(keptView);
    const waiting = useWaitingSpeakers(view);
    const list = (
        <>
            <WhoDoes works={works} inner />
            <DevicesList view={view} waiting inner />
        </>
    );
    return (
        <Section
            title={s.title}
            aside={
                <Segments<SchemeView>
                    role="group"
                    size="sm"
                    label={s.view}
                    value={look}
                    items={[
                        { id: 'scheme', label: s.scheme },
                        { id: 'list', label: s.list },
                    ]}
                    onChange={(next) => {
                        keepView(next);
                        setLook(next);
                    }}
                />
            }
        >
            {look === 'list' ? (
                list
            ) : (
                <Boundary name="дом схема" fallback={list}>
                    <HomeScheme home={view} works={works} connected={connected} />
                    {waiting.length > 0 && (
                        <div class="k-group">
                            <WaitingSpeakers view={view} />
                        </div>
                    )}
                </Boundary>
            )}
        </Section>
    );
}

/** The home and its hub: which device it is, with more than one, and whether it answers; «Поручить задачу». */
function HubCard() {
    const panel = usePanel();
    const { view, several } = useHome();
    const hub = centreOf(view);
    const state = panel.offline ? tr.where.away : tr.where.online;
    return (
        <div class="k-home-hub">
            <span class={`k-home-hub-tile${panel.offline ? ' is-away' : ''}`} aria-hidden="true">
                <KHome size={22} />
            </span>
            <div class="k-home-hub-main">
                <b>{tr.hub.home}</b>
                <small class="k-home-hub-state">
                    <StatusDot tone={panel.offline ? 'warn' : 'ok'} />
                    {several && hub ? tr.hub.hubLine(nameInside(hub), state) : sentence(state)}
                </small>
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
