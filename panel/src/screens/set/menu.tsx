// «Меню» (docs/plans/app-places.md): which apps the person sees at the left and at the bottom, both lists side by side, and
// where a new app goes. The same rows as in the small window beside the list (shell/places-menu.tsx).

import { useEffect } from 'preact/hooks';

import { tr } from '../../i18n';
import { Section, Segments } from '../../kit/parts';
import { type AfterInstall, PLACES_KEY } from '../../shell/app-places';
import { loadPanelMemory, memoryRead, remember } from '../../shell/memory';
import { placesNow, usePlaces } from '../../shell/menu-apps';
import { PlacesList } from '../../shell/places-menu';
import { SetPage } from './page';

/** «Как просит приложение» is the absence of a choice. */
const AS_ASKED = 'asked';

export function MenuSetPage() {
    const t = tr.appPlaces;
    const { after } = usePlaces();
    // Another screen may have moved the apps since: the person goes on from there.
    useEffect(() => void loadPanelMemory(), []);
    const put = (next: AfterInstall | typeof AS_ASKED): void => {
        const { after: _was, ...places } = placesNow();
        remember(PLACES_KEY, next === AS_ASKED ? places : { ...places, after: next });
    };
    return (
        <SetPage id="menu">
            <div class="k-places-two">
                <Section title={t.side}>
                    <div class="k-group is-plain">
                        <PlacesList where="side" />
                    </div>
                    <p class="k-places-note">{t.sideNote}</p>
                </Section>
                <Section title={t.dock}>
                    <div class="k-group is-plain">
                        <PlacesList where="dock" />
                    </div>
                    <p class="k-places-note">{t.dockEverywhere}</p>
                </Section>
            </div>
            <Section title={t.newApps} group>
                <div class="k-row k-places-after">
                    <span class="k-row-main">
                        <span class="k-row-t">{t.after}</span>
                        <span class="k-row-s">{t.afterAbout}</span>
                    </span>
                    <span class="k-row-end">
                        <Segments<AfterInstall | typeof AS_ASKED>
                            role="group"
                            size="sm"
                            label={t.after}
                            value={after ?? AS_ASKED}
                            onChange={put}
                            items={[
                                { id: AS_ASKED, label: t.afterAsks, disabled: !memoryRead() },
                                { id: 'side', label: t.afterSide, disabled: !memoryRead() },
                                { id: 'none', label: t.afterNone, disabled: !memoryRead() },
                            ]}
                        />
                    </span>
                </div>
            </Section>
        </SetPage>
    );
}
