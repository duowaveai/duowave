// One shell for the home's panel (docs/plans/simpler-hub.md, stage 2; earlier docs/plans/one-interface.md): ☰ and the
// place's name on the left, DiVi in the centre with her quick settings, the cube and the gear on the right, the place
// in the middle, the dock «Чат · Задачи · Стол» with the round «Дом» at the bottom. The same on every screen. The voice
// strip of the panel's microphone stands right above the dock; on the desk the voice button stands there too.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { api, can, type ClientCardView } from '../api';
import { cutStep } from '../chat/lines';
import { projectNow } from '../chat/state';
import { toggleQuick, useFace, useFaceName } from '../face/state';
import { tr } from '../i18n';
import { Dock, Face, TopBar, VoiceButton, type DockItem } from '../kit/frame';
import { KApps, KChat, KCube, KGear, KHome, KMenu, KSearch, KTasks } from '../kit/icons';
import { Badge, IconButton } from '../kit/parts';
import { useUpdatesCount } from '../magicplace/widget';
import { recordingSupport } from '../recorder';
import { useStationOffer } from '../screens/desk-widgets';
import { DeviceLine } from '../screens/device-window';
import { moves, useSetupRunning } from '../screens/now';
import { QuickSettings } from '../screens/quick-settings';
import { useOfferedVersion } from '../updates';
import { micOn, onMic } from '../voice/mic';
import { useTalk } from '../voice/phrase';
import { useVoiceAttention } from '../voice/pending-voice';
import { useMicHeld, useVoiceAction } from '../voice/phrases';
import { VoiceStrip } from '../voice/strip';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import { onWorkChange } from '../voice/works';
import { useDockApps, useListWaits } from './app-rows';
import { PIN_WIDTH, closeChatsList, openChatsList, useChatsList } from './chats-list';
import { openSearch, searchKeyLabel } from './search-open';
import { ChatsSide } from '../screens/projects';
import '../kit/areas/side.css';
import { usePanel } from './context';
import { openCube } from './cube';
import { CharacterMark } from '../face/mark';
import { CallPanel, beginCall, useLineShown } from '../screens/call-panel';
import { useCall } from '../voice/call';
import { VIA } from '../via';

export interface OneShellProps {
    /** Left of the top bar on a computer: the name of the place. */
    start: ComponentChildren;
    /** Centre of the top bar: the character's face. */
    face: ComponentChildren;
    /** Right of the top bar on a computer, before the cube: what runs now, buttons of apps. */
    extras?: ComponentChildren;
    /** Right of the top bar everywhere: the cube and the person (docs/plans/simpler-hub.md, decision 5). */
    end: ComponentChildren;
    /** Over the place: the gateway is down, a speaker waits for setup, a new version. */
    notice: ComponentChildren;
    dock: ComponentChildren;
    /** The place scrolls itself (the chat, the desk): the body does not. */
    ownScroll?: boolean;
    /** The place alone: no top bar, no dock, no voice strip and no list at the side (one widget in the phone's app). */
    bare?: boolean;
    /** Windows floating over the place. */
    floating?: ComponentChildren;
    children: ComponentChildren;
}

