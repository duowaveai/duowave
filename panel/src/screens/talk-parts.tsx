// «Разговор» (docs/plans/hub-and-devices.md; board `ATalk`): who recognizes the speech of all devices, and how to call ДиВи
// on each of them, a row that leads to the device's page. In the fold, how a talk goes on the computer the person sits at:
// cutting in, listening on, news of the steps, questions of programs, the marks, the island, the hearing's own switches.

import { useState } from 'preact/hooks';

import { type HomeDevice, type HomeDevices, type TalkVoiceChange, api, can, problemOf } from '../api';
import { pairOf } from '../device-word';
import { useHelpers } from '../helpers';
import { ON_A_COMPUTER, centreOf, deviceTitle, deviceWord, useHome } from '../home-devices';
import { listedDevices } from '../home-model';
import { tr } from '../i18n';
import { KChat, KList } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Note, Row, Section, Tile } from '../kit/parts';
import { inPhoneApp } from '../phone-app';
import { recordingSupport } from '../recorder';
import { usePanel } from '../shell/context';
import { PermissionRows, useGranted, usePermissions } from '../ui/permissions';
import { Sheet } from '../ui/sheet';
import { useOnComputer } from '../voice-input';
import { useAppVoice, readAppVoice } from '../voice/app-voice';
import { setStripSpeaker, useStripSpeaker } from '../voice/strip-speaker';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import { callMarks, callMarksVolume, micSounds, micSoundsVolume, playTone, setCallMarks, setCallMarksVolume, setMicSounds, setMicSoundsVolume } from '../voice/tones';
import { VIA } from '../via';
import { HowExample } from './how-example';
import { RoutesScreen } from './routes';
import { LiveTalkRow, type LiveTalk, useLiveTalk } from './live-talk';
import { Done } from './speech-parts';
import { SpeechRow } from './speech-window';
import { KMoon } from './char-icons';
import { DeviceIcon, openDevice } from './device-parts';
import { TalkWindow } from './helpers';
import { turboOf } from './turbo-model';
import { VoiceRows } from './device-own';
import { ROW } from './set/rows';
import { Where } from './set/where';
import { useSpeakerWord } from './voice-home';
import { OwnVoiceRow, ToggleRow, VoicesApartRow, VolumeRow, useTalkChoiceHere } from './voice-input';
import '../kit/areas/set-voice.css';

/**
 * The talk's settings and how they are changed. With the app's own ear they are the gateway's (the app works with its window
 * closed); without it the sounds and the marks are this window's, kept in the browser, and the rest is not there.
 */
export function useTalkSettings() {
    const voice = useAppVoice();
    const [problem, setProblem] = useState<string | null>(null);
    const [own, setOwn] = useState({ sounds: micSounds(), volume: micSoundsVolume(), marks: callMarks(), marksVolume: callMarksVolume() });
    const app = !!voice?.port && voice.here ? voice : null;
    const change = async (patch: TalkVoiceChange): Promise<void> => {
        if (!app) return;
        setProblem(null);
        await api
            .setTalkVoice(patch)
            .then(() => readAppVoice())
            .catch((error) => setProblem(problemOf(error)));
    };
    return {
        app,
        problem,
        setProblem,
        change,
        may: !app || can('station.mode'),
        sounds: app ? app.sounds : own.sounds,
        volume: app ? (app.soundVolume ?? 100) : own.volume,
        /** A gateway older than the marks says nothing of them: no row. */
        marks: app ? app.marks : own.marks,
        marksVolume: app ? (app.marksVolume ?? 100) : own.marksVolume,
        setSounds: (sounds: boolean) => {
            setMicSounds(sounds);
            setOwn((all) => ({ ...all, sounds }));
            if (sounds) playTone('listen');
            void change({ sounds });
        },
        setVolume: (volume: number) => {
            setMicSoundsVolume(volume);
            setOwn((all) => ({ ...all, volume }));
            return change({ soundVolume: volume });
        },
        setMarks: (marks: boolean) => {
            setCallMarks(marks);
            setOwn((all) => ({ ...all, marks }));
            if (marks) playTone('markYours');
            void change({ marks });
        },
        setMarksVolume: (marksVolume: number) => {
            setCallMarksVolume(marksVolume);
            setOwn((all) => ({ ...all, marksVolume }));
            playTone('markYours');
            return change({ marksVolume });
        },
    };
}

type Talk = ReturnType<typeof useTalkSettings>;

/** Whether this window can listen at all: not through a speaker's window, not in a browser without a microphone, not in the
 * phone's app, which has an ear of its own. */
export const listensHere = (): boolean => !VIA && !inPhoneApp() && recordingSupport().ok;

/** How many settings of the fold are not as they came (`TalkVoice::default` of the gateway). */
function changedOf(talk: Talk, speakerOnStrip: boolean, ownLive: LiveTalk): number {
    const { app } = talk;
    return [
        app && !app.bargeIn,
        app?.afterAnswer,
        app?.stepNews,
        app?.programQuestions === false,
        talk.marks === false || (talk.marks && talk.marksVolume !== 100),
        app && !app.strip,
        speakerOnStrip,
        app?.voices === false,
        app && ownLive.on,
    ].filter(Boolean).length;
}

