// «Стол» (docs/plans/simpler-hub.md, stage 2; earlier «Приложения» of docs/plans/one-interface.md, stage 5): today's
// desk with the 3D DiVi in the centre. Its ring's nodes open «Модель» and «Голос и слух», the DiVi opens the short setup
// of the character. «Сделать своё» is the first row of «Мои» (H1). Narrower than the free desk and on a phone the desk is a list of
// the same widgets. `#/desk/<thread>` is a project's desk. The list of what is installed and the catalog moved into the
// cube's window (screens/cube.tsx). The workshop and the tabs apps put in open by address (`#/apps/workshop/<draft>`,
// `#/apps/ext/<tab>`) in the kit's frame.

import { can } from '../api';
import { openPersona, useFaceName } from '../face/state';
import { tr } from '../i18n';
import { KBackIcon } from '../kit/icons';
import { openCube } from '../shell/cube';
import { usePanel } from '../shell/context';
import { Boundary, Contribution, useSlot } from '../shell/slot';
import { TOP_VIA } from '../via';
import { useOnComputer } from '../voice-input';
import type { OrbitWays } from './dashboard';
import { DESK_WIDE, DeskScreen, useMedia } from './desk';
import { OwnFrame } from './helper-pc';
import { WorkshopScreen } from './workshop';
import '../kit/areas/apps.css';
import '../kit/areas/work-page.css';
import '../kit/areas/workshop.css';


/**
 * The desk in the one interface: the ring leads to the settings, the DiVi to the short setup. `#/apps/desk/<thread>` is
 * a project's desk (docs/plans/widgets-apps.md, stage 2): no scene, so no ring and no DiVi.
 */
export function DeskPlace() {
    return <DeskView />;
}

/** The desk alone (`#/apps/desk?only=desk`, the phone apps, docs/plans/desk-widgets.md, «Desk only»): the whole page, the grid only. */
export function DeskAlone() {
    return <DeskView only />;
}

function DeskView({ only }: { only?: boolean }) {
    const panel = usePanel();
    const project = panel.link.section === 'desk' ? panel.link.tab || undefined : undefined;
    const wide = useMedia(DESK_WIDE);
    const computer = useOnComputer();
    const name = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    const t = tr.apps;
    const orbit: OrbitWays = {
        open: (key) => (key === 'brain' ? panel.go('settings', 'thinking') : key === 'ear' ? panel.go('settings', 'voice', 'hearing') : panel.go('settings', 'persona')),
        label: (key, title, value, where) => t.nodeLabel(title, value, where, key === 'brain' ? t.nodeModel : key === 'ear' ? t.nodeHearing : t.nodeVoice),
    };
    // The DiVi stands in the centre on a computer; a speaker's drawing keeps showing the question's path.
    const figure = computer ? { open: openPersona, label: t.figureLabel(name) } : undefined;
    // Each desk its own screen: a move between desks starts it afresh (its view, the places it gave).
    const ways = project ? {} : { orbit, figure };
    if (wide && !only)
        return (
            <Boundary key="desk" name="стол" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.desk)}</p>}>
                <DeskScreen key={project ?? 'mine'} project={project} ways={ways} />
            </Boundary>
        );
    return (
        <div class={`k-apps-phone${only ? ' desk-only' : ''}`}>
            <h1 class="k-hide">{tr.one.desk}</h1>
            <div class="k-apps-desk-scroll">
                <Boundary key="desk" name="стол" fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.desk)}</p>}>
                    <DeskScreen key={project ?? 'mine'} project={project} ways={{ ...ways, list: true, only }} />
                </Boundary>
                {!only && <p class="k-apps-desk-hint">{t.deskHint}</p>}
            </div>
        </div>
    );
}

/** The frame of the workshop and of an app's own tab: «‹ Мои» back to the cube's list. */
function Deeper({ children, back = true }: { children: preact.ComponentChildren; back?: boolean }) {
    return (
        <div class="k-place k-deeper">
            {back && (
                <button type="button" class="k-work-back" onClick={() => openCube('mine')}>
                    <KBackIcon size={16} />
                    {tr.hub.mine}
                </button>
            )}
            {children}
        </div>
    );
}

/** «Приложения», link-only now: the workshop (`#/apps/workshop/<draft>`) and the tabs apps put in (`#/apps/ext/<tab>`). */
export function AppsPlace() {
    const panel = usePanel();
    const tab = panel.link.tab;
    const extra = useSlot('house.tabs');
    if (tab === 'workshop') return <Deeper back={TOP_VIA || !panel.link.item}>{TOP_VIA ? <OwnFrame page="workshop" title={tr.one.workshop} /> : <WorkshopScreen />}</Deeper>;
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
    // The list and the catalog are the cube's now, the desk is a place of its own (shell/links.ts leads there).
    return <DeskPlace />;
}
