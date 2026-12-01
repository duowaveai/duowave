// Стол — главный экран пульта (docs/plans/desk.md, макеты docs/design/roles): колонка в середине — сцена с орбитой,
// Слух · Мозг · Голос и карточкой ответа, — вокруг виджеты: встроенные и из плагинов. На широком экране виджеты стоят
// по сторонам от колонки; на телефоне — лента: колонка посередине, виджеты выше и ниже, маленькие по два в ряд; в
// виде с боковой панелью — столбцом под колонкой. Что стоит на столе — у каждой роли своё, и хранит это шлюз, а не
// браузер (shell/widgets.ts). Замок закрепляет только свободный стол: у ленты и столбца поля нет.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { usePanel } from '../shell/context';
import { useRecalled } from '../shell/memory';
import { DeskWidget, isFresh, orderedOnDesk, repairedLayout, useDeskLayout, useWidgets } from '../shell/widgets';
import { landingsOf } from '../shell/desk-repair';
import { WidgetFrame, WidgetMenu } from '../ui/widget';
import { settingsPlace } from '../builtin';
import { ConnectFirstCard } from './connect';
import { HomeStatusCard } from './home-status';
import { FirstRun } from './first-run';
import { MicFirstCard } from './voice-input';
import { LocalAsrSetup, localAsrNeedsCard, useLocalAsr } from './local-asr';
import { Dashboard, type OrbitWays } from './dashboard';
import { DeskCanvas } from './desk-canvas';
import { NOTES_FOLDED } from './home-scene';
import { VIA } from '../via';
import { useWhoOpen } from './desk-widgets';
import { AddTile, DraftTile } from './draft-tile';
import { FolderOffers, useFolderOffers } from './folder-offers';
import { DeskDrafts, useDeskDrafts } from '../voice/drafts';

export { AddTile };
import { RememberedLine } from './recall';
import { DeskAsk } from './desk-ask';
import { Shortcuts } from './shortcuts';
import { useOnComputer } from '../voice-input';
import { NowList, useDeskView } from './now';
import { tr } from '../i18n';

/** С этой ширины виджеты стоят по сторонам от колонки; уже — лентой. */
const WIDE = '(min-width: 1100px)';
/** The width from which the desk is the free canvas; narrower, the one interface shows its widgets as a list. */
export const DESK_WIDE = WIDE;

/**
 * What the one interface asks of the desk (docs/plans/one-interface.md, stage 5): the ring's nodes open the settings,
 * the DiVi opens the short setup, «Сделать своё» stands over the desk, and in a narrow window the desk is a list.
 */
export interface DeskWays {
    orbit?: OrbitWays;
    figure?: { open: () => void; label: string };
    /** Over the free desk at its right edge. */
    make?: ComponentChildren;
    /** Narrower than the free desk: the widgets as a list, without the scene (board `PhApps`). */
    list?: boolean;
}

export function useMedia(query: string): boolean {
    const [matches, setMatches] = useState(() => matchMedia(query).matches);
    useEffect(() => {
        const list = matchMedia(query);
        const update = () => setMatches(list.matches);
        update();
        list.addEventListener('change', update);
        return () => list.removeEventListener('change', update);
    }, [query]);
    return matches;
}

/** Сцена колонки — середина стола. `room` — её высота, без неё — до низа экрана; `notesFolded` — подписи свёрнуты. */
function Scene({ room, notesFolded, ways }: { room?: number; notesFolded?: boolean; ways?: DeskWays }) {
    const panel = usePanel();
    const [whoOpen, toggleWho] = useWhoOpen();
    return (
        <div class="desk-scene">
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
            />
            {/* Персонаж только что запомнил что-то голосом или мимоходом: видно сразу, с «Отменить». */}
            {/* Строки под сценой — своим блоком с отступом снизу: широкий виджет под сценой (витрина) заходит на пустой низ
                кольца, но не на них. Нет строк — блока нет. */}
            {panel.role.role !== 'helper' && (
                <div class="desk-scene-lines">
                    <RememberedLine />
                    {/* Второй раз спросили то, на что отвечает приложение со своей карточкой, — «Поставить на стол?». */}
                    <DeskAsk />
                </div>
            )}
        </div>
    );
}

/**
 * Место «Новый виджет» (docs/plans/voice-creation.md): черновик, над которым агент работает или который ждёт на
 * примерке, стоит плиткой здесь — вещь рождается там, где будет стоять, — а «Новый виджет» сдвигается ниже.
 */
