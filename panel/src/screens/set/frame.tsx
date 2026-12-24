// «Настройки» (docs/plans/one-interface.md, stage 6; boards `Settings`, `PhSettings`): the list on the left with its
// groups, the page on the right. On a phone the list comes first, then the page with «‹ Настройки». The address names
// the page: `#/settings/<page>/<item>`.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { Back, Frame, FrameNav, type FrameNavEntry } from '../../kit/frame';
import { Badge } from '../../kit/parts';
import { useNarrow } from '../../chat/state';
import { usePanel } from '../../shell/context';
import { type MenuEntry, useMenuApps } from '../../shell/menu-apps';
import { AppIcon } from '../../ui/app-icon';
import { tapDev } from '../../shell/dev';
import { useOfferedVersion } from '../../updates';
import { useVoiceAttention } from '../../voice/pending-voice';
import { useDictation, useDictationShown } from '../../voice/dictation';
import { useMeetings, useMeetingsShown } from '../../voice/meetings';
import { useTouch, useTouchShown } from '../../voice/touch';
import { useStationOffer } from '../desk-widgets';
import { Boundary } from '../../shell/slot';
import { pageTitle } from './page';
import { SET_GROUPS, SET_PAGES, groupTitle, isDeeper, isSetPage, type SetPageDef, type SetPageId } from './pages';
import { KExternal, KLogout, KSliders } from '../../kit/icons';
import { SearchField, Toggle } from '../../kit/parts';
import { openCube } from '../../shell/cube';
import { useFineMode, setFineMode } from '../../shell/dev';
import { ask } from '../../ui/confirm';

/** Every word asked for is among these, case and «ё» aside. */
function said(words: string, asked: string): boolean {
    const plain = (text: string) => text.toLocaleLowerCase().replace(/ё/g, 'е');
    return plain(asked)
        .split(/\s+/)
        .filter(Boolean)
        .every((part) => plain(words).includes(part));
}

/** A page matches what is asked: its title, its lead or its words (`tr.hub.settingWords`). */
function matches(id: SetPageId, asked: string): boolean {
    const page = tr.one.pages[id];
    // A page with a name of its own (ScreenWave) is found by it and by its plain words.
    return said(`${pageTitle(id)} ${page.title} ${page.lead} ${tr.hub.settingWords[id] ?? ''}`, asked);
}

/** The row of an app that keeps its settings on a tab of its own page (`contributes.panel.menu.settings`). */
const APP_ROW = 'app:';

