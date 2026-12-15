// «Настройки» (docs/plans/one-interface.md, stage 6; boards `Settings`, `PhSettings`): the list on the left with its
// groups, the page on the right. On a phone the list comes first, then the page with «‹ Настройки». The address names
// the page: `#/settings/<page>/<item>`.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../../i18n';
import { Back, Frame, FrameNav, type FrameNavEntry } from '../../kit/frame';
import { Badge } from '../../kit/parts';
import { useNarrow } from '../../chat/state';
import { usePanel } from '../../shell/context';
import { tapDev } from '../../shell/dev';
import { useOfferedVersion } from '../../updates';
import { useVoiceAttention } from '../../voice/pending-voice';
import { useDictationShown } from '../../voice/dictation';
import { useMeetingsShown } from '../../voice/meetings';
import { useTouchShown } from '../../voice/touch';
import { useStationOffer } from '../desk-widgets';
import { Boundary } from '../../shell/slot';
import { SET_PAGES, groupTitle, isDeeper, isSetPage } from './pages';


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
    const [devLeft, setDevLeft] = useState<number | null>(null);
    const pages = SET_PAGES.filter((page) => page.shown());
    // On a phone the address names the page: `#/settings` is the list, even when a page was open before.
    const addressed = /^#\/settings\/([^/?]+)/.exec(location.hash)?.[1];
    const asked = small ? addressed : panel.link.tab;
    const current = pages.find((page) => page.id === asked) ?? (small ? undefined : pages[0]);
    // An unknown page in the address (a page this sign-in does not see): the first page, written back to the address.
    useEffect(() => {
        if (asked && !isSetPage(asked) && !small) panel.openItem('settings', pages[0].id, null, {}, true);
    }, [asked]);
    const open = (id: string) => {
        if (id === 'developer') {
            const left = tapDev();
            setDevLeft(left !== null && left <= 4 ? left : null);
        }
        panel.openItem('settings', id, null, {});
    };
    const entries: FrameNavEntry[] = pages.map((page, at) => {
        const group = page.group && page.group !== pages[at - 1]?.group ? groupTitle(page.group) : undefined;
        const dot = (page.id === 'updates' && offered) || (page.id === 'voice' && voiceAsks);
        const dotSaid = page.id === 'voice' ? tr.voiceHome.waitDot : tr.places.newVersion;
        return {
            id: page.id,
            title: tr.one.pages[page.id].title,
            icon: page.icon,
            group,
            said: dot ? dotSaid : undefined,
            end:
                page.id === 'developer' && devLeft !== null ? (
                    <span class="k-small" role="status">
                        {devLeft === 0 ? tr.places.hiddenOpened : tr.places.hiddenTapsLeft(devLeft)}
                    </span>
                ) : dot ? (
                    <Badge dot label={dotSaid} />
                ) : undefined,
        };
    });
    const nav = <FrameNav entries={entries} current={current?.id ?? ''} onPick={open} label={tr.one.settingsList} />;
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
                        <Back label={tr.one.pages[current!.id].title} onClick={() => panel.openItem('settings', current!.id, null, {})} />
                    ) : (
                        <Back label={tr.one.settings} onClick={() => panel.openItem('settings', '', null, {})} />
                    )}
                </div>
            )}
            <Boundary key={current!.id} name={`настройки ${current!.id}`} fallback={<p class="k-sub">{tr.core.sectionFailed(tr.one.pages[current!.id].title)}</p>}>
                <Page />
            </Boundary>
        </Frame>
    );
}