/**
 * The page's body: who recognizes the speech of all devices and who takes a call, a row for each device that hears with the
 * way to call ДиВи on it, and how a talk goes on this computer. The microphone, the key and the sounds are a computer's own
 * and stand on its page; a browser that is on no device of the home keeps them here.
 */
export function TalkParts() {
    const s = tr.setPages.talk;
    const talk = useTalkSettings();
    const speakerOnStrip = useStripSpeaker();
    const { view, mine } = useHome();
    const { app } = talk;
    const here = listensHere();
    const live = useLiveTalk();
    const centre = centreOf(view);
    // A second computer's calls go by its own gateway, with a live talk of its own.
    const ownLive = useLiveTalk(true, !!app && !!mine && !!centre && mine.id !== centre.id);
    const hubSpeaks = usePanel().health?.placement?.role === 'station';
    // A browser away from every computer of the home: what it hears with is its own.
    const browser = here && !ON_A_COMPUTER;
    const own = mine ? <Where at={mine} /> : browser ? <Where at="browser" /> : undefined;
    return (
        <>
            {ON_A_COMPUTER && <MicDenied />}
            {(here || app || hubSpeaks) && <HowExample kind="talk" speaker={!app && (hubSpeaks || !here)} />}
            <Section title={s.hearingTitle} where={<Where at="all" />} group>
                <SpeechRow part="hearing" />
                <LiveTalkRow live={live} />
                <TalkThroughRow view={view} />
                {hubSpeaks && <SpeakerDoes />}
            </Section>
            <CallRows view={view} mine={mine} />
            {browser && (
                <Section title={s.browserTitle} where={own} big>
                    <VoiceRows />
                </Section>
            )}
            {(here || app) && (
                <More id="talk" inside={app ? s.more : s.moreWindow} changed={changedOf(talk, speakerOnStrip, ownLive)}>
                    <Section title={s.foldTitle} where={own} big>
                        <TalkFold talk={talk} live={ownLive} here={here} speakerOnStrip={speakerOnStrip} />
                    </Section>
                </More>
            )}
            {talk.problem && <Note tone="danger">{talk.problem}</Note>}
        </>
    );
}

/** «Как говорить с DuoWave»: through the speaker or by the hub's computer. Asked where the hub is a computer and the home has a speaker. */
function TalkThroughRow({ view }: { view?: HomeDevices }) {
    const t = tr.setHome;
    const offered = useTalkChoiceHere();
    const computer = useOnComputer();
    const [open, setOpen] = useState(false);
    if (!offered || !can('station.view') || !view?.devices.some((device) => device.kind === 'station')) return null;
    return (
        <>
            <Row
                icon={
                    <Tile>
                        <KChat size={16} />
                    </Tile>
                }
                title={t.talkTitle}
                value={computer ? t.talkComputer : t.talkStation}
                onClick={() => setOpen(true)}
            />
            {open && <TalkWindow onClose={() => setOpen(false)} />}
        </>
    );
}

/** «Как вызывать ДиВи»: a row for each computer and speaker of the home. It leads to the device's page: the key and the word are its own. */
function CallRows({ view, mine }: { view?: HomeDevices; mine?: HomeDevice }) {
    const s = tr.setPages.talk;
    const panel = usePanel();
    const key = useTalkKeyChoice();
    const word = useSpeakerWord();
    const devices = listedDevices(view, mine?.id).filter((device) => device.kind === 'station' || device.kind === 'computer');
    if (devices.length === 0) return null;
    return (
        <Section title={s.callTitle} where={<Where at="each" />} lead={s.callLead} group>
            {devices.map((device) => {
                const here = device.id === mine?.id;
                const speaker = device.kind === 'station';
                return (
                    <Row
                        key={device.id}
                        icon={
                            <Tile>
                                <DeviceIcon device={device} mine={here} size={16} />
                            </Tile>
                        }
                        title={deviceTitle(device)}
                        sub={speaker ? s.callWord(word) : here ? s.callKey(keyLabel(key)) : pairOf(s.callFar, deviceWord(device, false))}
                        to={speaker ? tr.device.page.word : tr.device.micKey}
                        onClick={() => openDevice(panel, device.id)}
                    />
                );
            })}
        </Section>
    );
}

/** The system does not let DuoWave hear: the first card of a page that needs the ear, with the way to allow it. */
export function MicDenied() {
    const voice = useAppVoice();
    return voice?.port && voice.here && voice.access === 'denied' ? <MicDeniedCard /> : null;
}

function MicDeniedCard() {
    const perms = usePermissions();
    useGranted(perms, ['microphone'], () => void readAppVoice());
    if (!perms.view && !perms.failed) return null;
    return (
        <Section title={tr.setPages.talk.micDenied}>
            {perms.view?.items.some((row) => row.item === 'microphone') ? (
                <PermissionRows perms={perms} items={['microphone']} look="onb" pictures />
            ) : (
                <Note tone="warn">{tr.voiceInput.appNoAccess}</Note>
            )}
        </Section>
    );
}