export function SettingsPlace() {
    const panel = usePanel();
    const small = useNarrow();
    const stationOffer = useStationOffer(panel.role.role === 'helper');
    const offered = !!useOfferedVersion() || !!stationOffer;
    const voiceAsks = useVoiceAttention();
    // «Диктовка» and «Встречи» show once this computer's gateway says the app gave its hands and its ears, «Управление экраном»
    // once it is switched on as well: the list is drawn again then.
    useDictationShown();
    useMeetingsShown();
    useTouchShown();
    // A page of a feature says at its row whether the feature is on (owner 18.12, as in the sketch).
    const dictation = useDictation();
    const meetings = useMeetings();
    const touch = useTouch();
    const onOf: Partial<Record<SetPageId, boolean | undefined>> = {
        dictation: dictation?.settings.on,
        meetings: meetings ? meetings.settings.on !== false : undefined,
        touch: touch ? touch.settings.on && touch.machine.fit !== 'no' : undefined,
    };
    const [devLeft, setDevLeft] = useState<number | null>(null);
    const [find, setFind] = useState('');
    const fine = useFineMode();
    const shown = SET_PAGES.filter((page) => page.shown());
    // A page the address names opens even when its row is not in the list («Чутьё» from «Агент», a fine page by link).
    const pages = shown.filter((page) => !page.link);
    const asked_ = find.trim();
    const listed = asked_
        ? shown.filter((page) => matches(page.id, asked_))
        : shown.filter((page) => !page.unlisted && (page.group !== 'fine' || fine));
    // On a phone the address names the page: `#/settings` is the list, even when a page was open before.
    const addressed = /^#\/settings\/([^/?]+)/.exec(location.hash)?.[1];
    const asked = small ? addressed : panel.link.tab;
    const current = pages.find((page) => page.id === asked) ?? (small ? undefined : pages[0]);
    // An unknown page in the address (a page this sign-in does not see): the first page, written back to the address.
    useEffect(() => {
        if (asked && !isSetPage(asked) && !small) panel.openItem('settings', pages[0].id, null, {}, true);
    }, [asked]);
    const apps = [...useMenuApps().values()]
        .filter((app) => app.settings && (!asked_ || said(app.title, asked_)))
        .sort((one, two) => one.title.localeCompare(two.title));
    const open = (id: string) => {
        const app = id.startsWith(APP_ROW) ? apps.find((entry) => id === APP_ROW + entry.id) : undefined;
        if (app) return panel.go(app.page, app.settings);
        const link = SET_PAGES.find((page) => page.id === id)?.link;
        if (link === 'mine') return openCube('mine');
        if (link === 'home') return panel.go('home');
        if (id === 'developer') {
            const left = tapDev();
            setDevLeft(left !== null && left <= 4 ? left : null);
        }
        panel.openItem('settings', id, null, {});
    };
    const rowOf = (page: SetPageDef): FrameNavEntry => {
        const dot = (page.id === 'updates' && offered) || (page.id === 'persona' && voiceAsks);
        const dotSaid = page.id === 'persona' ? tr.voiceHome.waitDot : tr.places.newVersion;
        const on = onOf[page.id];
        // A row that leads out of the settings says so with its mark and its hint (owner 18.12).
        const away = page.link === 'mine' ? tr.hub.mine : page.link === 'home' ? tr.hub.home : null;
        return {
            id: page.id,
            title: pageTitle(page.id),
            icon: page.icon,
            said: dot ? dotSaid : away ? tr.hub.leadsAway(away) : on !== undefined ? (on ? tr.hub.on : tr.hub.off) : undefined,
            hint: away ? tr.hub.leadsAway(away) : undefined,
            accent: page.id === 'updates' && offered,
            end: away ? (
                <KExternal size={15} class="k-nav-away" />
            ) : on !== undefined && !dot ? (
                <span class={`k-nav-state${on ? ' is-on' : ''}`}>{on ? tr.hub.on : tr.hub.off}</span>
            ) :
                page.id === 'developer' && devLeft !== null ? (
                    <span class="k-small" role="status">
                        {devLeft === 0 ? tr.places.hiddenOpened : tr.places.hiddenTapsLeft(devLeft)}
                    </span>
                ) : dot ? (
                    <Badge dot accent={page.id === 'updates'} label={dotSaid} />
                ) : undefined,
        };
    };
    const appRow = (app: MenuEntry): FrameNavEntry => ({
        id: APP_ROW + app.id,
        title: app.title,
        icon: app.icon,
        picture: <AppIcon id={app.id} title={app.title} icon={app.icon} image={app.picture} size={18} quiet />,
        said: tr.hub.leadsAway(app.title),
        hint: tr.hub.leadsAway(app.title),
        end: <KExternal size={15} class="k-nav-away" />,
    });
    // «Возможности» end with the apps that keep settings of their own; each group's first row carries its caption.
    const entries: FrameNavEntry[] = SET_GROUPS.flatMap((group) => {
        const rows = [...listed.filter((page) => page.group === group).map(rowOf), ...(group === 'features' ? apps.map(appRow) : [])];
        return rows.map((row, at) => (at === 0 ? { ...row, group: groupTitle(group) } : row));
    });
    const top = (
        <>
            {/* The window's name at the top of the list, which runs from top to bottom (owner 18.12). The person's row
                that stood under it went to «Люди и доступ», tab «Мой вход» (decision 39). */}
            {!small && <h2 class="k-nav-head">{tr.one.settings}</h2>}
            {/* «Найти настройку» (H3): the pages by their titles and words, the fine ones too. */}
            <div class="k-nav-find">
                <SearchField value={find} onInput={setFind} placeholder={tr.hub.findSetting} label={tr.hub.findSetting} />
            </div>
            {asked_ && entries.length === 0 && <p class="k-sub k-nav-none">{tr.hub.findNothing}</p>}
        </>
    );
    const bottom = (
        <div class="k-nav-block k-nav-foot">
            <div class="k-nav-set">
                <label class="k-nav-item k-nav-fine" title={tr.hub.fineSub}>
                    <KSliders size={18} />
                    <span class="k-nav-title">{tr.hub.fine}</span>
                    <Toggle checked={fine} label={tr.hub.fine} onChange={setFineMode} />
                </label>
                <button type="button" class="k-nav-item k-nav-out" onClick={() => void leave()}>
                    <KLogout size={18} />
                    <span class="k-nav-title">{tr.hub.signOut}</span>
                </button>
            </div>
        </div>
    );
    const leave = async (): Promise<void> => {
        if (await ask({ title: tr.hub.signOutAsk, ok: tr.hub.signOut })) panel.signOut();
    };
    const nav = <FrameNav entries={entries} current={asked_ ? '' : (current?.id ?? '')} onPick={open} label={tr.one.settingsList} top={top} bottom={bottom} />;
    if (small && !current)
        return (
            <Frame>
                <h1 class="k-h1 k-phone-title">{tr.one.settings}</h1>
                {nav}
            </Frame>
        );
    const { Page } = current!;
    return (
        <Frame nav={small ? undefined : nav} page={`${current!.id}/${panel.link.item ?? ''}`}>
            {small && (
                <div>
                    {/* A page of its own inside a page (the spend inside «Модель»): «‹» leads back to that page. */}
                    {panel.link.item && isDeeper(current!, panel.link.item) ? (
                        <Back label={pageTitle(current!.id)} onClick={() => panel.openItem('settings', current!.id, null, {})} />
                    ) : (
                        <Back label={tr.one.settings} onClick={() => panel.openItem('settings', '', null, {})} />
                    )}
                </div>
            )}
            <Boundary key={current!.id} name={`настройки ${current!.id}`} fallback={<p class="k-sub">{tr.core.sectionFailed(pageTitle(current!.id))}</p>}>
                <Page />
            </Boundary>
        </Frame>
    );
}
