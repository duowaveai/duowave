// «Для разработчиков»: the developer layer and its hidden options. Not drawn: built in stage 8 from the kit. With the
// developer layer on, the kit's own page (stage 1) opens from here: `#/settings/developer/kit`. Eight taps on the page's
// title open the hidden options (docs/plans/settings-simple.md: the row in the list went, and the taps with it).

import { useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { KCode } from '../../kit/icons';
import { Row, Section, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { tapDev, useDevMode } from '../../shell/dev';
import { KitPage } from '../kit-page';
import { DevPage } from '../places';
import { SetPage } from './page';

export function DeveloperPage() {
    const panel = usePanel();
    const dev = useDevMode();
    /** How many taps are left, said from the fourth one on; 0 — they have just opened. */
    const [left, setLeft] = useState<number | null>(null);
    const tap = () => {
        const next = tapDev();
        setLeft(next !== null && next <= 4 ? next : null);
    };
    if (dev && panel.link.item === 'kit')
        return (
            <SetPage id="developer" lead={tr.kit.page.lead}>
                <KitPage />
            </SetPage>
        );
    return (
        <SetPage id="developer" title={<span onClick={tap}>{tr.one.pages.developer.title}</span>} lead={tr.one.pages.developer.lead}>
            {left !== null && (
                <p class="k-sub" role="status">
                    {left === 0 ? tr.places.hiddenOpened : tr.places.hiddenTapsLeft(left)}
                </p>
            )}
            <DevPage />
            {dev && (
                <Section group>
                    <Row icon={<Tile><KCode size={16} /></Tile>} title={tr.kit.page.title} sub={tr.kit.page.lead} onClick={() => panel.go('settings', 'developer', 'kit')} />
                </Section>
            )}
        </SetPage>
    );
}
