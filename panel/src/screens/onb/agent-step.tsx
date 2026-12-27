// The second screen, «Кто делает работу» (docs/plans/onboarding-simple.md): a moving picture of how one request is
// handed out (onb/work-scene.tsx), the agents this computer can hold, and a row with the programs with AI found here. The
// agent that suits this computer stands chosen and downloads after «Дальше», in the background; what each one may do
// without asking stands in its card, because it is the difference that matters. A computer that holds no such agent
// (Linux or Windows before its preparation, a server) has the simple one, which is built in and already works. An agent
// that runs elsewhere, the simple one and the programs are in «Расширенные настройки».

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { type MachineView, type OwnAgentBox, api } from '../../api';
import { tr } from '../../i18n';
import { KAgent, KCheck, KChevron, KCode, KComputer, KFolder, KGlobe, KPlug, KSearch, KSparkle } from '../../kit/icons';
import { Button, Chip, Note, Row, RowGroup, Tile } from '../../kit/parts';
import { sizeWhole } from '../../ui/needs';
import { Sheet } from '../../ui/sheet';
import { AgentConnectSheet, useAgentLinks, useOwnAgent } from '../agent-connect';
import { boxesOf, chosenBox, useSmartModel } from '../agent-boxes';
import { connectedApart, ownAgentInFirstSteps } from '../own-agent-model';
import { advisedBox } from './agent';
import { AgentLoad, agentOnItsWay } from './agent-load';
import { useStepNav } from './nav';
import { notePick } from './record';
import { type FoundTools, ToolMark, ToolsWindow, useFoundTools } from './tools';
import { TurboWindow } from './turbo';
import { FullPicture, LightPicture, WorkScene } from './work-scene';
import '../../ui/onb-agent.css';
import '../../ui/onb-steps.css';

type Win = 'programs' | 'advanced' | 'turbo';

/** What an agent can do, as chips: a browser is the one thing the light agent lacks. */
function Cans({ browser }: { browser: boolean }) {
    const t = tr.onbSteps.agent;
    return (
        <span class="os-cans">
            <span>
                <KSearch size={13} />
                {t.canSearch}
            </span>
            <span>
                <KFolder size={13} />
                {t.canFiles}
            </span>
            <span>
                <KCode size={13} />
                {t.canCode}
            </span>
            <span class={browser ? 'is-yes' : 'is-no'} aria-label={browser ? undefined : t.noBrowser}>
                <KGlobe size={13} />
                {t.canBrowser}
            </span>
        </span>
    );
}

/** How much of this computer's RAM the agent takes while it works, in words; null: little enough to say nothing. */
export function ramShare(box: OwnAgentBox, ramGb: number | null): 'half' | 'most' | null {
    if (!ramGb) return null;
    const share = box.ramMb / 1024 / ramGb;
    return share >= 0.65 ? 'most' : share >= 0.4 ? 'half' : null;
}

/** «Нашёл здесь 6 программ с ИИ», with their marks one over another. */
function FoundRow({ found, onOpen }: { found: FoundTools; onOpen: () => void }) {
    const t = tr.onbSteps.agent;
    const { systems } = found;
    if (systems.length === 0) return null;
    const names = systems.slice(0, 3).map((system) => system.title).join(', ');
    return (
        <button type="button" class="os-found" onClick={onOpen}>
            <span class="os-marks" aria-hidden="true">
                {systems.slice(0, 6).map((system) => (
                    <i key={system.id}>
                        <ToolMark id={system.id} title={system.title} size={18} />
                    </i>
                ))}
            </span>
            <span class="os-found-text">
                <b>{systems.length === 1 ? t.foundOne(systems[0].title) : t.found(systems.length)}</b>
                <span>{systems.length === 1 ? t.foundSubOne : systems.length > 3 ? t.foundSub(names) : t.foundSubAll(names)}</span>
            </span>
            <span class="os-found-go">
                {t.choose}
                <KChevron size={16} />
            </span>
        </button>
    );
}

