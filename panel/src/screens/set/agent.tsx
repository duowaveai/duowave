// «Агент» (docs/plans/one-interface.md, stage 7; board `SetAgent`): the built-in agent («Агент», Hermes in its own Linux
// machine; docs/plans/own-agent/home-agent.md, agent-on-windows-linux.md) and an own agent connected by address and key. The state card
// on top turns it on and off and says where it is; «Повторить» after three failures. In sight are the projects it works in
// («Рабочие папки») and what it may do, the files of the home it sees among it: two different pages of folders; which agent
// it is, who takes a task first, the skills, its machine and «Удалить агента», which asks twice (the machine, then its
// notes), are in «Дополнительно» (docs/plans/settings-simple.md). What it may do is a choice where the gateway has the rights (stage 10, item 3), else facts
// (the owner's answer 3); the machine's RAM, disk, what it opened and its log show where the gateway gives them (item 2).
// A computer that lacks something for the machine shows its steps first (`setup`: WSL on Windows, the right to KVM on
// Linux); where there is none, and with an older gateway, the page offers to connect an own agent. «Какая машина» — Hermes or the
// light agent (docs/plans/own-agent/light-box-build.md, stage 6) — is the first part of the fold.

import type { JSX } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { AgentLinkView, OwnAgentStatus, SetView, api, can, problemOf } from '../../api';
import { tr } from '../../i18n';
import { KAgent, KComputer, KFile, KFolder, KGlobe, KModel, KPlug, KSparkle } from '../../kit/icons';
import { More } from '../../kit/more';
import { Button, Progress, Row, Section, SkeletonRows, StatusDot, Tile, type Tone } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { ask } from '../../ui/confirm';
import { MoreMenu, type SheetMenuItem } from '../../ui/sheet';
import { AgentConnectSheet, ownAgentLine, ownAgentNeeds, useAgentLinks, useOwnAgent } from '../agent-connect';
import { AgentLinkWindow, ConnectionTile, CopyBlock, Problem } from '../connectors';
import { HowExample } from '../how-example';
import { connectedApart, ownAgentMoving, ownAgentPercent, ownAgentPlace, ownAgentShown } from '../own-agent-model';
import { useWorkSystems } from '../work-folders';
import { AllowedSites, BoxesSection, MachineRows, RightsSection, useAgentMachine, useAgentRights } from './agent-machine';
import { SkillsSection } from './agent-skills';
import { TakersSection } from './agent-takers';
import { SetPage } from './page';
import '../../kit/areas/set-agent.css';

// Two icons of the board the kit has no part for: the terminal and the house.
const icon = (children: JSX.Element) => (
    <svg aria-hidden="true" width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
        {children}
    </svg>
);
const terminal = () =>
    icon(
        <>
            <rect x="3" y="5" width="18" height="14" rx="2" />
            <path d="M7 10l3 2.5L7 15M12.5 15H17" />
        </>,
    );
