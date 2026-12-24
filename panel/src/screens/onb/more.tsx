// One onboarding → «Ещё можно» (docs/plans/simpler-hub.md, decisions 26 and 37): optional cards of one height, each
// with a picture in the style of «Добавить устройство», a title, one line and one button. A button opens a window over
// the onboarding with today's content of that action; «Готово» or × comes back to the cards, and a card whose thing is
// set shows a done mark (read from the hub: the agent on, a phone or a speaker in the home, a Турбо, a tool given
// work). Nothing leads out to the settings and the onboarding never closes from here. The laptop's sleep and the word
// are switches right on their cards. «Дальше» goes on whatever was done.
//
// - This computer: the laptop's sleep, the phone, the speaker, Турбо, «Звать по слову»; the agent and the AI tools have
//   their own step «Агент» (onb/agent-step.tsx), here a line under the cards or a mini card.
// - A speaker's hub: Турбо, the phone, the simple agent.
// - A server: the agent from the server's setup and the simple agent, the phone, Турбо.

import type { ComponentChildren } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { type AgentLinkView, type HomeDevice, type MachineView, api, can } from '../../api';
import { useHomeDevices } from '../../home-devices';
import { tr, useLanguage } from '../../i18n';
import { KindArt } from '../../kit/areas/set-home';
import { KAgent, KCheck, KExternal, KPhone, KSpeaker } from '../../kit/icons';
import { Button, Chip, Note, Row, Section, State, Toggle } from '../../kit/parts';
import { FirstPassword, useWindowOnly } from '../../ui/first-password';
import { Sheet } from '../../ui/sheet';
import { AddSpeakerWindow, FoundRows } from '../add-speaker';
import { type OwnAgentRead, useAgentLinks, useOwnAgent } from '../agent-connect';
import { boxName, chosenBox } from '../agent-boxes';
import { connectedApart } from '../own-agent-model';
import { PhoneLine, WIKI_ROOT } from '../connect';
import { DialSheet } from '../dial';
import { useKeepAwake } from '../this-computer';
import { useAppVoice } from '../../voice/app-voice';
import { AgentWindow, agentDone } from './agent';
import { AgentLoad, agentOnItsWay } from './agent-load';
import { useOnboarding, useStepNav } from './nav';
import { NetworkAccess, useNetworkBlocked } from './net-access';
import { notePick, patchRecord, readRecord } from './record';
import type { Branch } from './steps';
import { type FoundTools, toolConnected, useFoundTools } from './tools';
import { TurboWindow } from './turbo';
import { useWord } from './word';
import '../../ui/onb-more.css';
import '../../ui/onb-agent.css';

type Win = 'agent' | 'phone' | 'speaker' | 'turbo';
const WINDOWS: readonly string[] = ['agent', 'phone', 'speaker', 'turbo'] satisfies Win[];

/** The card's window the record keeps open: after the hub's restart the steps come back into it. */
function keptWindow(): Win | null {
    const kept = readRecord()?.window;
    return kept && WINDOWS.includes(kept) ? (kept as Win) : null;
}

// ─── Pictures ───────────────────────────────────────

/**
 * The pictures «Добавить устройство» has not got, in its flat style (kit/areas/set-home.tsx KindArt): a body in the chip
 * colour, lines in the quiet colour, one detail that turns to the accent once the card is done.
 */
