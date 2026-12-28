// «Настройки» (docs/plans/settings-simple.md): the list on the left, nine pages and two rows that lead out, and the page on
// the right. On a phone the list comes first, then the page with «‹ Настройки». The address names the page and, when the
// search led there, its row: `#/settings/<page>/<item>?row=<row>`.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { Back, Frame, FrameNav, type FrameNavEntry } from '../../kit/frame';
import { KExternal, KLogout } from '../../kit/icons';
import { FoldAsked } from '../../kit/more';
import { Badge, SearchField } from '../../kit/parts';
import { useNarrow } from '../../chat/state';
import { usePanel } from '../../shell/context';
import { openCube } from '../../shell/cube';
import { useMenuApps } from '../../shell/menu-apps';
import { Boundary } from '../../shell/slot';
import { ask } from '../../ui/confirm';
import { useOfferedVersion } from '../../updates';
import { useDictationShown } from '../../voice/dictation';
import { useMeetingsShown } from '../../voice/meetings';
import { useVoiceAttention } from '../../voice/pending-voice';
import { useTouchShown } from '../../voice/touch';
import { useStationOffer } from '../desk-widgets';
import { pageTitle } from './page';
import { SET_GROUPS, SET_PAGES, isDeeper, isSetPage, type SetPageDef, type SetPageId } from './pages';
import { ROW, type SetRow, rowPlace, rowsShown, said, useAskedRow } from './rows';
import { useMenuWords } from './menu-words';
import '../../kit/areas/more.css';

/** A page matches what is asked: its title, its lead or its words (`tr.hub.settingWords`). */
function matches(id: SetPageId, asked: string): boolean {
    const page = tr.one.pages[id];
    // A page with a name of its own (ScreenWave) is found by it and by its plain words.
    return said(`${pageTitle(id)} ${page.title} ${page.lead} ${tr.hub.settingWords[id] ?? ''}`, asked);
}

/** As many rows as the search shows under the pages it found. */
const FOUND = 12;

