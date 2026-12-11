// One shell for the home's panel (docs/plans/one-interface.md, stage 2; boards `Main`, `Settings`, `PcDesk`): the
// character on top in the centre, the place on the left (its name or the switch of «Приложения»), search and the
// account on the right, the place in the middle, the dock at the bottom. The same on every screen: the owner's
// decisions 1 and 2. The voice strip of the panel's microphone stands right above the dock.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { api, can, type ClientCardView } from '../api';
import { seekInChat } from '../chat/focus';
import { cutStep } from '../chat/lines';
import { goPlace, openProject, projectNow } from '../chat/state';
import { openFace, toggleFace, useFace, useFaceName } from '../face/state';
import { tr } from '../i18n';
import { Dock, Face, TopBar, type DockItem } from '../kit/frame';
import { KApps, KChat, KProjects, KSettings } from '../kit/icons';
import { useUpdatesCount } from '../magicplace/widget';
import { recordingSupport } from '../recorder';
import { useStationOffer } from '../screens/desk-widgets';
import { DeviceLine } from '../screens/device-window';
import { useSetupRunning } from '../screens/now';
import { useOfferedVersion } from '../updates';
import { micOn, onMic, toggleListening } from '../voice/mic';
import { useVoiceAttention } from '../voice/pending-voice';
import { useMicHeld, useVoiceAction } from '../voice/phrases';
import { VoiceStrip } from '../voice/strip';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import { onWorkChange } from '../voice/works';
import { usePanel } from './context';
import { CharacterMark } from '../face/mark';

export interface OneShellProps {
    /** Left of the top bar on a computer: the name of the place or the switch «Стол · Список · Каталог». */
    start: ComponentChildren;
    /** Centre of the top bar: the character's face. */
    face: ComponentChildren;
    /** Right of the top bar on a computer, before search: what runs now, buttons of apps. */
    extras?: ComponentChildren;
    /** Search: right of the top bar on a computer, left of it on a phone (board `PhSettings`). */
    search: ComponentChildren;
    /** The account's round button: right of the top bar. */
    account: ComponentChildren;
    /** Over the place: the gateway is down, a speaker waits for setup, a new version. */
    notice: ComponentChildren;
    dock: ComponentChildren;
    /** The place scrolls itself (the chat, the desk): the body does not. */
    ownScroll?: boolean;
    /** The character's panel floating over the place (it stands inline next to the chat and the projects). */
    floating?: ComponentChildren;
    children: ComponentChildren;
}

export function OneShell({ start, face, extras, search, account, notice, dock, ownScroll, floating, children }: OneShellProps) {
    const panel = usePanel();
    const body = useRef<HTMLDivElement>(null);
    // Another place, page or item starts at its top (before a page scrolls itself to a part, as «Голос и слух» to
    // «Слух»: a layout effect runs before the page's own effects).
    useLayoutEffect(() => {
        body.current?.scrollTo({ top: 0 });
    }, [panel.section, panel.link.tab, panel.link.item]);
    return (
        <div class="k-shell">
            <TopBar
                lend
                start={
                    <>
                        <span class="k-desk-only">{start}</span>
                        <span class="k-phone-only">{search}</span>
                    </>
                }
                center={face}
                end={
                    <>
                        <span class="k-desk-only">
                            {extras}
                            {search}
                        </span>
                        {account}
                    </>
                }
            />
            <div ref={body} class={`k-shell-body${ownScroll ? ' is-own-scroll' : ''}`}>
                <div class="k-shell-notice">{notice}</div>
                {children}
            </div>
            {floating}
            {/* In the chat and a project the answers stand in the talk already: the pill shows only the rest. */}
            <VoiceStrip chatOpen={panel.section === 'chat' || panel.section === 'projects'} />
            {dock}
        </div>
    );
}

/** Whether the panel listens now: the microphone with a running ring. */
function useListening(): boolean {
    const [on, setOn] = useState(micOn);
    useEffect(() => onMic(setOn), []);
    return on;
}

/** A dock cell answers its phrase from any place: «чат», «открой настройки». */
function Phrase({ word, act }: { word: string; act: () => void }) {
    const said = word.toLowerCase();
    useVoiceAction([said, tr.shell.openPhrase(said)], act, false);
    return null;
}

/**
 * The dock of the one interface: «Чат · Проекты · [микрофон] · Приложения · Настройки» (decision 1). «Приложения»
 * carry the number of updates in the catalog, «Настройки» a dot when a new version or a voice waits.
 */