function MoreArt({ kind }: { kind: 'agent' | 'sleep' | 'word' }) {
    const body = { fill: 'var(--k-chip)', stroke: 'var(--k-sub)', 'stroke-opacity': 0.55, 'stroke-width': 1.5 };
    const line = { stroke: 'var(--k-sub)', 'stroke-width': 1.5 };
    return (
        <svg class="k-set-home-kind-art" viewBox="0 0 120 72" aria-hidden="true" fill="none" stroke-linecap="round" stroke-linejoin="round">
            {kind === 'agent' && (
                <>
                    {/* The agent's own machine: a window with a prompt, the work going on inside. */}
                    <ellipse cx="60" cy="66" rx="34" ry="3" fill="var(--k-line-soft)" />
                    <rect x="30" y="8" width="60" height="54" rx="8" {...body} />
                    <path d="M30 21h60" {...line} stroke-opacity="0.55" />
                    <circle cx="37.5" cy="14.5" r="1.8" fill="var(--k-sub)" />
                    <circle cx="43.5" cy="14.5" r="1.8" fill="var(--k-sub)" />
                    <path d="M40 33l6 5-6 5" class="k-set-home-kind-art-hi" stroke-width="2.4" />
                    <path d="M52 43h16" stroke="var(--k-sub)" stroke-width="2" />
                    <path d="M40 52h30" {...line} stroke-opacity="0.55" />
                </>
            )}
            {kind === 'sleep' && (
                <>
                    {/* A laptop with the moon on its screen: asleep unless it is told to stay awake. */}
                    <ellipse cx="60" cy="67" rx="44" ry="3" fill="var(--k-line-soft)" />
                    <rect x="28" y="10" width="64" height="42" rx="4" {...body} />
                    <rect x="33" y="15" width="54" height="32" rx="2" fill="var(--k-surface)" />
                    <path d="M18 55h84l-6 7H24z" {...body} />
                    <path d="M66 22a9 9 0 1 0 8 13 7 7 0 0 1-8-13z" class="om-art-fill" />
                    <path d="M46 26h6l-6 7h6" {...line} />
                </>
            )}
            {kind === 'word' && (
                <>
                    {/* A voice heard from the room: the bars of a sound, two of them loud. */}
                    <ellipse cx="60" cy="67" rx="38" ry="3" fill="var(--k-line-soft)" />
                    <path d="M26 36v0M36 28v16M46 18v36M56 26v20M66 14v44M76 24v24M86 32v8M96 36v0" stroke="var(--k-sub)" stroke-opacity="0.55" stroke-width="4" />
                    <path d="M46 18v36M66 14v44" class="k-set-home-kind-art-hi" stroke-width="4" />
                </>
            )}
        </svg>
    );
}

// ─── The card ───────────────────────────────────────

/** A card of «Ещё можно»: picture, title, one line, one action at the bottom. All of a row are of one height. */
function MoreCard({ art, title, line, done, mark, children }: { art: ComponentChildren; title: string; line: string; done?: boolean; mark?: string; children: ComponentChildren }) {
    return (
        <article class={`om-card${done ? ' is-done' : ''}`}>
            <div class="om-pic">
                {art}
                {mark && (
                    <span class="om-pic-mark">
                        <Chip>{mark}</Chip>
                    </span>
                )}
                {done && (
                    <span class="om-pic-done" aria-hidden="true">
                        <KCheck size={14} />
                    </span>
                )}
            </div>
            <h2 class="om-card-t">{title}</h2>
            <p class="om-card-s">{line}</p>
            <div class="om-act">{children}</div>
        </article>
    );
}

/** The action of a card that opens a window: its button, or once done the done words and «Открыть». */
function OpenAction({ label, done, doneText, onOpen }: { label: string; done: boolean; doneText: string; onOpen: () => void }) {
    if (!done)
        return (
            <Button size="sm" onClick={onOpen}>
                {label}
            </Button>
        );
    return (
        <>
            <span class="om-act-t">
                <State tone="ok">{doneText}</State>
            </span>
            <Button size="sm" kind="ghost" onClick={onOpen}>
                {tr.onbHub.more.again}
            </Button>
        </>
    );
}

/** The action of a card with a switch: what it is now, then the switch. */
function SwitchAction({ state, on, busy, label, onChange }: { state: string; on: boolean; busy: boolean; label: string; onChange: (on: boolean) => void }) {
    return (
        <>
            <span class="om-act-t k-sub">{state}</span>
            <Toggle checked={on} busy={busy} label={label} onChange={onChange} />
        </>
    );
}

// ─── Windows of the cards ─────────────────────────────

/** The home password while there is none: asked here, only when it is needed. */
function PasswordFirst({ onDone }: { onDone: () => void }) {
    return (
        <>
            <Note>{tr.onbHub.more.passwordFirst}</Note>
            <FirstPassword onDone={onDone} />
        </>
    );
}

/**
 * The phone: the DuoWave app pairs by a QR (the window of «Добавить устройство» → «Телефон»). Before it, the home
 * password while there is none and, on Windows and Linux, the firewall. One who may not add people sees the panel's address.
 */
