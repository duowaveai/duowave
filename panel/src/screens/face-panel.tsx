// The character's panel (docs/plans/one-interface.md, stage 4; boards `PcFace`, `PcQuestions`, `PhFace`): it opens by the
// face on top. The head: the DiVi, its name and its state. The tabs:
// - «Работы» — «Ждёт вас», «Идёт», «Готово сегодня» (screens/now.tsx `NowList`), and «Настроить персонажа» under them;
// - «Доступ» (the board's «Что можно», renamed by the owner on 30.11) — what the character may use and what the agent
//   may do. The agent's rights are facts until they become a choice (answer 3 of the plan,
//   docs/plans/one-interface-later.md, item 1);
// - «История» — the recent works, each opens its full page `#/works/<id>`; starting a work and the work folders;
// - «Персонаж» — the short setup of the character inline (screens/persona-quick.tsx), the same as its window.
// The tabs are icons with their names on pointing (owner 01.12, as Muse draws them). The panel slides in from the right
// over every place, the rest dimmed: it never pushes the chat aside (owner 01.12). On a phone it stands between the face
// and the dock.

import { useEffect, useState } from 'preact/hooks';

import { api, ApiError, can, type AgentLinkView, type OwnAgentStatus } from '../api';
import { closeFace, openPersona, setFaceTab, useFace, useFaceName, type FaceTab } from '../face/state';
import { tr } from '../i18n';
import { Drawer } from '../kit/frame';
import { KAgent, KCharacter, KClose, KCode, KFolder, KGlobe, KHistory, KList, KLock, KMemory, KPlug, KShield, KShieldCheck } from '../kit/icons';
import { IconButton, Row, RowGroup, Section, Segments, State, Tile, type Tone } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { micOn, onMic } from '../voice/mic';
import { useMicHeld } from '../voice/phrases';
import { NowList } from './now';
import { PersonaSetup } from './persona-quick';
import { RecentWorks, StartWork } from './works';
import { CharacterMark } from '../face/mark';
import '../kit/areas/face.css';

/** Whether the panel's microphone listens now. */
function useListening(): boolean {
    const [on, setOn] = useState(micOn);
    useEffect(() => onMic(setOn), []);
    return on;
}

/** The character's state under its name: listening, the microphone held, no link with the home. */
function useFaceState(): { tone: Tone; words: string } {
    const panel = usePanel();
    const listening = useListening();
    const held = useMicHeld();
    if (panel.offline) return { tone: 'danger', words: tr.face.offline };
    if (held) return { tone: 'warn', words: tr.shell.micHeld };
    return { tone: listening ? 'run' : 'ok', words: tr.face.listening };
}

export function FacePanel() {
    const face = useFace();
    const panel = usePanel();
    const name = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    const state = useFaceState();
    const listening = useListening();
    const one = tr.one;
    return (
        <Drawer label={one.facePanel(name)} onClose={closeFace}>
            <div class="k-face-head">
                <CharacterMark size={56} live listening={listening} />
                <div class="k-face-head-main">
                    <h2 class="k-face-head-name">{name}</h2>
                    <State tone={state.tone}>{state.words}</State>
                </div>
                <IconButton label={one.closePanel} icon={KClose} onClick={closeFace} />
            </div>
            {/* The panel scrolls: the tabs keep their height instead of shrinking with it. */}
            <div class="k-face-tabs">
                <Segments<FaceTab>
                    fill
                    label={one.faceTabs}
                    value={face.tab}
                    onChange={setFaceTab}
                    items={[
                        { id: 'works', label: <KList size={20} />, aria: one.tabWorks, hint: one.tabWorks },
                        { id: 'can', label: <KShieldCheck size={20} />, aria: one.tabCan, hint: one.tabCan },
                        { id: 'history', label: <KHistory size={20} />, aria: one.tabHistory, hint: one.tabHistory },
                        { id: 'persona', label: <KCharacter size={20} />, aria: one.tabPersona, hint: one.tabPersona },
                    ]}
                />
            </div>
            <div class="k-face-tab" role="tabpanel" aria-label={tabTitle(face.tab)}>
                {face.tab === 'works' && (
                    <>
                        <NowList />
                        <button type="button" class="k-face-quiet" onClick={openPersona}>
                            {tr.face.setup}
                        </button>
                    </>
                )}
                {face.tab === 'can' && <FaceCan name={name} />}
                {face.tab === 'history' && <FaceHistory />}
                {face.tab === 'persona' && <PersonaSetup inline />}
            </div>
        </Drawer>
    );
}

function tabTitle(tab: FaceTab): string {
    const one = tr.one;
    return tab === 'works' ? one.tabWorks : tab === 'can' ? one.tabCan : tab === 'history' ? one.tabHistory : one.tabPersona;
}

// ─── «История» ────────────────────────────────────────────────

/** The recent works, each opens its own page; then how to start a work and the work folders. */
function FaceHistory() {
    return (
        <div class="k-face-works">
            <RecentWorks />
            <StartWork />
        </div>
    );
}

// ─── «Доступ» ──────────────────────────────────────────────