/** With the hub on a speaker: who does what it is asked, and who hears when the computer that helps it sleeps, where one does. */
function SpeakerDoes() {
    const s = tr.setPages.talk;
    const panel = usePanel();
    const turbo = turboOf(useHelpers().view);
    const [routes, setRoutes] = useState(false);
    return (
        <>
            <Row
                icon={
                    <Tile>
                        <KList size={16} />
                    </Tile>
                }
                title={s.whoDoes}
                sub={s.whoDoesSub}
                onClick={() => setRoutes(true)}
            />
            {turbo && !turbo.builtin && can('connectors.view') && (
                <Row
                    icon={
                        <Tile>
                            <KMoon size={16} />
                        </Tile>
                    }
                    title={tr.helpers.fallTitle}
                    sub={s.fallSub}
                    onClick={() => panel.openItem('settings', 'privacy', null, { [ROW]: 'fall' })}
                />
            )}
            {routes && (
                <Sheet title={s.whoDoes} icon={<KList size={20} />} onClose={() => setRoutes(false)} footer={<Done onClose={() => setRoutes(false)} />}>
                    <RoutesScreen health={panel.health} catalog={panel.catalog} title={s.whoDoes} bare onLeave={() => setRoutes(false)} />
                </Sheet>
            )}
        </>
    );
}

function TalkFold({ talk, live, here, speakerOnStrip }: { talk: Talk; live: LiveTalk; here: boolean; speakerOnStrip: boolean }) {
    const t = tr.voiceInput;
    const s = tr.setPages.talk;
    const { app, may, change } = talk;
    const [checking, setChecking] = useState(false);
    const [checked, setChecked] = useState<string | null>(null);
    // A voice cuts the answer from the start, where the system takes the computer's own sound out of the microphone, until
    // the check or its own answers show that the computer hears itself.
    const hearsItself = !!app && (app.echo ? !app.echo.ok : !!app.state.hearsItself);
    const canBarge = !!app?.cancelsEcho && !hearsItself;
    const quiet = app?.aloud === false;
    const check = async () => {
        setChecking(true);
        setChecked(null);
        try {
            setChecked((await api.voiceCheck()).ok ? t.echoOk : t.echoHeard);
        } catch (error) {
            setChecked(problemOf(error));
        } finally {
            setChecking(false);
            void readAppVoice();
        }
    };
    return (
        <>
            {(app || (here && talk.marks !== undefined)) && (
                <Section inner title={s.howItGoes} group>
                    {app && (
                        <>
                            <ToggleRow
                                title={t.bargeTitle}
                                text={canBarge ? t.bargeText : hearsItself ? t.echoHeard : t.bargeNoEcho}
                                on={app.bargeIn && canBarge}
                                disabled={!may || !canBarge}
                                onChange={(bargeIn) => void change({ bargeIn })}
                            />
                            <ToggleRow title={t.afterAnswerTitle} text={t.afterAnswerText} on={app.afterAnswer ?? false} disabled={!may} onChange={(afterAnswer) => void change({ afterAnswer })} />
                            <ToggleRow title={t.stepNewsTitle} text={t.stepNewsText} on={(app.stepNews ?? false) && !quiet} disabled={!may || quiet} onChange={(stepNews) => void change({ stepNews })} />
                            {app.programQuestions !== undefined && (
                                <ToggleRow
                                    title={t.programQuestionsTitle}
                                    text={t.programQuestionsText}
                                    on={app.programQuestions && !quiet}
                                    disabled={!may || quiet}
                                    onChange={(programQuestions) => void change({ programQuestions })}
                                />
                            )}
                            <LiveTalkRow live={live} />
                        </>
                    )}
                    {talk.marks !== undefined && <ToggleRow title={t.marksTitle} text={t.marksText} on={talk.marks} disabled={!may} onChange={talk.setMarks} />}
                    {talk.marks && <VolumeRow label={t.marksVolume} volume={talk.marksVolume} disabled={!may} onChange={talk.setMarksVolume} />}
                </Section>
            )}
            {app && (
                <Section inner title={t.stripTitle} group>
                    <ToggleRow title={s.showIsland} text={t.stripText} on={app.strip} disabled={!may} onChange={(strip) => void change({ strip })} />
                    {app.strip && <ToggleRow title={t.stripSpeakerTitle} text={t.stripSpeakerText} on={speakerOnStrip} onChange={setStripSpeaker} />}
                </Section>
            )}
            {app && (
                <Section inner title={tr.setVoice.hearing} group>
                    <VoicesApartRow />
                    <OwnVoiceRow />
                    <Row
                        title={t.echoTitle}
                        sub={checked ?? (hearsItself ? t.echoHeard : app.echo ? t.echoOk : t.echoText)}
                        end={
                            <Button busy={checking} disabled={!may} onClick={() => void check()}>
                                {checking ? t.echoChecking : t.echoButton}
                            </Button>
                        }
                    />
                </Section>
            )}
        </>
    );
}