export function PanelDock() {
    const panel = usePanel();
    const section = panel.section;
    const updates = useUpdatesCount();
    const stationOffer = useStationOffer(panel.role.role === 'helper');
    const offered = !!useOfferedVersion() || !!stationOffer;
    const voiceAsks = useVoiceAttention();
    const listening = useListening();
    const held = useMicHeld();
    const key = useTalkKeyChoice();
    // A panel over the network (a phone, http://speaker): the browser gives no microphone, the button says where to speak.
    const noMic = !recordingSupport().ok;
    const t = tr.one;
    const items: DockItem[] = [
        { id: 'chat', title: t.chat, icon: KChat, current: section === 'chat', onClick: () => panel.go('chat') },
        { id: 'projects', title: t.projects, icon: KProjects, current: section === 'projects', onClick: () => panel.go('projects', projectNow() ?? undefined) },
        {
            id: 'apps',
            title: t.apps,
            icon: KApps,
            current: section === 'apps',
            count: updates,
            badgeLabel: updates ? tr.magicplace.widgetUpdates(updates) : undefined,
            onClick: () => panel.go('apps'),
        },
        {
            id: 'settings',
            title: t.settings,
            icon: KSettings,
            current: section === 'settings',
            dot: offered || voiceAsks,
            badgeLabel: voiceAsks ? tr.voiceHome.waitDot : offered ? tr.core.newGatewayVersion : undefined,
            onClick: () => panel.go('settings', ''),
        },
    ];
    const label = held ? tr.shell.micHeld : noMic ? tr.voice.micOnlyOnComputer : listening ? tr.shell.endPhrase : tr.shell.say;
    return (
        <>
            {items.map((item) => (
                <Phrase key={item.id} word={item.title} act={item.onClick} />
            ))}
            <Phrase word={t.desk} act={() => panel.go('apps', 'desk')} />
            <Phrase word={t.catalog} act={() => panel.go('apps', 'catalog')} />
            <Dock
                label={tr.shell.dock}
                items={items}
                mic={{ listening, held, unavailable: noMic, disabled: held, label, hint: noMic ? tr.voice.micOnlyOnComputer : undefined, onClick: toggleListening }}
                hint={noMic ? undefined : t.dockHint(keyLabel(key))}
            />
        </>
    );
}

/** How many things wait for the person and how many run: from the gateway's list of works waiting and running. */
/** What the face's pill needs of «Сейчас»: the counts, the one work that goes, the first thing that waits. */
interface FaceNow {
    waiting: number;
    running: number;
    going: ClientCardView | null;
    asking: ClientCardView | null;
}

function useFaceCounts(version: number, allowed: boolean): FaceNow {
    const [counts, setCounts] = useState<FaceNow>({ waiting: 0, running: 0, going: null, asking: null });
    useEffect(() => {
        if (!allowed) return;
        let alive = true;
        const read = () =>
            api
                .clientNow()
                .then((now) => {
                    if (!alive) return;
                    const cards = (id: string) => now.sections.find((entry) => entry.id === id)?.cards ?? [];
                    // Timers are not the chip's: a ringing one is the voice strip's island (§9).
                    const going = cards('going').filter((card) => card.from.kind !== 'timer');
                    const asking = cards('asking').filter((card) => card.from.kind !== 'timer');
                    setCounts({ waiting: asking.length, running: going.length, going: going.length === 1 ? going[0] : null, asking: asking[0] ?? null });
                })
                .catch(() => undefined);
        void read();
        // A work moved: the counts are read again at once, not with the next change of the home.
        const off = onWorkChange(() => void read());
        const timer = window.setInterval(() => void read(), 30_000);
        return () => {
            alive = false;
            off();
            window.clearInterval(timer);
        };
    }, [version, allowed]);
    return counts;
}

/** The step of a work that goes, as its card says it: the card's `cap`. */
const stepOf = (card: ClientCardView | null): string => {
    const cap = card?.card.cap;
    return typeof cap === 'string' ? cutStep(cap) : '';
};

/** To a work's line in its chat (the general one or its project's); a work with no line opens the works. */
function seekWork(card: ClientCardView, sheet: boolean): boolean {
    if (card.from.kind !== 'work' || !card.chat) return false;
    if (card.thread) openProject(card.thread.id);
    else goPlace('chat');
    seekInChat(card.from.id, sheet);
    return true;
}

/**
 * The character on top: face, name, «1 ждёт вас · 1 идёт». A tap on the face opens and closes its panel; a tap on the
 * pill goes to the sheet that waits or to the row of the one work that goes, with its step on the pill.
 */
export function TopFace() {
    const panel = usePanel();
    const face = useFace();
    const listening = useListening();
    const allowed = can('station.view');
    const name = useFaceName(panel.version, tr.onbTry.wake.computer, allowed);
    const counts = useFaceCounts(panel.version, allowed);
    // What the character's panel shows besides the works: a voice that waits for the owner, an app or a voice being set up.
    const voiceAsks = useVoiceAttention();
    const setting = useSetupRunning();
    const waiting = counts.waiting + (voiceAsks ? 1 : 0);
    const running = counts.running + setting;
    const step = running === 1 && counts.going ? stepOf(counts.going) : '';
    // The pill leads into the chat: to the sheet that waits, else to the row of the one work that goes.
    const lead = waiting > 0 ? counts.asking : running === 1 ? counts.going : null;
    const onLine = lead?.chat && lead.from.kind === 'work' ? () => seekWork(lead, waiting > 0) || toggleFace() : undefined;
    // «Работы» from a link (`#/works`) open the panel.
    useEffect(() => {
        if (panel.section === 'works' && !panel.link.tab) openFace('works');
    }, [panel.section, panel.link.tab]);
    return (
        <div class="k-face-box">
            <Face
                name={name}
                waiting={waiting}
                running={running}
                open={face.open}
                listening={listening}
                onClick={toggleFace}
                step={step || undefined}
                onLine={onLine}
                icon={<CharacterMark size={32} live listening={listening} />}
            />
            {/* «Мак в кабинете спит»: a device of the home that needs a look (docs/plans/one-interface-devices.md, D3). */}
            <DeviceLine />
        </div>
    );
}
