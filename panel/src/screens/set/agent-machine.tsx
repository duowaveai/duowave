// The built-in agent's machine and rights on the page «Агент» (docs/plans/one-interface.md, stage 10, items 2 and 3;
// board `SetAgent`): how much of its RAM and its disk is taken, what it opened in the internet, its machine's log, and
// what it may do as a choice «Разрешать · Спрашивать · Никогда». A gateway without these routes answers 404: then the
// rows are not shown and the rights stay facts, as before.
//
// «Какая машина» (docs/plans/own-agent/light-box-build.md, stage 6): Hermes or the light agent. A tap on the other one
// opens what the switch means (the download, the four points of the light one) above its button; a machine downloaded
// but not chosen can be removed. With the light agent the commands row is «Разрешать», fixed, with its line (D1).

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import {
    AgentRight,
    OwnAgentLogKind,
    OwnAgentMachine,
    OwnAgentRights,
    OwnAgentRightsChange,
    OwnAgentStatus,
    api,
    can,
    problemOf,
} from '../../api';
import { formatNumber, tr } from '../../i18n';
import { KAgent, KGlobe } from '../../kit/icons';
import { Button, Note, Row, Section, Segments, SkeletonRows, Tile } from '../../kit/parts';
import { ask } from '../../ui/confirm';
import { Sheet } from '../../ui/sheet';
import { boxName, boxSize, boxSub, boxesOf, chosenBox, lightPoints, switchLines, useSmartModel } from '../agent-boxes';

/** «Какая машина»: the machines, the chosen one marked; the other one's switch with what it means before the button. */
export function BoxesSection({ status, onStatus }: { status: OwnAgentStatus; onStatus: (next: OwnAgentStatus) => void }) {
    const t = tr.agentConnect.boxes;
    const boxes = boxesOf(status);
    const chosen = chosenBox(status);
    // Choosing the machine and removing one take the right to give keys, as turning the agent on does.
    const mayChange = can('connectors.manage') && can('users.manage');
    const [want, setWant] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const smart = useSmartModel(boxes.some((box) => box.needsStrongModel));
    if (boxes.length < 2) return null;
    const act = (key: string, work: () => Promise<OwnAgentStatus>) => {
        setBusy(key);
        setProblem(null);
        void work()
            .then((next) => {
                onStatus(next);
                setWant(null);
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    const removeBox = async (id: string) => {
        if (!(await ask({ title: t.removeBoxTitle(boxName(id)), text: t.removeBoxText, ok: tr.agentConnect.own.remove, danger: true }))) return;
        act(`remove-${id}`, () => api.ownAgentRemove(true, id));
    };
    const wanted = boxes.find((box) => box.id === want && box.id !== chosen);
    return (
        <Section title={t.title} group>
            {boxes.map((box) => {
                const isChosen = box.id === chosen;
                const canPick = mayChange && !isChosen && box.available && busy === null;
                return (
                    <Row
                        key={box.id}
                        icon={
                            <Tile>
                                <KAgent size={16} />
                            </Tile>
                        }
                        title={boxName(box.id)}
                        sub={boxSub(box.id)}
                        value={isChosen ? t.chosen : box.available ? boxSize(box) : t.notReleased}
                        onClick={canPick ? () => setWant(want === box.id ? null : box.id) : undefined}
                        chevron={false}
                    />
                );
            })}
            {wanted && (
                <div class="k-set-agent-switch">
                    <ul class="k-set-agent-points">
                        {(wanted.needsStrongModel ? lightPoints(smart) : []).concat(switchLines(wanted)).map((line) => (
                            <li key={line}>{line}</li>
                        ))}
                    </ul>
                    <div class="k-set-agent-switch-tools">
                        <Button kind="dark" busy={busy === 'choose'} disabled={busy !== null} onClick={() => act('choose', () => api.ownAgentChoose(wanted.id))}>
                            {t.switchTo(boxName(wanted.id))}
                        </Button>
                        {wanted.downloaded && (
                            <Button kind="ghost" busy={busy === `remove-${wanted.id}`} disabled={busy !== null} onClick={() => void removeBox(wanted.id)}>
                                {t.removeBox(boxName(wanted.id))}
                            </Button>
                        )}
                    </div>
                </div>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </Section>
    );
}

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
 * One right with «Разрешать · Спрашивать · Никогда»: the agent's «Что ему можно» and «Что можно на экране» (screens/
 * touch.tsx). `only`: the choices offered (sending is «Спрашивать» or «Никогда»); `after`: a control beside them.
 */
export function RightRow({
    icon,
    title,
    sub,
    value,
    disabled,
    only,
    after,
    onChange,
}: {
    icon?: ComponentChildren;
    title: string;
    sub?: ComponentChildren;
    value: AgentRight;
    disabled?: boolean;
    only?: AgentRight[];
    after?: ComponentChildren;
    onChange: (next: AgentRight) => void;
}) {
    const t = tr.setAgent;
    const choices: Array<{ id: AgentRight; label: string }> = [
        { id: 'allow', label: t.allow },
        { id: 'ask', label: t.ask },
        { id: 'never', label: t.never },
    ];
    return (
        <div class={`k-row k-set-agent-right${sub ? ' is-top' : ''}`}>
            {icon && <Tile>{icon}</Tile>}
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                {sub && <span class="k-row-s">{sub}</span>}
            </span>
            <span class="k-row-end">
                <Segments<AgentRight>
                    role="group"
                    size="sm"
                    label={t.rightLabel(title)}
                    value={value}
                    onChange={(next) => !disabled && next !== value && onChange(next)}
                    items={choices.filter((choice) => !only || only.includes(choice.id)).map((choice) => ({ ...choice, disabled }))}
                />
                {after}
            </span>
        </div>
    );
}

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
    const asked = rights.asked.filter((host) => !rights.hosts.includes(host));
    return (
        <>
            <Section title={t.mayTitle} group>
            {rows.map((row) => {
                // The light agent works by commands only (D1): its commands row stays «Разрешать».
                const fixed = row.key === 'commands' && !!rights.commandsFixed;
                const sub = fixed ? t.rightCommandsFixed : row.sub;
                return (
                    <RightRow
                        key={row.key}
                        icon={icons[row.key]}
                        title={row.title}
                        sub={sub}
                        value={rights[row.key]}
                        disabled={!mayChange || fixed || busy !== null}
                        onChange={(value) => change(row.key, { [row.key]: value })}
                    />
                );
            })}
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
            {!mayChange && <p class="k-sub">{t.rightsNoRight}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

/** «Разрешено открывать»: the sites the person let the agent open for good; «Убрать» makes it ask again. */
export function AllowedSites({ rights, onRights }: { rights: OwnAgentRights; onRights: (next: OwnAgentRights) => void }) {
    const t = tr.setAgent;
    const mayChange = can('connectors.manage') && can('users.manage');
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    if (rights.hosts.length === 0) return null;
    const remove = (host: string) => {
        setBusy(host);
        setProblem(null);
        void api
            .setOwnAgentRights({ hosts: rights.hosts.filter((entry) => entry !== host) })
            .then(onRights)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(null));
    };
    return (
        <Section title={t.allowedTitle} group>
            {rights.hosts.map((host) => (
                <Row
                    key={host}
                    title={host}
                    compact
                    end={
                        <Button size="sm" kind="ghost" busy={busy === host} disabled={!mayChange || (busy !== null && busy !== host)} onClick={() => remove(host)}>
                            {t.removeHost}
                        </Button>
                    }
                />
            ))}
            {problem && <Note tone="danger">{problem}</Note>}
        </Section>
    );
}
