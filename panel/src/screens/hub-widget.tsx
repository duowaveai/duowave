// The hub as a widget (docs/plans/desk-widgets.md, decision 2): the scene that stood in the middle of the free desk
// (the orbit «Слышит · Думает · Говорит», the speaker or DiVi, the answer card) stands on the grid as the built-in widget
// `core.hub`, first at the top left of a new desk. «⋯» → «Убрать со стола» takes it off, «+» brings it back. Large it
// is the scene; wide, the figure and «Слышит · Думает · Говорит» as rows; small, the figure (`HubFace`). The hub in any
// size, or none, puts its warning lines, what was just remembered and «Поставить на стол?» in the desk's top line
// (screens/desk.tsx). The narrow feed draws the same scene between its widgets (`Scene`).

import { createContext } from 'preact';
import { useContext, useLayoutEffect, useRef, useState } from 'preact/hooks';

import { settingsPlace } from '../builtin';
import { usePanel } from '../shell/context';
import { useWidgetSize } from '../ui/widget';
import { Dashboard, type HubFace } from './dashboard';
import type { DeskWays } from './desk';
import { DeskAsk } from './desk-ask';
import { useWhoOpen } from './desk-widgets';
import { RememberedLine } from './recall';

/** What the place around the desk asks of the hub: the ring's nodes and the DiVi (screens/apps.tsx). */
export const HubWays = createContext<DeskWays | undefined>(undefined);

/** Where the hub puts its warning lines: a place in the desk's top line (screens/desk.tsx). */
export const HubLinesHost = createContext<HTMLElement | null>(null);

/** The scene's height in the large widget at most, in points: about the box (352) less the frame's padding. */
const HUB_ROOM = 330;
/** …and at least: lower, the whole scene (it shrinks alike in its box, dash-scene.ts) would be too small to read. */
const HUB_LEAST = 180;

/**
 * Сцена колонки. `room` — её высота, без неё — до низа экрана; `notesFolded` — подписи свёрнуты. `face` other than
 * `large`: the hub without the scene. Its lines go to `linesHost` when there is one (the desk, every size since
 * 21.12), else here (`lines`).
 */
export function Scene({
    room,
    notesFolded,
    ways,
    face = 'large',
    linesHost,
}: {
    room?: number;
    notesFolded?: boolean;
    ways?: DeskWays;
    face?: HubFace;
    linesHost?: HTMLElement | null;
}) {
    const panel = usePanel();
    const [whoOpen, toggleWho] = useWhoOpen();
    const board = (
        <Dashboard
            health={panel.health}
            session={panel.session}
            drawing={panel.drawing}
            online={panel.online}
            trip={panel.trip}
            skew={panel.feed.skew}
            version={panel.version}
            onOpenSettings={(place) => panel.go(...settingsPlace(place))}
            onOpenHouse={(connector) => panel.openHouse(connector)}
            whoOpen={whoOpen}
            onToggleWho={toggleWho}
            room={room}
            onOpenHome={() => panel.go('settings', 'helpers')}
            onOpenTurbo={(id) => panel.go('settings', 'devices', `turbo:${id}`, { view: 'computer' })}
            notesFolded={notesFolded}
            orbit={ways?.orbit}
            figure={ways?.figure}
            face={face}
            linesHost={linesHost}
        />
    );
    if (face !== 'large') return board;
    return (
        <div class="desk-scene">
            {board}
            {/* Персонаж только что запомнил что-то голосом или мимоходом: видно сразу, с «Отменить». Второй раз спросили
                то, на что отвечает приложение со своей карточкой, — «Поставить на стол?». Нет строк — блока нет. With
                the desk's top line they stand there. */}
            {!linesHost && panel.role.role !== 'helper' && (
                <div class="desk-scene-lines">
                    <RememberedLine />
                    <DeskAsk />
                </div>
            )}
        </div>
    );
}

/** The hub's mark in «Новый виджет»: the glyph of the figure it shows (the speaker, or DiVi without one). */
export function HubIcon({ size }: { size?: number }) {
    const { Glyph, color } = usePanel().drawing;
    return <Glyph color={color} size={size} />;
}

/** The hub's warning lines alone, in the top line of a desk the hub was taken off. */
export function HubLines({ ways }: { ways?: DeskWays }) {
    return <Scene face="lines" ways={ways} />;
}

/** `core.hub` in the size it stands in: the scene when large, the figure when wide or small. */
export function HubWidget() {
    const ways = useContext(HubWays);
    const linesHost = useContext(HubLinesHost);
    const size = useWidgetSize();
    if (size === 'wide' || size === 'small') return <Scene face={size} ways={ways} linesHost={linesHost} />;
    return <HubScene ways={ways} linesHost={linesHost} />;
}

/**
 * The large hub: the scene in its cells, the notes folded to their sign in its top left corner (the owner's variant Б,
 * 21.12), its warning lines in the desk's top line (variant В). Lines it still holds (no top line to take them) leave the
 * ring less of the box: the widget never grows past its cells.
 */
function HubScene({ ways, linesHost }: { ways?: DeskWays; linesHost: HTMLElement | null }) {
    const box = useRef<HTMLDivElement>(null);
    const [room, setRoom] = useState(HUB_ROOM);
    useLayoutEffect(() => {
        const node = box.current;
        const scene = node?.firstElementChild;
        if (!node || !(scene instanceof HTMLElement)) return;
        const fit = () => {
            const stage = scene.querySelector<HTMLElement>('.dash-stage');
            if (!stage) return;
            // What is not the ring does not change with its height: one step, no back and forth.
            const lines = scene.offsetHeight - stage.offsetHeight;
            const next = Math.max(HUB_LEAST, Math.min(HUB_ROOM, Math.floor(node.clientHeight - lines)));
            setRoom((old) => (Math.abs(old - next) < 2 ? old : next));
        };
        fit();
        const sizes = new ResizeObserver(fit);
        sizes.observe(node);
        sizes.observe(scene);
        return () => sizes.disconnect();
    }, []);
    return (
        <div ref={box} class="hub-widget">
            <Scene room={room} notesFolded ways={ways} linesHost={linesHost} />
        </div>
    );
}
