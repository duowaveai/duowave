// The built-in agent's machine and rights on the page «Агент» (docs/plans/one-interface.md, stage 10, items 2 and 3;
// board `SetAgent`): how much of its RAM and its disk is taken, what it opened in the internet, its machine's log, and
// what it may do as a choice «Разрешать · Спрашивать · Никогда». A gateway without these routes answers 404: then the
// rows are not shown and the rights stay facts, as before.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { AgentRight, OwnAgentLogKind, OwnAgentMachine, OwnAgentRights, OwnAgentRightsChange, api, can, problemOf } from '../../api';
import { formatNumber, tr } from '../../i18n';
import { KGlobe } from '../../kit/icons';
import { Button, Note, Row, Section, Segments, SkeletonRows, Tile } from '../../kit/parts';
import { Sheet } from '../../ui/sheet';

/** The machine's RAM and disk, read every 30 s while the page is open; null — not known (an older gateway). */
export function useAgentMachine(on: boolean): OwnAgentMachine | null {
    const [machine, setMachine] = useState<OwnAgentMachine | null>(null);
    useEffect(() => {
        if (!on) return;
        const abort = new AbortController();
        const read = () =>
            api
                .ownAgentMachine(abort.signal)
                .then(setMachine)
                .catch(() => !abort.signal.aborted && setMachine(null));
        void read();
        const timer = window.setInterval(() => void read(), 30_000);
        return () => {
            abort.abort();
            window.clearInterval(timer);
        };
    }, [on]);
    return machine;
}

const gb = (value: number) => formatNumber(Math.round(value * 10) / 10);

/** «ОЗУ 1,2 из 4 ГБ · память 3,4 из 8 ГБ»: RAM is «ОЗУ», the disk is «память» (the owner's words, 22.11). */
function machineValue(machine: OwnAgentMachine): string | null {
    const t = tr.setAgent;
    const parts: string[] = [];
    if (machine.memory) parts.push(t.machineRam(gb(machine.memory.usedMb / 1024), gb(machine.memory.totalMb / 1024)));
    if (machine.disk) parts.push(t.machineDisk(gb(machine.disk.usedGb), gb(machine.disk.totalGb)));
    return parts.length ? parts.join(' · ') : null;
}

/** The rows of «Его компьютер» the machine's routes give: RAM and disk, what it opened, its log. */
export function MachineRows({ machine, logIcon }: { machine: OwnAgentMachine | null; logIcon: ComponentChildren }) {
    const t = tr.setAgent;
    const [log, setLog] = useState<OwnAgentLogKind | null>(null);
    if (!machine) return null;
    const value = machine.running ? machineValue(machine) : t.machineStopped;
    return (
        <>
            {value && <Row icon={<Tile>{logIcon}</Tile>} title={t.machineTitle} sub={t.machineSub} value={value} compact />}
            <Row
                icon={
                    <Tile>
                        <KGlobe size={16} />
                    </Tile>
                }
                title={t.netLog}
                sub={t.netLogSub}
                onClick={() => setLog('net')}
            />
            <Row icon={<Tile>{logIcon}</Tile>} title={t.consoleLog} onClick={() => setLog('console')} />
            {log && <LogWindow kind={log} onClose={() => setLog(null)} />}
        </>
    );
}

/** The tail of a log of the machine in a window: the newest lines last, as in a terminal. */
function LogWindow({ kind, onClose }: { kind: OwnAgentLogKind; onClose: () => void }) {
    const t = tr.setAgent;
    const [lines, setLines] = useState<string[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const read = (signal?: AbortSignal) =>
        api
            .ownAgentLog(kind, 300, signal)
            .then((answer) => {
                setLines(answer.lines);
                setProblem(null);
            })
            .catch((error) => !signal?.aborted && setProblem(problemOf(error)));
    useEffect(() => {
        const abort = new AbortController();
        void read(abort.signal);
        return () => abort.abort();
    }, [kind]);
    return (
        <Sheet
            title={kind === 'net' ? t.netLog : t.consoleLog}
            about={kind === 'net' ? t.netLogSub : undefined}
            onClose={onClose}
            wide
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button onClick={() => void read()}>{t.logReload}</Button>
                </>
            }
        >
            {problem && <Note tone="danger">{problem}</Note>}
            {!lines && !problem && <SkeletonRows rows={4} label={t.logReading} />}
            {lines && lines.length === 0 && <p class="k-sub">{t.logEmpty}</p>}
            {lines && lines.length > 0 && <pre class="k-set-agent-log">{lines.join('\n')}</pre>}
        </Sheet>
    );
}