const house = () => icon(<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1v-8z" />);

/** The state in words for the card: tone and text. */
function chipOf(status: OwnAgentStatus): { tone: Tone; text: string } {
    const t = tr.setAgent;
    if (!status.supported) return { tone: 'off', text: status.setup?.length ? t.setupChip : t.notHere };
    if (status.phase === 'failed') return { tone: 'danger', text: t.failed };
    if (status.phase === 'running' && status.on) return { tone: 'ok', text: ownAgentLine(status) };
    if (ownAgentMoving(status)) return { tone: 'run', text: ownAgentLine(status) };
    return { tone: 'off', text: ownAgentLine(status) };
}

function Chip({ tone, children }: { tone: Tone; children: string }) {
    return (
        <span class={`k-set-agent-chip is-${tone}`} role="status">
            <StatusDot tone={tone} />
            {children}
        </span>
    );
}

export function AgentPage() {
    const t = tr.setAgent;
    const own = tr.agentConnect.own;
    const panel = usePanel();
    const read = useOwnAgent();
    const agents = useAgentLinks();
    const systems = useWorkSystems(can('settings.edit'));
    const mayManage = can('connectors.manage');
    // Turning it on, off and away makes or drops its key to DuoWave: the right to give keys, as connecting an agent.
    const mayLink = can('users.manage');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [connecting, setConnecting] = useState(false);
    const [opened, setOpened] = useState<string | null>(null);
    // The home's sets as «Наборы» read them: «Скиллы» names the set of a skill and rereads when one switches.
    const [sets, setSets] = useState<SetView[]>([]);
    // «Наборы» moved to «Мои» (docs/plans/simpler-hub.md, stage 3): the page reads them only to name a skill's set.
    useEffect(() => {
        if (!can('settings.edit')) return;
        const abort = new AbortController();
        api.sets()
            .then((read) => !abort.signal.aborted && setSets(read.sets))
            .catch(() => undefined);
        return () => abort.abort();
    }, [panel.version]);
    const status = read.status;
    // The machine's RAM, disk and logs, and the rights as a choice (stage 10, items 2 and 3): only where the gateway has them.
    const machineOn = mayManage && read.known && !!status && ownAgentShown(status);
    const machine = useAgentMachine(machineOn);
    const [rights, setRights] = useAgentRights(machineOn);
    // Which of the home's files it sees: a right, beside the others. Its projects are another page (`projects` below).
    const files = (
        <Row
            icon={
                <Tile>
                    <KFile size={16} />
                </Tile>
            }
            title={t.folders}
            sub={t.foldersSub}
            onClick={() => panel.go('folders')}
        />
    );

    // `#/settings/agent/connect` opens «Подключить агента».
    useEffect(() => {
        const asked = panel.openConnector;
        if (!asked) return;
        if (asked === 'connect' && mayLink) setConnecting(true);
        panel.connectorOpened();
    }, [panel.openConnector]);

    /** An action of the built-in agent: the gateway's answer is its new state at once. «Удалить» takes its link too. */
    const act = async (key: string, work: () => Promise<OwnAgentStatus>) => {
        setBusy(key);
        setError(null);
        try {
            read.set(await work());
            agents.reread();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const remove = async () => {
        if (!(await ask({ title: own.removeTitle, text: own.removeText, ok: own.remove, danger: true }))) return;
        // The second question is about the agent's notes: «Оставить заметки», Esc and a press beside keep them.
        const dropNotes = await ask({ title: own.notesTitle, text: own.notesText, ok: own.notesDrop, cancel: own.notesKeep, danger: true });
        await act('remove', () => api.ownAgentRemove(!dropNotes));
    };

    const here = !!status?.supported;
    const onSpeaker = panel.health?.placement?.role === 'station';
    const steps = status?.setup ?? [];
    const place = status && here ? ownAgentPlace(status) : null;
    const shown = status ? ownAgentShown(status) : false;
    const failed = status?.phase === 'failed';
    const working = status?.phase === 'running' && status.on;
    const moving = status ? ownAgentMoving(status) : false;
    const percent = status ? ownAgentPercent(status) : null;
    const removable = here && (!!status?.link || shown);
    const waiting = busy !== null;
    const builtIn = (agents.links ?? []).find((link) => link.own || link.id === status?.link);
    const others = connectedApart(agents.links ?? [], status).filter((link) => link !== builtIn);
    const openedLink = (agents.links ?? []).find((link) => link.id === opened);

    // The card's buttons: one main, «Выключить» of a paused one behind «⋯». «Удалить агента» is at the end of the fold.
    let main: JSX.Element | null = null;
    const menu: SheetMenuItem[] = [];
    if (status && here && mayLink) {
        if (failed && status.paused) {
            main = (
                <Button kind="dark" busy={busy === 'retry'} disabled={waiting} onClick={() => void act('retry', api.ownAgentRetry)}>
                    {own.retry}
                </Button>
            );
            if (status.on) menu.push({ label: own.turnOff, disabled: waiting, act: () => void act('off', api.ownAgentOff) });
        } else if (status.on && (working || moving || failed)) {
            // Downloading and starting can be stopped too: «Выключить» stops the download.
            main = (
                <Button busy={busy === 'off'} disabled={waiting} onClick={() => void act('off', api.ownAgentOff)}>
                    {own.turnOff}
                </Button>
            );
        } else if (!status.on && status.phase === 'off') {
            main = (
                <Button kind="dark" busy={busy === 'on'} disabled={waiting} onClick={() => void act('on', api.ownAgentOn)}>
                    {t.turnOn}
                </Button>
            );
        }
    }

    // On a speaker the full agent never fits: the row about a Turbo says it, no chip and no line do.
    const chip = status && (here || !onSpeaker) ? chipOf(status) : null;
    const note = !mayManage
        ? t.noRight
        : read.gone
          ? t.ownOnly
          : status && !here
            ? // The steps below say it themselves, and so does the row about a Turbo.
              steps.length > 0 || onSpeaker
                ? null
                : (status.whyNot ?? t.notHereNote)
            : place
              ? own[place]
              : null;
    const needs = status && here && !shown ? ownAgentNeeds(status) : null;

    // «Рабочие папки»: the projects on this computer. A hub on a speaker has none.
    const projects = can('settings.edit') && !onSpeaker && (
        <Section label={tr.router.foldersTitle} group>
            <Row
                icon={
                    <Tile>
                        <KFolder size={16} />
                    </Tile>
                }
                title={tr.router.foldersTitle}
                sub={t.workFoldersSub}
                onClick={() => panel.go('tasks', 'folders', undefined, { from: 'agent' })}
            />
        </Section>
    );

    const needsTurbo = (
        <Section label={tr.setPages.agentNeedsTurbo} group>
            <Row
                icon={
                    <Tile>
                        <KComputer size={16} />
                    </Tile>
                }
                title={tr.setPages.agentNeedsTurbo}
                sub={tr.setPages.agentNeedsTurboSub}
                end={<Button onClick={() => panel.go('settings', 'devices', 'add')}>{tr.setPages.agentConnect}</Button>}
            />
        </Section>
    );

    // «Скиллы» with «Виды ответов»: a page of its own behind the row in the fold, `#/settings/agent/skills`.
    if (panel.link.item === 'skills' && can('settings.edit'))
        return (
            <SetPage id="agent" title={t.skillsTitle} lead={tr.setPages.skillsSub}>
                <SkillsSection sets={sets} />
            </SetPage>
        );

    return (
        <div class="k-page">
            <div class="k-set-agent-top">
                <div class="k-set-agent-head">
                    <Tile size="lg">
                        <KAgent size={22} />
                    </Tile>
                    <div class="k-set-agent-head-main">
                        <h1 class="k-h1">{tr.one.pages.agent.title}</h1>
                        {chip && <Chip tone={chip.tone}>{chip.text}</Chip>}
                    </div>
                    {(main || menu.length > 0) && (
                        <div class="k-set-agent-head-tools">
                            {main}
                            {menu.length > 0 && <MoreMenu title={tr.one.pages.agent.title} items={menu} />}
                        </div>
                    )}
                    {status && here && (percent !== null || (failed && status.error) || (failed && status.on && !status.paused)) && (
                        <div class="k-set-agent-head-wide">
                            {percent !== null && <Progress value={percent} label={own.progressLabel} />}
                            {failed && status.error && chip?.text !== status.error && <p class="k-set-agent-note is-error">{status.error}</p>}
                            {failed && status.on && !status.paused && <p class="k-set-agent-note">{own.retrySoon}</p>}
                        </div>
                    )}
                </div>
                {note && <p class="k-set-agent-note">{note}</p>}
                {needs && <p class="k-set-agent-note">{needs}</p>}
            </div>
            {mayManage && steps.length > 0 && (
                <Section title={t.setupTitle} group>
                    {steps.map((step) => (
                        <Row
                            key={step.id}
                            title={step.text}
                            sub={step.command && <CopyBlock text={step.command} label={t.setupCommand} rows={1} />}
                            end={
                                step.button && mayLink ? (
                                    <Button
                                        kind="dark"
                                        busy={step.running || busy === step.id}
                                        disabled={waiting || steps.some((other) => other.running)}
                                        onClick={() => void act(step.id, () => api.ownAgentSetup(step.id))}
                                    >
                                        {step.running ? t.setupRunning : step.button}
                                    </Button>
                                ) : undefined
                            }
                            top
                        />
                    ))}
                </Section>
            )}
            {/* Without a machine of its own here, who takes the tasks is the page itself, not a detail. */}
            {mayManage && read.known && !here && <TakersSection links={agents.links} onLinks={agents.reread} none={onSpeaker ? needsTurbo : undefined} />}
            <HowExample kind="agent" />
            <Problem text={error} />
            {projects}
            {mayManage && !read.known && <SkeletonRows rows={3} icon label={t.reading} />}

            {mayManage &&
                read.known &&
                here &&
                (rights ? (
                    <RightsSection
                        rights={rights}
                        onRights={setRights}
                        icons={{ sites: <KGlobe size={16} />, commands: terminal(), purchases: <KPlug size={16} />, homeNetwork: house() }}
                        extra={files}
                    />
                ) : (
                    <Section title={t.mayTitle} group>
                        <Row icon={<Tile><KGlobe size={16} /></Tile>} title={t.factSites} sub={t.factSitesSub} />
                        <Row icon={<Tile>{terminal()}</Tile>} title={t.factCommands} sub={t.factCommandsSub} />
                        <Row icon={<Tile>{house()}</Tile>} title={t.factHome} sub={t.factHomeSub} />
                        {files}
                    </Section>
                ))}

            {read.known && (mayManage || can('settings.edit')) && (
                <More id="agent" inside={here ? tr.setPages.moreAgent : tr.setPages.moreAgentNone}>
                    {mayManage && here && status && (
                        <BoxesSection
                            status={status}
                            onStatus={(next) => {
                                read.set(next);
                                agents.reread();
                                // The rights row of commands follows the machine.
                                void api.ownAgentRights().then(setRights).catch(() => undefined);
                            }}
                        />
                    )}
                    {mayManage && here && <TakersSection links={agents.links} onLinks={agents.reread} />}
                    {mayManage && (
                        <Section title={t.ownTitle} group>
                            {others.map((link: AgentLinkView) => (
                                <Row
                                    key={link.id}
                                    icon={<ConnectionTile icon="agent" title={link.title} />}
                                    title={link.title}
                                    sub={link.address}
                                    value={link.home ? tr.connectors.atHome : tr.connectors.viaInternet}
                                    onClick={() => setOpened(link.id)}
                                />
                            ))}
                            <Row
                                icon={<Tile><KPlug size={16} /></Tile>}
                                title={t.connectOwn}
                                sub={t.connectOwnSub}
                                end={
                                    mayLink ? (
                                        <Button disabled={waiting} onClick={() => setConnecting(true)}>
                                            {t.connect}
                                        </Button>
                                    ) : undefined
                                }
                            />
                        </Section>
                    )}
                    {can('settings.edit') && (
                        <Section title={tr.setPages.agentCan} group>
                            <Row
                                icon={<Tile><KSparkle size={16} /></Tile>}
                                title={t.skillsTitle}
                                sub={tr.setPages.skillsSub}
                                onClick={() => panel.openItem('settings', 'agent', 'skills')}
                            />
                        </Section>
                    )}
                    {mayManage && here && rights && <AllowedSites rights={rights} onRights={setRights} />}
                    {mayManage && here && (
                        <Section title={t.computerTitle} group>
                            <Row
                                icon={<Tile><KModel size={16} /></Tile>}
                                title={tr.one.pages.thinking.title}
                                value={t.modelSame}
                                compact
                                onClick={() => panel.go('settings', 'thinking')}
                            />
                            <MachineRows machine={machine} logIcon={terminal()} />
                        </Section>
                    )}
                    {removable && mayLink && (
                        <button type="button" class="k-set-agent-remove" disabled={waiting} onClick={() => void remove()}>
                            {t.removeAgent}
                        </button>
                    )}
                </More>
            )}

            {connecting && <AgentConnectSheet onClose={() => setConnecting(false)} onConnected={agents.reread} />}
            {openedLink && (
                <AgentLinkWindow
                    link={openedLink}
                    system={systems.systems?.find((entry) => entry.id === openedLink.system)}
                    setup={systems.setup}
                    onAssigned={systems.setSetup}
                    onClose={() => setOpened(null)}
                    onChanged={agents.reread}
                />
            )}
        </div>
    );
}