export function SettingsPlace() {
    const panel = usePanel();
    const small = useNarrow();
    const stationOffer = useStationOffer(panel.role.role === 'helper');
    const offered = !!useOfferedVersion() || !!stationOffer;
    const voiceAsks = useVoiceAttention();
    // «Возможности» show once this computer's gateway says the app gave its hands and its ears: the list is drawn again then.
    useDictationShown();
    useMeetingsShown();
    useTouchShown();
    const words = useMenuWords(small);
    const row = useAskedRow();
    const [find, setFind] = useState('');
    const apps = [...useMenuApps().values()].filter((app) => app.settings).sort((one, two) => one.title.localeCompare(two.title));
    // The apps' own settings stand on «Возможности»: with them the page is there even on a hub with no features.
    const seen = (page: SetPageDef) => page.shown() || (page.id === 'features' && apps.length > 0);
    const pages = SET_PAGES.filter((page) => !page.link && seen(page));
    const asked_ = find.trim();
    // On a phone the address names the page: `#/settings` is the list, even when a page was open before.
    const addressed = /^#\/settings\/([^/?]+)/.exec(location.hash)?.[1];
    const asked = small ? addressed : panel.link.tab;
    const current = pages.find((page) => page.id === asked) ?? (small ? undefined : pages[0]);
    const item = panel.link.item;
    // An unknown page in the address (a page this sign-in does not see): the first page, written back to the address.
    useEffect(() => {
        if (asked && !isSetPage(asked) && !small) panel.openItem('settings', pages[0].id, null, {}, true);
    }, [asked]);
    const open = (id: string) => {
        const link = SET_PAGES.find((page) => page.id === id)?.link;
        if (link === 'mine') return openCube('mine');
        if (link === 'home') return panel.go('home');
        panel.openItem('settings', id, null, {});
    };
    const openRow = (found: SetRow) => panel.openItem('settings', found.page, found.item ?? null, { [ROW]: found.id });
    const rowOf = (page: SetPageDef): FrameNavEntry => {
        const dotSaid =
            page.id === 'app' && offered ? tr.places.newVersion : page.id === 'persona' && voiceAsks ? tr.voiceHome.waitDot : words.trouble[page.id];
        // A row that leads out of the settings says so with its mark and its hint (owner 18.12).
        const away = page.link === 'mine' ? tr.hub.mine : page.link === 'home' ? tr.hub.home : null;
        const value = small ? words.value[page.id] : undefined;
        return {
            id: page.id,
            title: pageTitle(page.id),
            icon: page.icon,
            said: dotSaid ?? (away ? tr.hub.leadsAway(away) : value),
            hint: away ? tr.hub.leadsAway(away) : undefined,
            accent: page.id === 'app' && offered,
            end: dotSaid ? (
                <Badge dot accent={page.id === 'app'} label={dotSaid} />
            ) : away ? (
                <KExternal size={15} class="k-nav-away" />
            ) : value ? (
                <span class="k-nav-value">{value}</span>
            ) : undefined,
        };
    };
    const entries: FrameNavEntry[] = SET_GROUPS.flatMap((group) =>
        SET_PAGES.filter((page) => page.group === group && !page.parent && seen(page)).map((page, at) =>
            at === 0 ? { ...rowOf(page), apart: group === 'away' ? ('gap' as const) : ('phone' as const) } : rowOf(page),
        ),
    );
    // «Найти настройку»: the pages, the apps' own settings, and every row by its name, those in «Дополнительно» too.
    const hits = asked_
        ? [
              ...SET_PAGES.filter((page) => seen(page) && matches(page.id, asked_)).map((page) => ({
                  id: `page:${page.id}`,
                  title: pageTitle(page.id),
                  sub: page.parent ? pageTitle(page.parent) : tr.one.settings,
                  act: () => open(page.id),
              })),
              ...apps
                  .filter((app) => said(app.title, asked_))
                  .map((app) => ({ id: `app:${app.id}`, title: app.title, sub: pageTitle('features'), act: () => panel.go(app.page, app.settings) })),
              ...rowsShown(panel)
                  .filter((found) => said(`${found.title()} ${found.words?.() ?? ''}`, asked_))
                  .slice(0, FOUND)
                  .map((found) => ({ id: `row:${found.id}`, title: found.title(), sub: rowPlace(found, pageTitle), act: () => openRow(found) })),
          ]
        : null;
    const top = (
        <>
            {/* The window's name at the top of the list, which runs from top to bottom (owner 18.12). */}
            {!small && <h2 class="k-nav-head">{tr.one.settings}</h2>}
            <div class="k-nav-find">
                <SearchField value={find} onInput={setFind} placeholder={tr.hub.findSetting} label={tr.hub.findSetting} />
            </div>
            {hits && (
                <div class="k-nav-hits" role="group" aria-label={tr.hub.findSetting}>
                    {hits.map((hit) => (
                        <button key={hit.id} type="button" class="k-nav-hit" onClick={hit.act}>
                            <span class="k-nav-hit-t">{hit.title}</span>
                            <span class="k-nav-hit-s">{hit.sub}</span>
                        </button>
                    ))}
                    {hits.length === 0 && <p class="k-sub k-nav-none">{tr.hub.findNothing}</p>}
                </div>
            )}
        </>
    );
    const leave = async (): Promise<void> => {
        if (await ask({ title: tr.hub.signOutAsk, ok: tr.hub.signOut })) panel.signOut();
    };
    const bottom = (
        <div class="k-nav-block k-nav-foot">
            <div class="k-nav-set">
                <button type="button" class="k-nav-item k-nav-out" onClick={() => void leave()}>
                    <KLogout size={18} />
                    <span class="k-nav-title">{tr.hub.signOut}</span>
                </button>
            </div>
        </div>
    );
    // A page inside one of the nine keeps its page lit in the list.
    const lit = current?.parent ?? current?.id ?? '';
    const nav = <FrameNav entries={hits ? [] : entries} current={lit} onPick={open} label={tr.one.settingsList} top={top} bottom={hits ? undefined : bottom} />;
    if (small && !current)
        return (
            <Frame>
                <h1 class="k-h1 k-phone-title">{tr.one.settings}</h1>
                {nav}
            </Frame>
        );
    const { Page } = current!;
    // «‹»: from a page inside a page to that page, on a phone from a page to the list.
    const inside = !!item && isDeeper(current!, item);
    const back = inside ? current!.id : current!.parent;
    return (
        <Frame nav={small ? undefined : nav} page={`${current!.id}/${item ?? ''}`}>
            {back ? (
                <div class="k-page-back">
                    <Back label={pageTitle(back)} onClick={() => panel.openItem('settings', back, null, {})} />
                </div>
            ) : (
                small && (
                    <div>
                        <Back label={tr.one.settings} onClick={() => panel.openItem('settings', '', null, {})} />
                    </div>
                )
            )}
            <FoldAsked.Provider value={!!row?.deep}>
                <Boundary key={current!.id} name={`настройки ${current!.id}`} fallback={<p class="k-sub">{tr.core.sectionFailed(pageTitle(current!.id))}</p>}>
                    <Page />
                </Boundary>
            </FoldAsked.Provider>
        </Frame>
    );
}
