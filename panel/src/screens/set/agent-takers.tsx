// «Кто берёт задачи» on the page «Агент» (docs/plans/agent-first.md, §4): the agents a task with no agent named goes to,
// first first. The first ready one takes it; one away is passed over. «Выше» moves an agent up; the simple agent is
// always last and is switched on and off here. `none` stands above when no full agent is among them. An older gateway answers 404: the section is not shown.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { AgentLinkView, ListedAgent, api, can, problemOf } from '../../api';
import { tr } from '../../i18n';
import { Button, Row, RowGroup, Section, StatusDot, Toggle } from '../../kit/parts';
import { Problem } from '../connectors';

export function TakersSection({ links, onLinks, none }: { links: AgentLinkView[] | null; onLinks: () => void; none?: ComponentChildren }) {
    const t = tr.setAgent;
    const mayOrder = can('settings.edit');
    // Switching the simple agent makes or drops its key: the right to give keys, as connecting an agent.
    const mayLink = can('users.manage') && can('connectors.manage');
    const [agents, setAgents] = useState<ListedAgent[] | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const reread = (signal?: AbortSignal) =>
        api.takers(signal)
            .then((read) => !signal?.aborted && setAgents(read.agents))
            .catch(() => !signal?.aborted && setAgents(null));
    // The list follows the connections: an agent put in or out, the simple agent on or off.
    const known = (links ?? []).map((link) => `${link.id}:${link.takes ? 1 : 0}`).join(',');
    useEffect(() => {
        const abort = new AbortController();
        void reread(abort.signal);
        return () => abort.abort();
    }, [known]);
    if (!agents) return null;
    const act = async (key: string, work: () => Promise<void>) => {
        setBusy(key);
        setError(null);
        try {
            await work();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const up = (index: number) =>
        act(agents[index].id, async () => {
            const order = agents.filter((agent) => agent.kind !== 'simple').map((agent) => agent.id);
            [order[index - 1], order[index]] = [order[index], order[index - 1]];
            setAgents((await api.setTakersOrder(order)).agents);
        });
    const simpleOn = (links ?? []).some((link) => link.kind === 'simple');
    const switchSimple = (on: boolean) =>
        act('simple', async () => {
            await api.setSimpleAgent(on);
            onLinks();
            await reread();
        });
    const kindOf = (agent: ListedAgent): string =>
        ({ box: t.takerBox, turbo: t.takerTurbo, linked: t.takerLinked, simple: t.takerSimpleSub })[agent.kind];
    const others = agents.filter((agent) => agent.kind !== 'simple');
    return (
        <>
            {!agents.some((agent) => agent.kind === 'box' || agent.kind === 'turbo') && none}
            <Section title={t.takersTitle}>
                <p class="k-sub">{t.takersNote}</p>
                <RowGroup>
                    {others.map((agent, index) => (
                        <Row
                            key={agent.id}
                            title={`${index + 1}. ${agent.title}`}
                            sub={kindOf(agent)}
                            value={
                                <span class="k-set-agent-taker-state">
                                    <StatusDot tone={agent.ready ? 'ok' : 'off'} />
                                    {agent.ready ? t.takerReady : t.takerAway}
                                </span>
                            }
                            end={
                                mayOrder && index > 0 ? (
                                    <Button disabled={busy !== null} size="sm" busy={busy === agent.id} aria-label={t.takerUpLabel(agent.title)} onClick={() => void up(index)}>
                                        {t.takerUp}
                                    </Button>
                                ) : undefined
                            }
                        />
                    ))}
                    <Row
                        title={others.length > 0 && simpleOn ? `${others.length + 1}. ${t.takerSimple}` : t.takerSimple}
                        sub={simpleOn ? t.takerSimpleSub : t.takerSimpleOff}
                        end={
                            mayLink ? (
                                <Toggle checked={simpleOn} label={t.takerSimple} busy={busy === 'simple'} onChange={(on) => void switchSimple(on)} />
                            ) : undefined
                        }
                    />
                </RowGroup>
                <Problem text={error} />
            </Section>
        </>
    );
}