/** The built-in agent on a Mac and the agents connected by their address: read by who sets up the connections. */
function useAgents(): { status: OwnAgentStatus | null; links: AgentLinkView[] | null; known: boolean } {
    const panel = usePanel();
    const may = can('connectors.manage');
    const [status, setStatus] = useState<OwnAgentStatus | null>(null);
    const [links, setLinks] = useState<AgentLinkView[] | null>(null);
    const [known, setKnown] = useState(!may);
    usePoll({
        on: may,
        version: panel.version,
        settle: 2000,
        read: (signal) =>
            Promise.all([
                api.ownAgent(signal).then(
                    (fresh) => !signal.aborted && setStatus(fresh),
                    // An older gateway without the built-in agent answers 404: nothing to show of it.
                    (error) => !signal.aborted && error instanceof ApiError && error.status === 404 && setStatus(null),
                ),
                api.agentLinks(signal).then(
                    (answer) => !signal.aborted && setLinks(answer.links),
                    () => undefined,
                ),
            ]).finally(() => !signal.aborted && setKnown(true)),
    });
    return { status, links, known };
}

/** The agent's state in words: works on this Mac, off, starting, did not start. */
function agentState(status: OwnAgentStatus): { tone: Tone; words: string } {
    const t = tr.face;
    if (status.phase === 'running' && status.on) return { tone: 'ok', words: t.agentRuns };
    if (status.phase === 'failed') return { tone: 'danger', words: t.agentFailed };
    if (['downloading', 'unpacking', 'starting'].includes(status.phase) || (status.phase === 'off' && status.on)) return { tone: 'run', words: t.agentStarting };
    return { tone: 'off', words: t.agentOff };
}

/**
 * «Доступ»: what the character uses (its connections, its memory, what leaves the home — each opens its page), and
 * what the agent may do. The agent's rights are fixed today: the internet is open to it (every site goes into its
 * log), its commands wait for a yes, the home network is closed to it (own_agent/proxy.rs, own_agent/config.rs), and
 * it sees two folders of the home. They stand as facts until the choice is built (stage 10 of the plan).
 */
function FaceCan({ name }: { name: string }) {
    const t = tr.face;
    const panel = usePanel();
    const { status, links, known } = useAgents();
    const pages = tr.one.pages;
    // A page of the settings takes the screen: the panel closes.
    const settings = (page: string) => () => {
        closeFace();
        panel.go('settings', page);
    };
    const uses = can('connectors.view') || can('memory.view') || can('journal.view');
    const others = (links ?? []).filter((link) => !link.own);
    const builtin = !!status?.supported;
    const state = status ? agentState(status) : null;
    return (
        <div class="k-face-works">
            {uses && (
                <Section title={name}>
                    <RowGroup>
                        {can('connectors.view') && (
                            <Row icon={<Tile><KPlug size={18} /></Tile>} title={pages.connections.title} sub={t.canConnections} onClick={settings('connections')} />
                        )}
                        {can('memory.view') && <Row icon={<Tile><KMemory size={18} /></Tile>} title={pages.memory.title} sub={t.canMemory} onClick={settings('memory')} />}
                        {(can('connectors.view') || can('journal.view')) && (
                            <Row icon={<Tile><KShield size={18} /></Tile>} title={pages.privacy.title} sub={t.canPrivacy} onClick={settings('privacy')} />
                        )}
                    </RowGroup>
                </Section>
            )}
            {known && builtin && status && state && (
                <Section title={t.agentTitle}>
                    <RowGroup>
                        <Row
                            icon={<Tile><KAgent size={18} /></Tile>}
                            title={t.agentName}
                            value={<State tone={state.tone}>{state.words}</State>}
                            onClick={can('connectors.view') ? settings('agent') : undefined}
                        />
                        <Row icon={<Tile><KGlobe size={18} /></Tile>} title={t.factSites} sub={t.factSitesSub} />
                        <Row icon={<Tile><KCode size={18} /></Tile>} title={t.factCommands} sub={t.factCommandsSub} />
                        <Row icon={<Tile><KLock size={18} /></Tile>} title={t.factHome} sub={t.factHomeSub} />
                        <Row icon={<Tile><KFolder size={18} /></Tile>} title={t.factFolders} sub={t.factFoldersSub} />
                    </RowGroup>
                </Section>
            )}
            {known && others.length > 0 && (
                <Section title={t.ownAgents}>
                    <RowGroup>
                        {others.map((link) => (
                            <Row
                                key={link.id}
                                icon={<Tile><KAgent size={18} /></Tile>}
                                title={link.title}
                                sub={t.ownAgentSub}
                                onClick={can('connectors.view') ? settings('agent') : undefined}
                            />
                        ))}
                    </RowGroup>
                </Section>
            )}
            {known && !builtin && others.length === 0 && can('connectors.view') && (
                <Section title={t.agentTitle}>
                    <RowGroup>
                        <Row icon={<Tile><KAgent size={18} /></Tile>} title={t.noAgent} sub={t.noAgentSub} onClick={settings('agent')} />
                    </RowGroup>
                </Section>
            )}
        </div>
    );
}
