// «Настройки этого Мака» (docs/plans/hub-and-devices.md, «The list and the pages»; board `AMac`): what belongs to the
// computer the panel is open on and is changed only on it. The microphone and the key; the row of «Возможности», the page of
// dictation, the meetings and ScreenWave; start, sleep and the version. All of it is this computer's own gateway's, asked
// past the pass when the hub is another device. Seen from another device the block says where to go instead.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { can, type HomeDevice } from '../api';
import { pairOf, type DeviceWord } from '../device-word';
import { useOwnHealth } from '../home-devices';
import { tr } from '../i18n';
import { KComputer, KMic, KPlay, KSliders, KSparkle, KSpeaker, KUpdates, KWave, type KIcon } from '../kit/icons';
import { Button, Chip, Note, Row, Section, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { useOwnOffered } from '../updates';
import { useOnComputer } from '../voice-input';
import { useDictation } from '../voice/dictation';
import { featuresShown } from '../voice/features';
import { useMeetingsShown } from '../voice/meetings';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import { touchStepsLeft, useTouch } from '../voice/touch';
import { KMoon } from './char-icons';
import { pageTitle } from './set/page';
import { Where } from './set/where';
import { listensHere, useTalkSettings } from './talk-parts';
import { useKeepAwake, useLaunchAtLogin } from './this-computer';
import { touchUnready } from './touch';
import { KKeyboard, KSound } from './voice-icons';
import { KeyWindow, MicWindow, OutputWindow, VolumeRow, WordHereRow, keyLine, useMicChoice, useOutputChoice } from './voice-input';
import '../kit/areas/set-voice.css';

const icon = (Icon: KIcon) => (
    <Tile>
        <Icon size={16} />
    </Tile>
);

/** The block of the computer the panel is open on. `device`: its record in the home; an older hub gives none. */
export function OwnSettings({ device, word }: { device?: HomeDevice; word: DeviceWord }) {
    return (
        <Section title={pairOf(tr.device.page.own, word)} where={device && <Where at={device} />} big>
            <VoiceRows caption={tr.device.micKey} />
            <FeaturesRow />
            <StartRows />
        </Section>
    );
}

/**
 * «Микрофон и клавиша»: with the app's own ear in every window of this computer, else in a browser that can listen.
 * A browser that is on no device of the home has the same rows on «Разговор», with a heading of their own there.
 */
export function VoiceRows({ caption }: { caption?: string }) {
    const t = tr.voiceInput;
    const s = tr.setPages.talk;
    const talk = useTalkSettings();
    const mic = useMicChoice();
    const output = useOutputChoice();
    const key = useTalkKeyChoice();
    // The home is talked to through this computer: its word is a row of «ДиВи».
    const wordOnDivi = useOnComputer();
    const [open, setOpen] = useState<'mic' | 'key' | 'output' | null>(null);
    const { app } = talk;
    if (!app && !listensHere()) return null;
    return (
        <>
            <Section title={caption} label={caption ? undefined : tr.one.pages.talk.title} group inner>
                <Row icon={icon(KMic)} title={t.inputTitle} value={<span class="k-set-main-clip">{mic.current || t.micAuto}</span>} onClick={() => setOpen('mic')} />
                <div class="k-row k-set-voice-wrap">
                    {icon(KKeyboard)}
                    <span class="k-row-main">
                        <span class="k-row-t">{s.key}</span>
                        <span class="k-row-s">{keyLine(app, (all) => (all ? s.keySub : s.keySubWindow))}</span>
                    </span>
                    <span class="k-row-end">
                        <kbd class="k-set-voice-key">{keyLabel(key)}</kbd>
                        <Button onClick={() => setOpen('key')}>{tr.device.page.changeKey}</Button>
                    </span>
                </div>
                {app && (
                    <Row
                        icon={icon(KWave)}
                        title={t.aloudTitle}
                        sub={s.aloudSub}
                        end={<Toggle checked={app.aloud ?? true} label={t.aloudTitle} disabled={!talk.may} onChange={(aloud) => void talk.change({ aloud })} />}
                    />
                )}
                <Row
                    icon={icon(KSound)}
                    title={s.sounds}
                    sub={s.soundsSub}
                    end={<Toggle checked={talk.sounds} label={s.sounds} disabled={!talk.may} onChange={talk.setSounds} />}
                />
                {talk.sounds && <VolumeRow icon={<KSliders size={16} />} label={t.soundsVolume} volume={talk.volume} disabled={!talk.may} onChange={talk.setVolume} />}
                {app && !wordOnDivi && (app.wordApp || app.word) && <WordHereRow on={app.word} disabled={!talk.may} onChange={(word) => void talk.change({ word })} />}
                <Row
                    icon={icon(KSpeaker)}
                    title={s.output}
                    value={<span class="k-set-main-clip">{output.bySystem ? t.micAuto : output.name}</span>}
                    onClick={() => setOpen('output')}
                />
            </Section>
            {talk.problem && <Note tone="danger">{talk.problem}</Note>}
            {open === 'mic' && <MicWindow onClose={() => setOpen(null)} />}
            {open === 'key' && <KeyWindow onClose={() => setOpen(null)} />}
            {open === 'output' && <OutputWindow onClose={() => setOpen(null)} />}
        </>
    );
}

/** «Возможности»: dictation, the meetings and ScreenWave stand on a page of their own. Here is one row that leads there, with
 * what one of them that is on still waits for. */
function FeaturesRow() {
    const panel = usePanel();
    const dictation = useDictation();
    const touch = useTouch();
    useMeetingsShown();
    if (!featuresShown()) return null;
    const waits =
        dictation?.settings.on && !dictation.trusted
            ? tr.setFeatures.needsAccess
            : touch?.settings.on && touch.machine.fit !== 'no' && touchUnready(touch)
              ? tr.touch.cardLeft(Math.max(touchStepsLeft(touch), 1))
              : null;
    return (
        <Section label={pageTitle('features')} group inner>
            <Row
                icon={icon(KSparkle)}
                title={pageTitle('features')}
                sub={tr.device.page.features}
                value={waits && <Chip tone="warn">{waits}</Chip>}
                onClick={() => panel.openItem('settings', 'features', null, {})}
            />
        </Section>
    );
}

/** «Запуск, сон и версия»: the two switches of the app; the version leads to «Обновления». */
function StartRows() {
    const panel = usePanel();
    const t = tr.setMain;
    const p = tr.device.page;
    const own = useOwnHealth();
    const login = useLaunchAtLogin();
    const awake = useKeepAwake();
    const offered = useOwnOffered();
    const version = own?.build?.version ?? panel.health?.build?.version;
    const problem = login.problem ?? awake.problem;
    const may = can('settings.edit');
    const knows = !!version && can('station.view');
    if (!login.shown && !awake.shown && !knows) return null;
    return (
        <>
            <Section title={p.start} group inner>
                {login.shown && (
                    <Row
                        icon={icon(KPlay)}
                        title={t.launchAtLogin}
                        sub={t.launchAtLoginSub}
                        end={<Toggle checked={login.on} label={t.launchAtLogin} busy={login.busy} disabled={!may} onChange={login.set} />}
                    />
                )}
                {awake.shown && (
                    <Row
                        icon={icon(KMoon)}
                        title={t.keepAwake}
                        sub={t.keepAwakeSub}
                        end={<Toggle checked={awake.on} label={t.keepAwake} busy={awake.busy} disabled={!may} onChange={awake.set} />}
                    />
                )}
                {knows && <VersionRow version={version} offered={offered} />}
            </Section>
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

/** «Версия 0.46.0 / Вышла 0.47.0 / Обновления ›». `sub`: when there is nothing new, how this device is updated. */
export function VersionRow({ version, offered, sub, end }: { version: string; offered?: string | null; sub?: string; end?: ComponentChildren }) {
    const panel = usePanel();
    const p = tr.device.page;
    return (
        <Row
            icon={icon(KUpdates)}
            title={p.version(version)}
            sub={offered ? p.versionOut(offered) : sub}
            to={end ? undefined : tr.one.pages.updates.title}
            end={end}
            onClick={end ? undefined : () => panel.openItem('settings', 'updates', null, {})}
        />
    );
}

/** «Настройки самого Мака», seen from another device: what is there and that it is changed there. */
export function FarSettings({ device, word }: { device: HomeDevice; word: DeviceWord }) {
    const p = tr.device.page;
    return (
        <Section title={pairOf(p.ownFar, word)} where={<Where at={device} />} big group>
            <Row icon={icon(KComputer)} title={p.ownFarRow} sub={pairOf(p.ownFarSub, word)} />
        </Section>
    );
}