export function AgentStep({ machine }: { machine: MachineView | null }) {
    const t = tr.onbSteps.agent;
    const own = useOwnAgent();
    const links = useAgentLinks();
    const found = useFoundTools();
    const { status } = own;
    const boxes = ownAgentInFirstSteps(status) ? boxesOf(status).filter((box) => box.available) : [];
    const computer = machine?.kind === 'computer' ? machine : null;
    const advised = advisedBox(boxes, computer?.tier ?? null);
    const current = status?.on ? chosenBox(status) : null;
    const [picked, setPicked] = useState<string | null>(null);
    const [win, setWin] = useState<Win | null>(null);
    const chosen = picked ?? current ?? advised;
    const light = chosen === 'light';
    const smart = useSmartModel(light);
    const weak = computer?.tier === 'weak';
    // The one advised here stands first.
    const shown = [...boxes].sort((a, b) => Number(b.id === advised) - Number(a.id === advised));

    // «Дальше» turns the chosen agent on; it downloads in the background and the simple one stands in meanwhile.
    useStepNav(
        {
            advanced: () => setWin('advanced'),
            onNext: async () => {
                notePick({ what: 'agent', advised: advised ?? undefined, picked: chosen ?? 'simple' });
                if (!chosen || chosen === current) return;
                if (status && chosen !== chosenBox(status)) await api.ownAgentChoose(chosen);
                own.set(await api.ownAgentOn());
            },
        },
        [chosen, current, status?.box, advised],
    );

    const card = (box: OwnAgentBox) => {
        const on = chosen === box.id;
        const full = box.id !== 'light';
        const share = ramShare(box, computer?.ramGb ?? null);
        const get = box.downloaded || !box.downloadMb ? t.loaded : t.toLoad(sizeWhole(box.downloadMb));
        const facts = (full ? t.fullFacts : t.lightFacts)(sizeWhole(box.ramMb), get);
        return (
            <button key={box.id} type="button" role="radio" aria-checked={on} class={`os-agent${on ? ' is-on' : ''}`} onClick={() => setPicked(box.id)}>
                {full ? <FullPicture /> : <LightPicture />}
                <span class="os-agent-text">
                    <span class="os-agent-top">
                        <b>{full ? t.full : t.light}</b>
                        {box.id === advised ? (
                            <Chip tone="ok">{!full ? t.advised : computer?.os === 'mac' ? t.forMac : t.forComputer}</Chip>
                        ) : (
                            share && <Chip tone="warn">{share === 'most' ? t.mostRam : t.halfRam}</Chip>
                        )}
                        <span class="os-agent-pick">
                            {on ? (
                                <>
                                    <KCheck size={16} />
                                    {t.chosen}
                                </>
                            ) : (
                                t.choose
                            )}
                        </span>
                    </span>
                    <span>{full ? t.fullLead : t.lightLead}</span>
                    <Cans browser={full} />
                    <span class="k-sub">{facts}</span>
                    {current === box.id && agentOnItsWay(status) && <AgentLoad status={status} />}
                </span>
            </button>
        );
    };
    const connected = connectedApart(links.links ?? [], status);
    const lead: ComponentChildren = !status || shown.length > 0 ? `${t.lead} ${light ? t.free : t.asks}` : t.leadHere;
    return (
        <section class="os-work">
            <header>
                <h1>{t.title}</h1>
                <p class="os-lead">{lead}</p>
            </header>
            <WorkScene programs={(found.tools?.systems ?? []).filter((system) => system.title.length <= 14)} light={light} />
            {shown.length > 0 ? (
                <div class="os-agents" role="radiogroup" aria-label={t.title}>
                    {shown.map(card)}
                </div>
            ) : (
                status && (
                    <div class="os-agents">
                        <div class="os-agent is-on is-static">
                            <LightPicture />
                            <span class="os-agent-text">
                                <span class="os-agent-top">
                                    <b>{t.simple}</b>
                                    <Chip tone="ok">{t.always}</Chip>
                                </span>
                                <span>{t.simpleOnly}</span>
                            </span>
                        </div>
                        {(status.setup?.length ?? 0) > 0 && (
                            <div class="os-agent is-static">
                                <FullPicture />
                                <span class="os-agent-text">
                                    <span class="os-agent-top">
                                        <b>{t.strongerAsk}</b>
                                    </span>
                                    <span>{t.strongerSub}</span>
                                </span>
                            </div>
                        )}
                    </div>
                )
            )}
            {light && (!smart || !smart.cloud) && <Note>{t.lightCloud}</Note>}
            {weak && (
                <div class="os-found is-static">
                    <span class="os-marks" aria-hidden="true">
                        <i>
                            <KComputer size={18} />
                        </i>
                    </span>
                    <span class="os-found-text">
                        <b>{t.turboAsk}</b>
                        <span>{t.turboSub}</span>
                    </span>
                    <Button size="sm" onClick={() => setWin('turbo')}>
                        {t.turboAdd}
                    </Button>
                </div>
            )}
            {found.tools && <FoundRow found={found.tools} onOpen={() => setWin('programs')} />}
            {win === 'programs' && <ToolsWindow found={found.tools} onChanged={found.reread} onClose={() => setWin(null)} />}
            {win === 'turbo' && <TurboWindow onClose={() => setWin(null)} />}
            {win === 'advanced' && (
                <AdvancedAgent found={found.tools} connected={connected.map((link) => link.title)} onFound={found.reread} onLinked={links.reread} onClose={() => setWin(null)} />
            )}
        </section>
    );
}

