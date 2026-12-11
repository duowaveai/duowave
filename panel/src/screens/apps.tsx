// «Приложения» (docs/plans/one-interface.md, stage 5; boards `PcDesk`, `PcList`, `PcCatalog`, `PhApps`): the switch
// «Стол · Список · Каталог» on the left of the top bar, on a phone a full-width row at the top of the place. «Стол» is
// today's desk with the 3D DiVi in the centre (the owner's decision 5): its ring's nodes open «Модель» and «Голос и
// слух», the DiVi opens the short setup of the character, «Сделать своё» leads to the chat. Narrower than the free desk
// and on a phone the desk is a list of the same widgets. «Список» is everything installed (apps-list.tsx), «Каталог» is
// the store (magicplace/section.tsx; the name MagicPlace stays with its site). The workshop and the tabs apps put into
// «Приложения» open by address (`#/apps/workshop/<draft>`, `#/apps/ext/<tab>`) in the kit's frame.

import { can } from '../api';
import { openPersona, useFaceName } from '../face/state';
import { tr } from '../i18n';
import { Back } from '../kit/frame';
import { KPlus } from '../kit/icons';
import { Badge, Button, Segments } from '../kit/parts';
import { MagicPlaceSection } from '../magicplace/section';
import { useUpdatesCount } from '../magicplace/widget';
import { usePanel } from '../shell/context';
import { Boundary, Contribution, useSlot } from '../shell/slot';
import { TOP_VIA } from '../via';
import { useOnComputer } from '../voice-input';
import { AppsList } from './apps-list';
import type { OrbitWays } from './dashboard';
import { DESK_WIDE, DeskScreen, useMedia } from './desk';
import { OwnFrame } from './helper-pc';
import { WorkshopScreen } from './workshop';
import '../kit/areas/apps.css';

import { VIEWS, appsViewOf, type AppsView } from './apps-view';

export { appsShowsDesk, appsViewOf, isAppsView, type AppsView } from './apps-view';

/** «Стол · Список · Каталог». The list carries the number of updates: the update stands on top of it (board `PcList`). */
function Switch({ fill }: { fill?: boolean }) {
    const panel = usePanel();
    const view = appsViewOf(panel.link.tab);
    const updates = useUpdatesCount();
    const t = tr.one;
    const items = VIEWS.filter((id) => id !== 'catalog' || can('station.view')).map((id) => ({
        id,
        label: id === 'desk' ? t.desk : id === 'list' ? t.list : t.catalog,
        badge: id === 'list' && updates > 0 ? <Badge count={updates} label={tr.magicplace.widgetUpdates(updates)} /> : undefined,
    }));
    return <Segments<AppsView> role="group" fill={fill} label={t.appsViews} value={view} onChange={(id) => panel.go('apps', id)} items={items} />;
}

/**
 * The switch on the left of the top bar, on a computer. On a phone the top bar has no left part: the switch stands at
 * the top of the place (`PhoneSwitch`). Its voice phrases («открой стол», «открой каталог») live in the dock.
 */
export function AppsSwitch() {
    return (
        <div class="k-apps-top-switch">
            <h1 class="k-hide">{tr.one.apps}</h1>
            <Switch />
        </div>
    );
}

/** The switch as a full-width row at the top of the place, on a phone (board `PhApps`). */
function PhoneSwitch() {
    return (
        <div class="k-apps-phone-switch">
            <h1 class="k-hide">{tr.one.apps}</h1>
            <Switch fill />
        </div>
    );
}

/** «Сделать своё»: what the person wants made is said in the chat (board `PcDesk`); on a project's desk, in its chat. */
function MakeOwn({ wide, project }: { wide?: boolean; project?: string }) {
    const panel = usePanel();
    return (
        <Button kind="dark" wide={wide} icon={<KPlus size={16} />} onClick={() => (project ? panel.go('projects', project) : panel.go('chat'))}>
            {tr.apps.makeOwn}
        </Button>
    );
}

