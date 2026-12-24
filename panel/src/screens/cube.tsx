// The cube's window (docs/plans/simpler-hub.md, decision 10; a first version): «Мои» — everything installed, with the
// connections and the sets — and «Каталог», the store. It opens from the cube in the top bar and by the old addresses
// of the list and the catalog (`#/cube/<tab>/<item>`, shell/links.ts). Inside, the list and the catalog read the link
// of the cube, so a package's card opens and closes in the window as it did in «Приложения».

import { can } from '../api';
import { tr } from '../i18n';
import { MagicPlaceSection } from '../magicplace/section';
import { useUpdatesCount } from '../magicplace/widget';
import { closeCube, openCube, useCube, type CubeTab } from '../shell/cube';
import { PanelContext, usePanel } from '../shell/context';
import { Boundary, useSlot } from '../shell/slot';
import { Sheet } from '../ui/sheet';
import { AppsList } from './apps-list';
import '../kit/areas/apps.css';
import '../kit/areas/set-window.css';
import '../kit/areas/cube.css';

export function CubeWindow() {
    const panel = usePanel();
    const cube = useCube();
    const updates = useUpdatesCount();
    const extra = useSlot('house.tabs');
    const t = tr.hub;
    // The list and the catalog read their item from the link: inside the window the link is the cube's own.
    const inside = { ...panel, link: { section: 'cube', tab: cube.tab, item: cube.item ?? undefined, query: cube.query } };
    const tabs = [
        // The number of updates stands in the tab's own words: the window's tabs have no badge.
        { id: 'mine' as CubeTab, label: updates > 0 ? t.mineUpdates(updates) : t.mine },
        ...(can('station.view') ? [{ id: 'catalog' as CubeTab, label: t.catalog }] : []),
    ];
    return (
        <Sheet<CubeTab> title={t.cube} place={cube.tab === 'catalog' ? t.catalog : t.mine} big tabs={tabs} tab={cube.tab} onTab={(id) => openCube(id)} onClose={closeCube}>
            <div class="k-cube">
                <PanelContext.Provider value={inside}>
                    {cube.tab === 'catalog' ? (
                        <Boundary key="catalog" name="каталог" fallback={<p class="k-sub">{tr.core.sectionFailed(t.catalog)}</p>}>
                            <MagicPlaceSection />
                        </Boundary>
                    ) : (
                        <Boundary key="mine" name="мои" fallback={<p class="k-sub">{tr.core.sectionFailed(t.mine)}</p>}>
                            <AppsList extra={extra.map((entry) => ({ key: entry.key, title: entry.title ?? entry.id }))} />
                        </Boundary>
                    )}
                </PanelContext.Provider>
            </div>
        </Sheet>
    );
}