/** «Расширенные настройки» of the agent: the built-in simple one, one's own agent elsewhere, the programs found here. */
function AdvancedAgent({
    found,
    connected,
    onFound,
    onLinked,
    onClose,
}: {
    found: FoundTools | null;
    connected: string[];
    onFound: () => void;
    onLinked: () => void;
    onClose: () => void;
}) {
    const t = tr.onbSteps.advAgent;
    const a = tr.onbSteps.agent;
    const [open, setOpen] = useState<'own' | 'programs' | null>(null);
    const tile = (icon: ComponentChildren) => <Tile>{icon}</Tile>;
    return (
        <Sheet
            title={tr.onbSteps.advanced}
            about={t.about}
            icon={<KAgent size={20} />}
            onClose={onClose}
            footer={
                <Button kind="dark" onClick={onClose}>
                    {tr.onbSteps.ready}
                </Button>
            }
        >
            <RowGroup>
                <Row icon={tile(<KSparkle size={18} />)} title={a.simple} sub={a.simpleSub} end={<Chip tone="ok">{a.always}</Chip>} />
                <Row
                    icon={tile(<KPlug size={18} />)}
                    title={t.own}
                    sub={connected.length > 0 ? t.ownOn(connected.join(', ')) : t.ownSub}
                    end={
                        <Button size="sm" onClick={() => setOpen('own')}>
                            {t.ownOpen}
                        </Button>
                    }
                />
                <Row
                    icon={tile(<KCode size={18} />)}
                    title={tr.onbSteps.programs.title}
                    sub={t.programsSub}
                    end={
                        <Button size="sm" onClick={() => setOpen('programs')}>
                            {t.programsOpen}
                        </Button>
                    }
                />
            </RowGroup>
            {open === 'own' && (
                <AgentConnectSheet
                    onClose={() => setOpen(null)}
                    onConnected={() => {
                        notePick({ what: 'agent', picked: 'connected' });
                        onLinked();
                    }}
                />
            )}
            {open === 'programs' && <ToolsWindow found={found} onChanged={onFound} onClose={() => setOpen(null)} />}
        </Sheet>
    );
}