/**
 * The desk in the one interface: the ring leads to the settings, the DiVi to the short setup. `#/apps/desk/<thread>` is
 * a project's desk (docs/plans/widgets-apps.md, stage 2): no scene, so no ring and no DiVi.
 */
function Desk() {
    const panel = usePanel();
    const project = appsViewOf(panel.link.tab) === 'desk' ? panel.link.item || undefined : undefined;
    const wide = useMedia(DESK_WIDE);
    const computer = useOnComputer();
    const name = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    const t = tr.apps;
    const orbit: OrbitWays = {
        open: (key) => (key === 'brain' ? panel.go('settings', 'model') : key === 'ear' ? panel.go('settings', 'voice', 'hearing') : panel.go('settings', 'voice')),
        label: (key, title, value, where) => t.nodeLabel(title, value, where, key === 'brain' ? t.nodeModel : key === 'ear' ? t.nodeHearing : t.nodeVoice),
    };
    // The DiVi stands in the centre on a computer; a speaker's drawing keeps showing the question's path.
    const figure = computer ? { open: openPersona, label: t.figureLabel(name) } : undefined;
    // Each desk its own screen: a move between desks starts it afresh (its view, the places it gave).
    const ways = project ? {} : { orbit, figure };
    if (wide)
        return (
            <Boundary key="desk" name="стол" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.desk)}</p>}>
                <DeskScreen key={project ?? 'mine'} project={project} ways={{ ...ways, make: <MakeOwn project={project} /> }} />
            </Boundary>
        );
    return (
        <div class="k-apps-phone">
            <PhoneSwitch />
            <div class="k-apps-desk-scroll">
                <Boundary key="desk" name="стол" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.desk)}</p>}>
                    <DeskScreen key={project ?? 'mine'} project={project} ways={{ ...ways, list: true }} />
                </Boundary>
                <p class="k-apps-desk-hint">{t.deskHint}</p>
            </div>
            <div class="k-apps-make-row">
                <MakeOwn wide project={project} />
            </div>
        </div>
    );
}

/** The frame of what opens deeper than the three views: «‹ Приложения» back to the list. */
function Deeper({ children }: { children: preact.ComponentChildren }) {
    const panel = usePanel();
    return (
        <div class="k-place">
            <div>
                <Back label={tr.one.apps} onClick={() => panel.go('apps', 'list')} />
            </div>
            {children}
        </div>
    );
}

/** The place «Приложения». */
export function AppsPlace() {
    const panel = usePanel();
    const tab = panel.link.tab;
    const extra = useSlot('house.tabs');
    if (tab === 'workshop') return <Deeper>{TOP_VIA ? <OwnFrame page="workshop" title={tr.one.workshop} /> : <WorkshopScreen />}</Deeper>;
    if (tab === 'ext') {
        const contributed = extra.find((entry) => entry.key === panel.link.item);
        return (
            <Deeper>
                {contributed ? (
                    <Contribution entry={contributed} fallback={<p class="k-sub">{tr.skills.contributedFailed(contributed.title ?? contributed.id, contributed.plugin)}</p>} />
                ) : (
                    <p class="k-sub">{tr.one.fromApp}</p>
                )}
            </Deeper>
        );
    }
    const view = appsViewOf(tab);
    if (view === 'desk') return <Desk />;
    return (
        <div class={`k-place ${view === 'catalog' ? 'k-apps-catalog' : 'k-apps-list'}`}>
            <PhoneSwitch />
            {view === 'catalog' ? (
                <Boundary key="catalog" name="каталог" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.catalog)}</p>}>
                    <MagicPlaceSection />
                </Boundary>
            ) : (
                <Boundary key="list" name="список приложений" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.list)}</p>}>
                    <AppsList extra={extra.map((entry) => ({ key: entry.key, title: entry.title ?? entry.id }))} />
                </Boundary>
            )}
        </div>
    );
}
