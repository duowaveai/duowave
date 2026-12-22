// Quick settings under DiVi's pill (docs/plans/simpler-hub.md, decision 6 and H4): four rows — «Персонаж», «Голос»,
// «Мышление», «Язык» — and three links: «История разговора», «Что ДиВи можно», «Все настройки ДиВи». Each row opens its
// own window: a part of the character's setup (screens/persona-quick.tsx) or both languages (screens/settings.tsx).
// The character's panel with its tabs is gone: the works are «Задачи», the rest are these links.

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, ApiError, can, type AgentLinkView, type OwnAgentStatus } from '../api';
import { closeCan, closeLanguage, closeQuick, openCan, openLanguage, openPersona, useFaceName } from '../face/state';
import { tr } from '../i18n';
import { KAgent, KCharacter, KCode, KFolder, KGlobe, KLock, KMemory, KModel, KPlug, KShield, KWave } from '../kit/icons';
import { Row, RowGroup, Section, State, Tile, type Tone } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { Sheet } from '../ui/sheet';
import { Language } from './settings';
import '../kit/areas/face.css';

/** The small window under the pill; a press outside it or Esc closes it. */
export function QuickSettings() {
    const panel = usePanel();
    const t = tr.face;
    const box = useRef<HTMLDivElement>(null);
    const name = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    useEffect(() => {
        const away = (event: PointerEvent) => {
            const target = event.target as Element | null;
            // The pill itself toggles the window: its own press is not «outside».
            if (box.current?.contains(target as Node) || target?.closest?.('.k-face')) return;
            closeQuick();
        };
        const key = (event: KeyboardEvent) => {
            if (event.key !== 'Escape' || event.defaultPrevented) return;
            event.preventDefault();
            closeQuick();
        };
        window.addEventListener('pointerdown', away, true);
        window.addEventListener('keydown', key, true);
        return () => {
            window.removeEventListener('pointerdown', away, true);
            window.removeEventListener('keydown', key, true);
        };
    }, []);
    const link = (label: string, act: () => void) => (
        <button
            type="button"
            class="k-quick-link"
            onClick={() => {
                closeQuick();
                act();
            }}
        >
            {label}
        </button>
    );
    return (
        <div ref={box} class="k-quick" role="dialog" aria-label={t.quickTitle(name)}>
            <RowGroup>
                <Row icon={<KCharacter size={18} />} title={t.quickPersona} value={name} onClick={() => openPersona('persona')} />
                <Row icon={<KWave size={18} />} title={t.voice} onClick={() => openPersona('voice')} />
                <Row icon={<KModel size={18} />} title={t.quickThinking} onClick={() => openPersona('think')} />
                <Row icon={<KGlobe size={18} />} title={t.quickLanguage} onClick={openLanguage} />
            </RowGroup>
            <div class="k-quick-links">
                {link(t.quickHistory, () => panel.go('settings', 'privacy', 'history'))}
                {link(t.quickCan(name), openCan)}
                {link(t.quickAll(name), () => panel.go('settings', 'character'))}
            </div>
        </div>
    );
}

/** «Язык» of the quick settings: the panel's language (this browser) and the home's speech (the administrator's). */
export function LanguageWindow() {
    return (
        <Sheet title={tr.face.quickLanguage} onClose={closeLanguage}>
            <Language split />
        </Sheet>
    );
}

/** «Что ДиВи можно»: what the character uses and what the agent may do, each leading to its page (was the face panel's tab). */
export function CanWindow() {
    const panel = usePanel();
    const name = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    return (
        <Sheet title={tr.face.quickCan(name)} onClose={closeCan}>
            <CanRows name={name} onLeave={closeCan} />
        </Sheet>
    );
}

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
function CanRows({ name, onLeave }: { name: string; onLeave: () => void }) {
    const t = tr.face;
    const panel = usePanel();
    const { status, links, known } = useAgents();
    const pages = tr.one.pages;
    // A page of the settings takes the screen: the panel closes.
    const settings = (page: string) => () => {
        onLeave();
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
