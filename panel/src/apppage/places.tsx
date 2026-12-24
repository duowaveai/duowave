// «Где показывать» on an app's page (docs/plans/app-places.md; docs/plans/app-windows.md, «The page»): in the list on
// the left, in the dock, its shortcut and its widgets on the desk. Right after an install it grows into the page.

import { tr } from '../i18n';
import { Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { AppPlacesSection } from '../shell/places-menu';
import { STARTING_SHORTCUTS, onDesk, useDeskLayout, useWidgets } from '../shell/widgets';
import { WinRow } from '../ui/sheet';
import type { PageModel } from './model';

export function PlacesPart({ page, grow, onAll }: { page: PageModel; grow?: boolean; onAll: () => void }) {
    const panel = usePanel();
    const role = panel.role.role;
    const [desk, deskDo] = useDeskLayout(role);
    const widgets = useWidgets(role, panel.health).filter((widget) => widget.plugin === `package.${page.id}`);
    const shortcuts = desk.shortcuts ?? STARTING_SHORTCUTS;
    const rows = [
        ...widgets.map((widget) => {
            const title = widgets.length > 1 && widget.title ? widget.title : tr.appPage.placesWidget;
            return (
                <WinRow key={widget.key} title={title}>
                    <Toggle checked={onDesk(widget, desk)} label={title} onChange={(on) => (on ? deskDo.add(widget.key) : deskDo.hide(widget.key))} />
                </WinRow>
            );
        }),
        // The shortcuts of the desk are a bar of their own, switched on in the settings (docs/plans/menu-scheme.md).
        ...(desk.shortcutsBar
            ? [
                  <WinRow key="shortcut" title={tr.desk.shortcutOnDesk} sub={tr.desk.shortcutOnDeskAbout}>
                      <Toggle
                          checked={shortcuts.includes(page.id)}
                          label={tr.desk.shortcutOnDesk}
                          onChange={(on) => deskDo.shortcuts(on ? [...shortcuts.filter((id) => id !== page.id), page.id] : shortcuts.filter((id) => id !== page.id))}
                      />
                  </WinRow>,
              ]
            : []),
    ];
    return (
        <div class={grow ? 'k-ap-grow' : 'k-ap-keep'}>
            <AppPlacesSection id={page.id} onAll={onAll}>
                {rows.length > 0 ? rows : undefined}
            </AppPlacesSection>
        </div>
    );
}
