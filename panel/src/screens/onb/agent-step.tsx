// One onboarding → «Агент» (owner, 19.12, sketch design-drafts/agent-step-sketch, variant В): its own step right after
// «Мышление и голос» on this computer, because who does the work matters as much as who answers. On the left the agent
// DuoWave keeps on this computer: the simple one, built in and always on, and the machines this computer can hold
// (light, full), each with its RAM and the advice of the window it replaces (onb/agent.tsx). A row is a choice; «Дальше»
// installs the chosen machine and the steps go on while it downloads, and with the simple one nothing downloads. Under
// them, plainly seen, an agent that already runs on another computer or a server is connected. On the right the AI tools
// found here (Claude Code, Codex…), formerly a card of «Ещё можно»: each one's state, and its window to connect it.

import { useState } from 'preact/hooks';

import { type MachineView, api } from '../../api';
import { tr } from '../../i18n';
import { KAgent, KPlug, KSparkle } from '../../kit/icons';
import { Button, Chip, SkeletonRows } from '../../kit/parts';
import { sizeText } from '../../ui/needs';
import { AgentConnectSheet, ownAgentLine, useAgentLinks, useOwnAgent } from '../agent-connect';
import { boxName, boxSub, boxesOf, chosenBox, useSmartModel } from '../agent-boxes';
import { connectedApart, ownAgentInFirstSteps } from '../own-agent-model';
import { advisedBox } from './agent';
import { AgentLoad, agentOnItsWay } from './agent-load';
import { useStepNav } from './nav';
import { notePick } from './record';
import { ToolMark, ToolsWindow, toolConnected, useFoundTools } from './tools';
import '../../ui/onb-agent.css';

/** The simple agent's row id: no machine, built into the hub. */
const SIMPLE = 'simple';