export function OneShell({ start, face, extras, end, notice, dock, ownScroll, floating, bare, children }: OneShellProps) {
    const panel = usePanel();
    const body = useRef<HTMLDivElement>(null);
    const list = useChatsList();
    const pinRoom = useMedia(PIN_WIDTH);
    // Another place, page or item starts at its top (before a page scrolls itself to a part, as «Голос и слух» to
    // «Слух»: a layout effect runs before the page's own effects).
    useLayoutEffect(() => {
        body.current?.scrollTo({ top: 0 });
    }, [panel.section, panel.link.tab, panel.link.item]);
    const small = useMedia('(max-width: 760px)');
    // Pinned, the list stands at the side of every place, the desk too (owner 18.12); ☰ goes away while it stands.
    const pinnedHere = list.pinned && pinRoom && !small && !bare;
    // A call goes on on every place (screens/call-panel.tsx); the desk's own voice button gives way to it.
    const talk = useTalk();
    const call = useCall();
    const inTalk = useLineShown();
    useEffect(() => {
        document.documentElement.classList.toggle('k-side-pinned', pinnedHere);
        return () => document.documentElement.classList.remove('k-side-pinned');
    }, [pinnedHere]);
    return (
        <div class={`k-app${pinnedHere ? ' is-pinned' : ''}`}>
            {pinnedHere && (
                <aside class="k-side-col" aria-label={tr.hub.chatsList}>
                    <ChatsSide pinned />
                </aside>
            )}
        <div class={`k-shell${bare ? ' is-bare' : ''}`}>
            {!bare && <TopBar
                lend
                start={
                    <>
                        {!pinnedHere && <ListButton open={list.open} />}
                        <span class="k-desk-only">{start}</span>
                    </>
                }
                center={face}
                end={
                    <>
                        <span class="k-desk-only">{extras}</span>
                        {end}
                    </>
                }
            />}
            <div ref={body} class={`k-shell-body${ownScroll ? ' is-own-scroll' : ''}`}>
                <div class="k-shell-notice">{notice}</div>
                {children}
            </div>
            {floating}
            {/* In a chat and in a task the answers stand in the talk already: the pill shows only the rest. */}
            {!bare && <VoiceStrip chatOpen={panel.section === 'chat' || inTalk} calling={call.on || call.ending} />}
            {panel.section === 'desk' && !talk.on && <DeskVoice />}
            <CallPanel />
            {!bare && dock}
        </div>
        </div>
    );
}

/** ☰: the list of the chats and the apps. A dot while an app there has something new that the dock does not show. */
function ListButton({ open }: { open: boolean }) {
    const dot = useListWaits();
    const label = dot ? `${tr.hub.chatsList}. ${tr.appPlaces.hasNews}` : tr.hub.chatsList;
    return <IconButton label={label} icon={KMenu} badge={<Badge dot={dot} corner />} aria-expanded={open} onClick={() => (open ? closeChatsList() : openChatsList())} />;
}

/** A media query, redrawn when it changes. */
function useMedia(query: string): boolean {
    const [on, setOn] = useState(() => typeof matchMedia === 'function' && matchMedia(query).matches);
    useEffect(() => {
        if (typeof matchMedia !== 'function') return;
        const list = matchMedia(query);
        const change = () => setOn(list.matches);
        change();
        list.addEventListener('change', change);
        return () => list.removeEventListener('change', change);
    }, [query]);
    return on;
}

/** Whether the panel listens now: the microphone with a running ring. */
function useListening(): boolean {
    const [on, setOn] = useState(micOn);
    useEffect(() => onMic(setOn), []);
    return on;
}

/** A dock cell answers its phrase from any place: «чат», «открой задачи». */
function Phrase({ word, act }: { word: string; act: () => void }) {
    const said = word.toLowerCase();
    useVoiceAction([said, tr.shell.openPhrase(said)], act, false);
    return null;
}

/**
 * The desk's voice button (decision 12): in the middle above the dock, it begins the same call as the chat's line
 * (owner, 22.12); the call's panel then stands in its place. The talk key and the word work as before, on every place.
 */
function DeskVoice() {
    const held = useMicHeld();
    const key = useTalkKeyChoice();
    // A panel over the network (a phone, http://speaker): the browser gives no microphone, the button says where to speak.
    const noMic = !recordingSupport().ok;
    const label = held ? tr.shell.micHeld : noMic ? tr.voice.micOnlyOnComputer : tr.chat.callStart;
    return (
        <VoiceButton
            mic={{
                listening: false,
                held,
                unavailable: noMic,
                disabled: held,
                label,
                hint: noMic ? tr.voice.micOnlyOnComputer : tr.one.dockHint(keyLabel(key)),
                onClick: beginCall,
            }}
        />
    );
}

/**
 * The dock (decision 1): «Чат · Задачи · Стол», the apps the person put there (app-rows.tsx) and the round «Дом». The
 * voice phrases change with the cells: «чат», «задачи», «стол», «дом»; «каталог» opens the cube at the catalog,
 * «настройки» the settings; the apps have their own.
 */