/** The agent's rights; null — the gateway has no such route (they stay facts). */
export function useAgentRights(on: boolean): [OwnAgentRights | null, (next: OwnAgentRights) => void] {
    const [rights, setRights] = useState<OwnAgentRights | null>(null);
    useEffect(() => {
        if (!on) return;
        const abort = new AbortController();
        void api
            .ownAgentRights(abort.signal)
            .then(setRights)
            .catch(() => !abort.signal.aborted && setRights(null));
        return () => abort.abort();
    }, [on]);
    return [rights, setRights];
}

type RightKey = 'sites' | 'commands' | 'purchases' | 'homeNetwork';

/**
 * «Что ему можно» as a choice: each right with «Разрешать · Спрашивать · Никогда» (and `extra` rows, the folders, under
 * them), then the sites it asked to open and the sites allowed by hand.
 */
export function RightsSection({
    rights,
    onRights,
    icons,
    extra,
}: {
    rights: OwnAgentRights;
    onRights: (next: OwnAgentRights) => void;
    icons: Record<RightKey, ComponentChildren>;
    extra?: ComponentChildren;
}) {
    const t = tr.setAgent;
    // Changing what the agent may do also changes what it may reach with its key: the right to give keys too.
    const mayChange = can('connectors.manage') && can('users.manage');
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const change = (what: string, next: OwnAgentRightsChange) => {
        setBusy(what);
        setProblem(null);
        void api
            .setOwnAgentRights(next)
            .then(onRights)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const rows: Array<{ key: RightKey; title: string; sub?: string }> = [
        { key: 'sites', title: t.rightSites },
        { key: 'commands', title: t.rightCommands },
        { key: 'purchases', title: t.rightPurchases, sub: t.rightPurchasesSub },
        { key: 'homeNetwork', title: t.rightHome },
    ];
    const choices = (): Array<{ id: AgentRight; label: string }> => [
        { id: 'allow', label: t.allow },
        { id: 'ask', label: t.ask },
        { id: 'never', label: t.never },
    ];
    const asked = rights.asked.filter((host) => !rights.hosts.includes(host));
    return (
        <>
            <Section title={t.mayTitle} group>
            {rows.map((row) => (
                <div key={row.key} class="k-row is-top k-set-agent-right">
                    <Tile>{icons[row.key]}</Tile>
                    <span class="k-row-main">
                        <span class="k-row-t">{row.title}</span>
                        {row.sub && <span class="k-row-s">{row.sub}</span>}
                    </span>
                    <span class="k-row-end">
                        <Segments<AgentRight>
                            role="group"
                            size="sm"
                            label={t.rightLabel(row.title)}
                            value={rights[row.key]}
                            onChange={(value) => mayChange && !busy && value !== rights[row.key] && change(row.key, { [row.key]: value })}
                            items={choices().map((choice) => ({ ...choice, disabled: !mayChange || busy !== null }))}
                        />
                    </span>
                </div>
            ))}
            {extra}
            </Section>
            {(rights.sites === 'ask' || rights.homeNetwork === 'ask') && asked.length > 0 && (
                <Section title={t.askedTitle}>
                    {asked.slice(0, 8).map((host) => (
                        <Row
                            key={host}
                            title={host}
                            compact
                            end={
                                <Button size="sm" busy={busy === host} disabled={!mayChange || (busy !== null && busy !== host)} onClick={() => change(host, { hosts: [...rights.hosts, host] })}>
                                    {t.allowHost}
                                </Button>
                            }
                        />
                    ))}
                </Section>
            )}
            {rights.hosts.length > 0 && (
                <Section title={t.allowedTitle}>
                    {rights.hosts.map((host) => (
                        <Row
                            key={host}
                            title={host}
                            compact
                            end={
                                <Button size="sm" kind="ghost" busy={busy === `-${host}`} disabled={!mayChange || (busy !== null && busy !== `-${host}`)} onClick={() => change(`-${host}`, { hosts: rights.hosts.filter((entry) => entry !== host) })}>
                                    {t.removeHost}
                                </Button>
                            }
                        />
                    ))}
                </Section>
            )}
            {!mayChange && <p class="k-sub">{t.rightsNoRight}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}