export function AgentStep({ machine }: { machine: MachineView | null }) {
    const t = tr.onbHub.agentStep;
    const m = tr.onbHub.more;
    const own = useOwnAgent();
    const links = useAgentLinks();
    const found = useFoundTools();
    const { status } = own;
    const boxes = ownAgentInFirstSteps(status) ? boxesOf(status).filter((box) => box.available) : [];
    const tier = machine?.kind === 'computer' ? machine.tier : null;
    const advised = advisedBox(boxes, tier);
    const smart = useSmartModel(advised === 'light');
    const current = status?.on ? chosenBox(status) : null;
    const [picked, setPicked] = useState<string | null>(null);
    const [connecting, setConnecting] = useState(false);
    const [tools, setTools] = useState(false);
    // Nothing on yet: the simple agent stands chosen. Nothing downloads unless the person picks a machine; «Ещё
    // можно» offers the stronger one again (owner 20.12, after trying the advised one chosen).
    const chosen = picked ?? current ?? SIMPLE;

    // «Дальше» installs the chosen machine, and says so; the simple one, or the one already on, goes on as it is.
    const installs = chosen !== SIMPLE && chosen !== current;
    useStepNav(
        {
            label: installs ? t.installNext : undefined,
            onNext: async () => {
                if (chosen === SIMPLE || chosen === current) {
                    notePick({ what: 'agent', advised: advised ?? undefined, picked: chosen === SIMPLE ? SIMPLE : chosen });
                    return;
                }
                if (status && chosen !== chosenBox(status)) await api.ownAgentChoose(chosen);
                own.set(await api.ownAgentOn());
                notePick({ what: 'agent', advised: advised ?? undefined, picked: chosen });
            },
        },
        [chosen, current, status?.box, advised, installs],
    );

    const advice = advised === 'light' ? (smart ? m.lightAdvice(smart.model) : m.lightAdviceNone) : null;
    const row = (id: string, title: string, sub: string, extra: preact.ComponentChildren, icon: preact.ComponentChildren, below?: preact.ComponentChildren) => (
        <button
            key={id}
            type="button"
            role="radio"
            aria-checked={chosen === id}
            class={`oag-pick${chosen === id ? ' is-on' : ''}`}
            onClick={() => setPicked(id)}
        >
            <span class="oag-art">{icon}</span>
            <span class="oag-text">
                <span class="oag-title">
                    <b>{title}</b>
                    {extra}
                </span>
                <span class="oag-sub">{sub}</span>
                {below}
            </span>
            <span class="oag-radio" aria-hidden="true" />
        </button>
    );
    const connected = connectedApart(links.links ?? [], status);
    const list = found.tools?.systems ?? null;

    return (
        <section class="oag">
            <header>
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{t.lead}</p>
            </header>
            <div class="oag-cols">
                <section aria-labelledby="oag-own">
                    <h2 class="oag-cap" id="oag-own">
                        {t.ownCap}
                    </h2>
                    <div role="radiogroup" aria-labelledby="oag-own" class="oag-list">
                        {row(SIMPLE, m.simple, t.simpleSub, <Chip tone="ok">{m.agentOn}</Chip>, <KSparkle size={22} />)}
                        {boxes.map((box) => {
                            // The machine on its way: its line inside its own row, not under the list (owner 19.12).
                            const onItsWay = current === box.id && agentOnItsWay(status);
                            return row(
                                box.id,
                                boxName(box.id),
                                boxSub(box.id),
                                <>
                                    {box.id === advised && <Chip tone="ok">{m.advised}</Chip>}
                                    {current !== box.id ? (
                                        <span class="oag-ram">{tr.agentConnect.boxes.ram(sizeText(box.ramMb))}</span>
                                    ) : status?.phase === 'running' ? (
                                        <Chip tone="ok">{m.agentOn}</Chip>
                                    ) : (
                                        !onItsWay && <span class="oag-ram">{ownAgentLine(status!)}</span>
                                    )}
                                </>,
                                <KAgent size={22} />,
                                onItsWay && <AgentLoad status={status} />,
                            );
                        })}
                    </div>
                    {chosen !== SIMPLE && chosen !== current && (
                        <p class="oag-after">
                            <span class="oag-dot" aria-hidden="true" />
                            {t.background}
                        </p>
                    )}
                    {advice && chosen === 'light' && <p class="small oag-note">{advice}</p>}
                    <div class="oag-elsewhere">
                        <span class="oag-art is-green">
                            <KPlug size={22} />
                        </span>
                        <span class="oag-text">
                            <b>{t.elsewhereTitle}</b>
                            <span class="oag-sub">
                                {connected.length > 0 ? t.elsewhereOn(connected.map((link) => link.title).join(', ')) : t.elsewhereSub}
                            </span>
                        </span>
                        <Button size="sm" kind="dark" onClick={() => setConnecting(true)}>
                            {t.connect}
                        </Button>
                    </div>
                </section>
                <section aria-labelledby="oag-found">
                    <h2 class="oag-cap" id="oag-found">
                        {t.foundCap}
                    </h2>
                    <div class="oag-box">
                        {!list ? (
                            <SkeletonRows rows={2} icon label={tr.onbComputer.tools.looking} />
                        ) : list.length === 0 ? (
                            <p class="oag-none">{t.noneFound}</p>
                        ) : (
                            list.map((system) => {
                                const on = toolConnected(found.tools, system.id);
                                return (
                                    <div key={system.id} class="oag-tool">
                                        <span class="oag-tile">
                                            <ToolMark system={system} size={22} />
                                        </span>
                                        <span class="oag-text">
                                            <b>{system.title}</b>
                                            <span class="oag-sub">{on ? tr.onbComputer.tools.connected : tr.onbComputer.tools.found}</span>
                                        </span>
                                        <Button size="sm" onClick={() => setTools(true)}>
                                            {on ? t.toolSettings : t.toolOpen}
                                        </Button>
                                    </div>
                                );
                            })
                        )}
                    </div>
                    <p class="oag-say">
                        {t.sayLead}
                        <q>{t.sayExample}</q>
                    </p>
                </section>
            </div>
            {connecting && (
                <AgentConnectSheet
                    onClose={() => setConnecting(false)}
                    onConnected={() => {
                        notePick({ what: 'agent', picked: 'connected' });
                        links.reread();
                    }}
                />
            )}
            {tools && <ToolsWindow onChanged={found.reread} onClose={() => setTools(false)} />}
        </section>
    );
}
