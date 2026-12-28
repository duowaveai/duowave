// «Приложение» (docs/plans/settings-simple.md): how DuoWave looks and how it is updated. In sight: light or dark as pictures,
// the background, the language, start at login, the version. In the fold: the themes, the order of the menu, the strip of
// shortcuts, keep-awake, the first steps, «Для разработчиков». On a hub that runs on the speaker the page says how much
// room is left there, and the fold has where the hub runs and the way back to Yandex.

import { useState } from 'preact/hooks';

import { api, can, type PlacementHealth } from '../../api';
import { openLanguage } from '../../face/state';
import { tr, useLanguage } from '../../i18n';
import { KComputer, KGlobe } from '../../kit/icons';
import { More } from '../../kit/more';
import { Note, Row, Section, Tile, Toggle } from '../../kit/parts';
import { usePoll } from '../../poll';
import { usePanel } from '../../shell/context';
import { Backgrounds, ModePictures, ThemeRows } from '../../shell/theme-picker';
import { VIA } from '../../via';
import { UpdatesPage } from '../places';
import { FirstStepsRow, ShortcutsRow, ownName } from '../settings';
import { BackToYandex } from '../stations';
import { useKeepAwake, useLaunchAtLogin } from '../this-computer';
import { SetPage } from './page';
import { ROW } from './rows';
import '../../kit/areas/set-app.css';

export function AppSetPage() {
    const panel = usePanel();
    const t = tr.setPages.app;
    const language = useLanguage();
    const login = useLaunchAtLogin();
    const awake = useKeepAwake();
    const onSpeaker = panel.health?.placement?.role === 'station';
    const mayEdit = can('settings.edit');
    return (
        <SetPage id="app">
            <ModePictures />
            <Backgrounds />
            <Section label={tr.one.pages.app.title} group>
                <Row
                    icon={
                        <Tile>
                            <KGlobe size={16} />
                        </Tile>
                    }
                    title={t.language}
                    sub={t.languageSub}
                    value={<span lang={language}>{ownName(language)}</span>}
                    onClick={openLanguage}
                />
                {login.shown && (
                    <Row
                        icon={
                            <Tile>
                                <KComputer size={16} />
                            </Tile>
                        }
                        title={tr.setMain.launchAtLogin}
                        sub={tr.setMain.launchAtLoginSub}
                        end={<Toggle checked={login.on} label={tr.setMain.launchAtLogin} busy={login.busy} disabled={!mayEdit} onChange={login.set} />}
                    />
                )}
            </Section>
            {login.problem && <Note tone="danger">{login.problem}</Note>}
            <UpdatesPage />
            {onSpeaker && <SpeakerRoom />}
            <More id="app" inside={onSpeaker ? t.moreSpeaker : awake.shown ? t.more : t.moreBrowser}>
                <Section title={t.look} group>
                    <ThemeRows />
                    {can('station.view') && <Row title={t.menu} sub={t.menuSub} onClick={() => panel.go('settings', 'menu')} />}
                    <ShortcutsRow />
                </Section>
                {onSpeaker && (
                    <Section title={t.speaker} group>
                        {can('connectors.view') && <Row title={tr.helpers.hubTitle} sub={t.hubSub} onClick={() => panel.openItem('settings', 'privacy', null, { [ROW]: 'hub' })} />}
                        {can('station.mode') && panel.health?.panelMode !== 'relay' && <BackToYandex />}
                    </Section>
                )}
                <Section title={t.other} group>
                    {awake.shown && (
                        <Row
                            title={tr.setMain.keepAwake}
                            sub={tr.setMain.keepAwakeSub}
                            end={<Toggle checked={awake.on} label={tr.setMain.keepAwake} busy={awake.busy} disabled={!mayEdit} onChange={awake.set} />}
                        />
                    )}
                    {/* The first steps open only in the gateway's own panel (app.tsx). */}
                    {mayEdit && !VIA && <FirstStepsRow />}
                    <Row title={tr.one.pages.developer.title} sub={t.developerSub} onClick={() => panel.go('settings', 'developer')} />
                </Section>
                {awake.problem && <Note tone="danger">{awake.problem}</Note>}
            </More>
        </SetPage>
    );
}

/** «На самой колонке»: how much storage and how much RAM is free on the speaker the hub runs on. */
function SpeakerRoom() {
    const t = tr.setPages.app;
    const [health, setHealth] = useState<PlacementHealth | null>(null);
    usePoll({
        every: 30_000,
        read: () =>
            api.placement().then(
                (view) => setHealth(view.health),
                () => undefined,
            ),
    });
    const data = health?.data;
    const ram = health?.memory;
    if (!data && ram?.availableKb === undefined) return null;
    const mb = (kb: number): string => t.mb(Math.round(kb / 1024));
    const room = (title: string, free: number, total?: number) => (
        <Row
            title={title}
            end={
                <span class="k-free">
                    {!!total && (
                        <span class="k-free-bar" aria-hidden="true">
                            <span style={{ width: `${Math.min(100, Math.max(0, 100 - (free / total) * 100))}%` }} />
                        </span>
                    )}
                    <span class="k-row-value">{total ? tr.device.freeOf(mb(free), mb(total)) : tr.device.memFree(mb(free))}</span>
                </span>
            }
        />
    );
    return (
        <Section title={t.onSpeaker} group>
            {data && room(t.storage, data.freeKb, data.totalKb)}
            {ram?.availableKb !== undefined && room(t.ram, ram.availableKb, ram.totalKb)}
        </Section>
    );
}