function PhoneWindow({ onClose }: { onClose: () => void }) {
    const t = tr.onbHub.more;
    const { windowOnly, reread } = useWindowOnly();
    // A phone comes in to this computer: a firewall (Windows, Linux) and a public network keep it out, macOS' «Local
    // Network» is about what goes out.
    const blocked = useNetworkBlocked(true);
    const [qr, setQr] = useState(false);
    const admin = can('users.manage');
    if (windowOnly === null) return null;
    if (windowOnly === false && admin && (qr || !blocked)) return <DialSheet phone onClose={onClose} />;
    return (
        <Sheet
            title={t.phoneTitle}
            about={t.phoneLead}
            icon={<KPhone size={20} />}
            onClose={onClose}
            footer={
                admin && windowOnly === false ? (
                    <Button kind="dark" onClick={() => setQr(true)}>
                        {t.phoneQr}
                    </Button>
                ) : (
                    <Button kind="dark" onClick={onClose}>
                        {t.done}
                    </Button>
                )
            }
        >
            {windowOnly ? (
                <PasswordFirst onDone={reread} />
            ) : (
                <>
                    <NetworkAccess incoming />
                    {!admin && <PhoneLine />}
                </>
            )}
        </Sheet>
    );
}

/**
 * The speaker, as the hub's ear (H5): the speakers found in the home network and the window «Добавить колонку» of
 * «Добавить устройство». The search starts only here; on a Mac it asks for the local network first (33). Root and SSH
 * are needed on the speaker beforehand: the hackalice guide opens in a new tab.
 */
function SpeakerWindow({ mac, onClose }: { mac: boolean; onClose: () => void }) {
    const t = tr.onbHub.more;
    const { windowOnly, reread } = useWindowOnly();
    const { view } = useHomeDevices();
    const blocked = useNetworkBlocked();
    // undefined: closed; null: the search; an address: that speaker's way at once.
    const [adding, setAdding] = useState<string | null | undefined>(undefined);
    useEffect(() => {
        if (windowOnly === false) void api.askPermission('localNetwork').catch(() => undefined);
    }, [windowOnly]);
    return (
        <>
            <Sheet
                title={t.speakerTitle}
                about={t.speakerLead}
                icon={<KSpeaker size={20} />}
                onClose={onClose}
                footer={
                    <Button kind="dark" onClick={onClose}>
                        {t.done}
                    </Button>
                }
            >
                {mac && !blocked && <Note>{t.speakerMac}</Note>}
                <div class="om-line">
                    <span class="k-sub">{t.speakerRoot}</span>
                    <Button size="sm" kind="ghost" href={WIKI_ROOT} target="_blank" icon={<KExternal size={16} />}>
                        {t.speakerGuide}
                    </Button>
                </div>
                {windowOnly === true ? (
                    <PasswordFirst onDone={reread} />
                ) : (
                    windowOnly === false && (
                        <>
                            <NetworkAccess />
                            {view && (
                                <FoundRows
                                    view={view}
                                    onAdd={(address) => {
                                        notePick({ what: 'speaker', picked: 'found' });
                                        setAdding(address);
                                    }}
                                />
                            )}
                            <Section group>
                                <Row
                                    title={t.speakerFind}
                                    onClick={() => {
                                        notePick({ what: 'speaker', picked: 'search' });
                                        setAdding(null);
                                    }}
                                />
                            </Section>
                        </>
                    )
                )}
            </Sheet>
            {adding !== undefined && <AddSpeakerWindow first={adding ?? undefined} onClose={() => setAdding(undefined)} />}
        </>
    );
}

// ─── The agent, chosen on its own step ─────────────────

/**
 * On this computer the agent and the AI tools have their own step, «Агент» (owner, 19.12). Here, under the cards: the
 * chosen agent in a line with «Изменить», which goes back to that step; while only the simple one works and a machine
 * could be had, a mini card that opens the agent's window again, for one who changed their mind.
 */