export function PanelDock() {
    const panel = usePanel();
    const section = panel.section;
    const t = tr.one;
    const h = tr.hub;
    // Projects have desks on the hub's own panel only (shell/desk-repair.ts): a helper's or a pass window's desk is one.
    const ownDesks = panel.role.role === 'gateway' && !VIA;
    const items: DockItem[] = [
        { id: 'chat', title: t.chat, icon: KChat, current: section === 'chat', onClick: () => panel.go('chat', projectNow() ?? '') },
        { id: 'tasks', title: h.tasks, icon: KTasks, current: section === 'tasks', onClick: () => panel.go('tasks', '') },
        // The chosen project's desk when a project was chosen (owner, 19.12); the title over the desk still picks «Мой стол».
        { id: 'desk', title: t.desk, icon: KApps, current: section === 'desk', onClick: () => panel.go('desk', ownDesks ? (projectNow() ?? '') : '') },
    ];
    const round: DockItem = { id: 'home', title: h.home, icon: KHome, current: section === 'home', onClick: () => panel.go('home') };
    const apps = useDockApps();
    return (
        <>
            {[...items, round].map((item) => (
                <Phrase key={item.id} word={item.title} act={item.onClick} />
            ))}
            <Phrase word={t.settings} act={() => panel.go('settings', '')} />
            <Phrase word={t.catalog} act={() => openCube('catalog')} />
            <Dock label={tr.shell.dock} items={[...items, ...apps.cells]} round={round}>
                {apps.more}
            </Dock>
        </>
    );
}

/**
 * The top bar's right (decision 5): the cube, with the number of updates, and the gear, with the dot for a new
 * version or a voice that waits. The gear opens the settings (decision 39); one's own sign-in is the tab «Мой вход» of
 * «Люди и доступ».
 */
export function TopEnd() {
    const panel = usePanel();
    const updates = useUpdatesCount();
    const stationOffer = useStationOffer(panel.role.role === 'helper');
    const offered = !!useOfferedVersion() || !!stationOffer;
    const voiceAsks = useVoiceAttention();
    const h = tr.hub;
    const dot = offered || voiceAsks;
    const said = voiceAsks ? tr.voiceHome.waitDot : offered ? tr.core.newGatewayVersion : undefined;
    return (
        <>
            {/* Search stands in the corner again, before the cube (owner 18.12); ⌘K opens it as before. */}
            <IconButton class="k-top-search" label={h.search} title={`${h.search} · ${searchKeyLabel()}`} icon={KSearch} onClick={openSearch} />
            <IconButton
                label={updates ? `${h.cube}. ${tr.magicplace.widgetUpdates(updates)}` : h.cube}
                icon={KCube}
                badge={updates ? <Badge count={updates} accent="ring" label={tr.magicplace.widgetUpdates(updates)} /> : undefined}
                onClick={() => openCube('mine')}
            />
            <IconButton
                label={said ? `${h.person}. ${said}` : h.person}
                icon={KGear}
                aria-current={panel.section === 'settings' ? 'page' : undefined}
                badge={dot ? <Badge dot accent={offered && !voiceAsks} label={said} /> : undefined}
                onClick={() => panel.go('settings', '')}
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
                    // Timers are not the chip's: a ringing one is the voice strip's island (§9). A work on pause does not run.
                    const going = cards('going').filter(moves);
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
    // The pill's badge for a waiting or running work leads to «Задачи» (H4).
    const onLine = waiting + running > 0 ? () => panel.go('tasks', '') : undefined;
    return (
        <div class="k-face-box">
            <Face
                name={name}
                waiting={waiting}
                running={running}
                open={face.quick}
                listening={listening}
                onClick={toggleQuick}
                step={step || undefined}
                onLine={onLine}
                icon={<CharacterMark size={32} live listening={listening} />}
            />
            {/* «Мак в кабинете спит»: a device of the home that needs a look (docs/plans/one-interface-devices.md, D3). */}
            <DeviceLine />
            {face.quick && <QuickSettings />}
        </div>
    );
}
