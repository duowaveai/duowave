// One onboarding → «Ещё можно» → the agent's window (docs/plans/simpler-hub.md, decisions 26 and 37). It opens over the
// onboarding from the agent's card. The simple agent is built into the hub and is always on as the backup. On a Mac in
// the app the light agent and Hermes stand under it, each with its RAM; nothing downloads until «Установить», which
// runs today's `ownAgentChoose` and `ownAgentOn`, and the steps go on while it downloads. The advice comes from the
// machine's tier and the chosen thinking: on a strong computer Hermes, on the others the light agent, which needs
// little RAM and a strong thinking model. An agent that already runs elsewhere is connected in the window of
// screens/agent-connect.tsx, stacked over this one.

import { useState } from 'preact/hooks';

import { type AgentLinkView, type MachineView, type OwnAgentBox, api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { KAgent, KPlug, KSparkle } from '../../kit/icons';
import { Button, Chip, Note, Progress, Row, Section, State, Tile } from '../../kit/parts';
import { sizeText } from '../../ui/needs';
import { Sheet } from '../../ui/sheet';
import { AgentConnectSheet, type OwnAgentRead, ownAgentLine } from '../agent-connect';
import { boxName, boxSub, boxesOf, chosenBox, useSmartModel } from '../agent-boxes';
import { connectedApart, ownAgentInFirstSteps, ownAgentPercent } from '../own-agent-model';
import { notePick } from './record';

/** The machine advised here: Hermes on a strong computer, the light agent on the others, when it is out. */
export function advisedBox(boxes: OwnAgentBox[], tier: 'strong' | 'normal' | 'weak' | null): string | null {
    const out = boxes.filter((box) => box.available);
    if (out.length === 0) return null;
    const light = out.find((box) => box.id === 'light');
    const hermes = out.find((box) => box.id === 'hermes');
    if (tier === 'strong' && hermes) return hermes.id;
    return (light ?? hermes ?? out[0]).id;
}

/** The agent's card is done: an own machine is on, or an agent that runs elsewhere is connected. */
export function agentDone(own: OwnAgentRead, links: AgentLinkView[] | null): boolean {
    return !!own.status?.on || connectedApart(links ?? [], own.status).length > 0;
}

export function AgentWindow({ machine, own, onLinked, onClose }: { machine: MachineView | null; own: OwnAgentRead; onLinked: () => void; onClose: () => void }) {
    const t = tr.onbHub.more;
    const { status, set } = own;
    const boxes = ownAgentInFirstSteps(status) ? boxesOf(status).filter((box) => box.available) : [];
    const tier = machine?.kind === 'computer' ? machine.tier : null;
    const advised = advisedBox(boxes, tier);
    const smart = useSmartModel(advised === 'light');
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [connecting, setConnecting] = useState(false);
    const current = status?.on ? chosenBox(status) : null;
    const percent = status ? ownAgentPercent(status) : null;
    const install = async (chosen: string) => {
        setBusy(chosen);
        setProblem(null);
        try {
            if (status && chosen !== chosenBox(status)) await api.ownAgentChoose(chosen);
            set(await api.ownAgentOn());
            notePick({ what: 'agent', advised: advised ?? undefined, picked: chosen });
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const advice = advised === 'light' ? (smart ? t.lightAdvice(smart.model) : t.lightAdviceNone) : advised === 'hermes' ? t.hermesAdvice : null;
    return (
        <>
            <Sheet
                title={t.agentTitle}
                about={t.agentLead}
                icon={<KAgent size={20} />}
                onClose={onClose}
                footer={
                    <Button kind="dark" onClick={onClose}>
                        {t.done}
                    </Button>
                }
            >
                <Section group>
                    <Row
                        icon={
                            <Tile>
                                <KSparkle size={16} />
                            </Tile>
                        }
                        title={t.simple}
                        sub={t.simpleSub}
                        end={<State tone="ok">{t.installed}</State>}
                    />
                    {boxes.map((box) => (
                        <Row
                            key={box.id}
                            icon={
                                <Tile>
                                    <KAgent size={16} />
                                </Tile>
                            }
                            title={
                                <>
                                    {boxName(box.id)} {box.id === advised && <Chip tone="ok">{t.advised}</Chip>}
                                </>
                            }
                            sub={`${boxSub(box.id)} ${t.ramTakes(sizeText(box.ramMb))}.`}
                            end={
                                current === box.id ? (
                                    <State tone="ok">{status?.phase === 'running' ? t.installed : ownAgentLine(status!)}</State>
                                ) : (
                                    <Button size="sm" kind={box.id === advised && !current ? 'dark' : 'plain'} busy={busy === box.id} disabled={busy !== null} onClick={() => void install(box.id)}>
                                        {t.install}
                                    </Button>
                                )
                            }
                        />
                    ))}
                </Section>
                {percent !== null && <Progress value={percent} label={tr.agentConnect.own.progressLabel} />}
                {advice && !current && <Note>{advice}</Note>}
                {problem && <Note tone="danger">{problem}</Note>}
                <Section group>
                    <Row
                        icon={
                            <Tile>
                                <KPlug size={16} />
                            </Tile>
                        }
                        title={t.agentConnect}
                        onClick={() => setConnecting(true)}
                    />
                </Section>
            </Sheet>
            {connecting && (
                <AgentConnectSheet
                    onClose={() => setConnecting(false)}
                    onConnected={() => {
                        notePick({ what: 'agent', picked: 'connected' });
                        onLinked();
                    }}
                />
            )}
        </>
    );
}