function AgentLine({ own, links, tools, onOpen }: { own: OwnAgentRead; links: AgentLinkView[] | null; tools: FoundTools | null; onOpen: () => void }) {
    const t = tr.onbHub.agentStep;
    const onboarding = useOnboarding();
    const status = own.status;
    const apart = connectedApart(links ?? [], status);
    const given = (tools?.systems ?? []).filter((system) => toolConnected(tools, system.id)).map((system) => system.title);
    const parts: string[] = [];
    if (status?.on) {
        const name = boxName(chosenBox(status));
        parts.push(status.phase === 'running' ? t.lineOn(name) : t.lineInstalling(name));
    }
    if (apart.length > 0) parts.push(t.lineLinked(apart.map((link) => link.title).join(', ')));
    if (given.length > 0) parts.push(t.lineTools(given.join(', ')));
    if (parts.length > 0)
        return (
            <div class="oag-line">
                <Chip tone="ok">{tr.onbHub.steps.agent}</Chip>
                <span class="oag-line-text">
                    {parts.join(' ')}
                    {agentOnItsWay(status) && <AgentLoad status={status} />}
                </span>
                <Button size="sm" kind="ghost" onClick={() => onboarding.goTo?.('agent')}>
                    {t.change}
                </Button>
            </div>
        );
    if (!own.known) return null;
    return (
        <div class="oag-mini">
            <span class="oag-art">
                <KAgent size={22} />
            </span>
            <span class="oag-text">
                <b>{t.strongerTitle}</b>
                <span class="oag-sub">{t.strongerSub}</span>
            </span>
            <Button size="sm" kind="dark" onClick={onOpen}>
                {t.strongerOpen}
            </Button>
        </div>
    );
}

// ─── The step ───────────────────────────────────────

/**
 * A Turbo of its own: a device that helps the centre, not the centre itself. The gateway lists a hub computer as «Центр»
 * and «Турбо» at once, because it does the heavy work itself; that is no Turbo connected (owner 19.12: «Подключён» with no
 * second computer). Nor is a relay.
 */
export const ownTurbo = (device: HomeDevice) => device.roles.includes('turbo') && !device.roles.includes('centre') && !device.relay;

/** What «Ещё можно» has really connected, as its cards' marks say it (decision 37). «Готово» lists the same. */
export type MoreDone = 'agent' | 'phone' | 'speaker' | 'turbo' | 'tools' | 'awake' | 'wake';

export function useMoreDone(): MoreDone[] {
    const own = useOwnAgent();
    const links = useAgentLinks();
    const found = useFoundTools();
    const { view } = useHomeDevices();
    const awake = useKeepAwake(true);
    const voice = useAppVoice();
    const devices = view?.devices ?? [];
    const out: MoreDone[] = [];
    if (agentDone(own, links.links)) out.push('agent');
    if (devices.some((device) => device.kind === 'phone')) out.push('phone');
    if (devices.some((device) => device.kind === 'station' && !device.roles.includes('centre'))) out.push('speaker');
    if (devices.some(ownTurbo)) out.push('turbo');
    if ((found.tools?.connected ?? 0) > 0) out.push('tools');
    if (awake.shown && awake.on) out.push('awake');
    if (voice?.here && voice.word) out.push('wake');
    return out;
}