function Making({ drafts, onAdd }: { drafts: DeskDrafts; onAdd: () => void }) {
    const { tile, more } = drafts;
    return (
        <>
            {tile && <DraftTile key={tile.id} draft={tile} more={more} />}
            <AddTile onAdd={onAdd} small={!!tile} />
        </>
    );
}

/** Плитка-черновик первой в ленте телефона. */
function FeedDraft({ drafts }: { drafts: DeskDrafts }) {
    const { tile, more } = drafts;
    return tile ? <DraftTile key={tile.id} draft={tile} more={more} /> : null;
}

export function WidgetOnDesk({ widget, menu, grip, fresh }: { widget: DeskWidget; menu: WidgetMenu; grip?: (event: PointerEvent) => void; fresh?: boolean }) {
    const { Component } = widget;
    return (
        <WidgetFrame widget={widget} menu={menu} grip={grip} fresh={fresh}>
            <Component />
        </WidgetFrame>
    );
}

export function DeskScreen({ ways }: { ways?: DeskWays; children?: ComponentChildren }) {
    const panel = usePanel();
    const wide = useMedia(WIDE);
    const role = panel.role.role;
    const widgets = useWidgets(role, panel.health);
    const [layout, actions] = useDeskLayout(role);
    // Слух этого компьютера, пока он готовится или упал: над всем остальным, в любой раскладке.
    const [localAsr, setLocalAsr] = useLocalAsr();
    const setup = localAsrNeedsCard(localAsr) ? <LocalAsrSetup local={localAsr} onChange={setLocalAsr} /> : null;
    // Флешку воткнули или папку бросили на окно: плитка «Посмотреть?» — над столом, в любой раскладке. Страну дома пульт
    // не спрашивает (владелец, 16.11): её спрашивает в своём окне приложение, которому она нужна («VPN»).
    const offers = useFolderOffers();
    const banner =
        panel.banner || setup || offers.length > 0 ? (
            <>
                {panel.banner}
                {setup}
                {/* «Состояние дома» (этап 4 плана home-setup-flow): пока не всё зелёное. */}
                <HomeStatusCard />
                <FolderOffers offers={offers} />
            </>
        ) : null;
    // Плитка, положенная под ключом, которого стол не рисует (п. 47), — на настоящую плитку пакета, и это сохраняется.
    const repaired = repairedLayout(layout, widgets);
    useEffect(() => {
        if (repaired) actions.repair(widgets);
    }, [repaired !== null]);
    // Виджет, поставленный голосом мимо «Примерки» (шлюз сказал «На столе.»), садится на стол, как только стол его рисует.
    const drafts = useDeskDrafts();
    const landings = landingsOf(drafts.installed, repaired ?? layout, widgets);
    useEffect(() => {
        for (const key of landings) actions.land(key);
    }, [landings.join()]);
    const ordered = orderedOnDesk(widgets, repaired ?? layout);
    const sceneExtra = 0;
    // Подписи под колонкой сворачиваются, когда на столе свои виджеты (поставили сами или убрали стартовые): место —
    // виджетам. Свернуть самому и «Не сворачивать» — память пульта.
    const notesChoice = useRecalled<boolean>(NOTES_FOLDED);
    // Компьютер без колонки (docs/plans/onboarding-computer.md, решение 13): стол с карточкой «Сейчас» — первый вид, тот
    // же список — второй, за «Стол / Список»; в узком окне и на телефоне — только список.
    const computer = useOnComputer();
    const deskView = useDeskView();
    const notesFolded = notesChoice ?? (layout.added.length > 0 || layout.hidden.length > 0);
    // Без колонки столу нечего показать: режимы и орбита были бы о колонке, которой нет. Виджеты «под сценой» —
    // приложения этого компьютера («Лента») — стоят и здесь, под первыми шагами: им колонка не нужна.
    // Широкий виджет «под сценой» (витрина) — во всю свою ширину, под столбцом: в столбце в 560 точек он сжимался
    // (замечание 18 после 0.18.1).
    const soloUnder = (wide: boolean) =>
        ordered
            .filter((widget) => widget.under && !!widget.wide === wide)
            .map((widget) => <WidgetOnDesk key={widget.key} widget={widget} menu={{ hide: () => actions.hide(widget.key) }} fresh={isFresh(layout, widget.key)} />);
    if (panel.noStation)
        return (
            <>
                <div class="desk-solo">
                    {banner}
                    <Shortcuts layout={layout} actions={actions} place="row" />
                    <FirstRun />
                    <ConnectFirstCard onConnect={panel.openConnect} />
                    <MicFirstCard />
                    {soloUnder(false)}
                </div>
                <div class="desk-solo-wide">{soloUnder(true)}</div>
            </>
        );
    // Виджеты «под сценой» (`under`) — сразу под колонкой или ДиВи: в ленте телефона первыми после сцены, в столбце —
    // первыми; на свободном столе их ставит DeskCanvas.
    const shown = [...ordered.filter((widget) => widget.under), ...ordered.filter((widget) => !widget.under)];
    const unders = shown.filter((widget) => widget.under);
    const others = shown.filter((widget) => !widget.under);
    const keys = shown.map((widget) => widget.key);
    const menuOf = (widget: DeskWidget, feed: boolean): WidgetMenu => ({
        hide: () => actions.hide(widget.key),
        earlier: feed && keys.indexOf(widget.key) > 0 ? () => actions.move(widget.key, -1, keys) : undefined,
        later: feed && keys.indexOf(widget.key) < keys.length - 1 ? () => actions.move(widget.key, 1, keys) : undefined,
    });
    const tile = (widget: DeskWidget, feed: boolean) => (
        <WidgetOnDesk key={widget.key} widget={widget} menu={menuOf(widget, feed)} fresh={isFresh(layout, widget.key)} />
    );

    // «Стол / Список» — посередине верхней строки (app.tsx), не здесь: в обоих видах на одном месте (владелец, 28.11).
    // На узком экране и телефоне стол — лента со сценой, список — первым. Где есть три места (решение 9), «Стол /
    // Список» ушёл: список открывает полоска «Сейчас» в чате, и широкий стол — всегда стол.
    const places = panel.role.role !== 'helper' && !VIA;
    // The one interface (docs/plans/one-interface.md, decision 4): narrower than the free desk, the desk is a list of the
    // same widgets, without the scene (board `PhApps`). The place around it draws the switch, the hint and «Сделать своё».
    if (ways?.list && !wide)
        return (
            <div class="k-apps-desk-widgets">
                {banner}
                <Shortcuts layout={layout} actions={actions} place="row" />
                <FeedDraft drafts={drafts} />
                {shown.map((widget) => tile(widget, true))}
            </div>
        );
    if (computer && deskView === 'list' && !(places && wide)) {
        return (
            <div class="now-page">
                {banner}
                <h1 class="now-page-title">{tr.now.title}</h1>
                <NowList />
            </div>
        );
    }

    // Телефон и узкое окно: лента — колонка посередине, по виджету-два выше, остальные ниже. Плитка-черновик — первой в
    // ленте (решение 9), над колонкой.
    if (!wide) {
        const above = others.slice(0, Math.min(2, Math.floor(others.length / 3)));
        const below = [...unders, ...others.slice(above.length)];
        return (
            <div class="desk-feed">
                {banner}
                <Shortcuts layout={layout} actions={actions} place="row" />
                <FeedDraft drafts={drafts} />
                {above.length > 0 && <div class="desk-feed-grid">{above.map((widget) => tile(widget, true))}</div>}
                {/* Здесь подписи сворачиваются только крестиком: сами — лишь на свободном столе со своими виджетами. */}
                <Scene room={420} notesFolded={notesChoice === true} ways={ways} />
                <div class="desk-feed-grid">
                    {below.map((widget) => tile(widget, true))}
                    <AddTile onAdd={panel.openAdd} />
                </div>
            </div>
        );
    }

    // Широкий экран: свободный стол — колонка в середине поля, виджеты там, где их поставили (этап 3).
    return (
        <>
            {/* Ярлыки — у левого края, на месте, когда стол двигают и масштабируют. */}
            <Shortcuts layout={layout} actions={actions} place="column" />
            <DeskCanvas
            widgets={shown}
            sceneExtra={sceneExtra}
            layout={layout}
            actions={actions}
            scene={<Scene room={460} notesFolded={notesFolded} ways={ways} />}
            addTile={<Making drafts={drafts} onAdd={panel.openAdd} />}
            banner={banner}
            render={(widget, menu, grip) => <WidgetOnDesk widget={widget} menu={menu} grip={grip} fresh={isFresh(layout, widget.key)} />}
            float={ways?.make}
            />
        </>
    );
}