export function MoreStep({ branch, machine }: { branch: Branch; machine: MachineView | null }) {
    const t = tr.onbHub.more;
    const lang = useLanguage();
    const [win, setWin] = useState<Win | null>(keptWindow);
    // The open window is in the record while the step is: a restart of the hub (the first password) comes back into
    // it; leaving the step forgets it. A page that goes away runs no cleanup, so a restart keeps it.
    useEffect(() => {
        if ((readRecord()?.window ?? null) !== win) patchRecord({ window: win ?? undefined });
    }, [win]);
    useEffect(
        () => () => {
            if (readRecord()?.window) patchRecord({ window: undefined });
        },
        [],
    );
    const own = useOwnAgent();
    const links = useAgentLinks();
    const found = useFoundTools();
    const { view } = useHomeDevices();
    const awake = useKeepAwake(true);
    const word = useWord();
    // «Дальше» does what the word's switch says by itself.
    const settle = useRef<(() => Promise<void>) | undefined>();
    settle.current = branch === 'computer' ? word?.settle : undefined;
    useStepNav({ onNext: () => settle.current?.() }, []);
    const computer = machine?.kind === 'computer' ? machine : null;
    const devices = view?.devices ?? [];
    const open = (which: Win) => () => {
        notePick({ what: which, picked: 'open' });
        setWin(which);
    };
    const close = () => setWin(null);

    const status = own.status;
    const agentIsDone = agentDone(own, links.links);
    const agentState = status?.on ? (status.phase === 'running' ? t.agentOn : t.agentInstalling) : t.agentLinked;
    // A speaker's hub has the simple agent only: it works already, the window shows it and «Подключить».
    const simpleOnly = branch === 'speaker';
    const agent = (
        <MoreCard key="agent" art={<MoreArt kind="agent" />} title={t.agentTitle} line={simpleOnly ? t.simpleSub : t.agentLine} done={agentIsDone || simpleOnly}>
            <OpenAction label={t.agentOpen} done={agentIsDone || simpleOnly} doneText={simpleOnly && !agentIsDone ? t.agentOn : agentState} onOpen={open('agent')} />
        </MoreCard>
    );
    const phoneDone = devices.some((device) => device.kind === 'phone');
    const phone = (
        <MoreCard key="phone" art={<KindArt kind="phone" />} title={t.phoneTitle} line={t.phoneLead} done={phoneDone}>
            <OpenAction label={t.phoneOpen} done={phoneDone} doneText={t.phoneDone} onOpen={open('phone')} />
        </MoreCard>
    );
    const turboDone = devices.some(ownTurbo);
    // The hub on this computer does the heavy work itself (the gateway lists it as «Центр» and «Турбо»): the card offers a
    // second computer.
    const hubTurbo = devices.some((device) => device.roles.includes('centre') && device.roles.includes('turbo'));
    const turbo = (
        <MoreCard key="turbo" art={<KindArt kind="computer" />} title={t.turboTitle} line={hubTurbo && !turboDone ? t.turboLeadSecond : t.turboLead} done={turboDone}>
            <OpenAction label={t.turboOpen} done={turboDone} doneText={t.turboDone} onOpen={open('turbo')} />
        </MoreCard>
    );
    const speakerDone = devices.some((device) => device.kind === 'station' && !device.roles.includes('centre'));
    // The speaker, shown by the language as today (H5): a card in Russian, a quiet line in the others.
    const speakerCard = lang === 'ru';
    const speaker = (
        <MoreCard key="speaker" art={<KindArt kind="station" />} title={t.speakerTitle} line={t.speakerLead} done={speakerDone}>
            <OpenAction label={t.speakerOpen} done={speakerDone} doneText={t.speakerDone} onOpen={open('speaker')} />
        </MoreCard>
    );
    const sleep = computer?.laptop === true && awake.shown && (
        <MoreCard key="sleep" art={<MoreArt kind="sleep" />} title={t.sleepTitle} line={t.sleepLead} done={awake.on}>
            <SwitchAction
                state={t.sleepSwitch}
                on={awake.on}
                busy={awake.busy}
                label={t.sleepSwitch}
                onChange={(on) => {
                    awake.set(on);
                    notePick({ what: 'sleep', picked: on ? 'awake' : 'sleeps' });
                }}
            />
        </MoreCard>
    );
    const wordCard = word && (
        <MoreCard key="word" art={<MoreArt kind="word" />} title={word.name ? t.wordTitleNamed(word.name) : t.wordTitle} line={t.wordLead} done={word.on} mark={t.experiment}>
            <SwitchAction state={word.state} on={word.on} busy={word.busy} label={t.wordTitle} onChange={word.set} />
        </MoreCard>
    );
    // DuoWave's own device, not out yet: what it will be, nothing to press (owner 19.12).
    const device = (
        <MoreCard key="device" art={<KindArt kind="own" />} title={t.deviceTitle} line={t.deviceLead} mark={t.soon}>
            <span class="k-sub om-soon">{t.deviceLater}</span>
        </MoreCard>
    );
    const problem = (awake.problem && computer?.laptop === true) || word?.problem;

    const cards =
        branch === 'computer'
            ? [phone, speakerCard && speaker, turbo, sleep, wordCard, device]
            : branch === 'speaker'
              ? [turbo, phone, agent, device]
              : [agent, phone, turbo, device];
    return (
        <section class="om-more">
            <h1 class="h2">{t.title}</h1>
            <p class="lead">{t.lead}</p>
            <div class="om-cards">{cards.filter(Boolean)}</div>
            {branch === 'computer' && (
                <AgentLine own={own} links={links.links} tools={found.tools} onOpen={open('agent')} />
            )}
            {problem && <Note tone="danger">{problem}</Note>}
            {branch === 'computer' && !speakerCard && (
                <div>
                    <Button size="sm" kind="ghost" onClick={open('speaker')}>
                        {t.speakerOpen}
                    </Button>
                </div>
            )}
            {win === 'agent' && <AgentWindow machine={machine} own={own} onLinked={links.reread} onClose={close} />}
            {win === 'phone' && <PhoneWindow onClose={close} />}
            {win === 'speaker' && <SpeakerWindow mac={computer?.os === 'mac'} onClose={close} />}
            {win === 'turbo' && <TurboWindow onClose={close} />}
        </section>
    );
}
