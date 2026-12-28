// «Разговор» (docs/plans/settings-simple.md): how to talk to DiVi. In sight: who listens, the microphone, the key, answers
// aloud, the sounds. In the fold: how a talk goes (cutting in, listening on, news of the steps, questions of programs, the
// marks), the island, the hearing's own switches, where the answer sounds. A Turbo's own panel shows the same parts. With the
// hub on a speaker there is no microphone, key or island here: who does what, and the words that give the speaker back.

import { useState } from 'preact/hooks';

import { TalkVoiceChange, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { KList, KMic, KSpeaker, KWave } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Note, Row, Section, Tile, Toggle } from '../kit/parts';
import { recordingSupport } from '../recorder';
import { usePanel } from '../shell/context';
import { PermissionRows, usePermissions } from '../ui/permissions';
import { Sheet } from '../ui/sheet';
import { useAppVoice, readAppVoice } from '../voice/app-voice';
import { setStripSpeaker, useStripSpeaker } from '../voice/strip-speaker';
import { keyLabel, useTalkKeyChoice } from '../voice/talk-key';
import { callMarks, callMarksVolume, micSounds, micSoundsVolume, playTone, setCallMarks, setCallMarksVolume, setMicSounds, setMicSoundsVolume } from '../voice/tones';
import { VIA } from '../via';
import { HowExample } from './how-example';
import { RoutesScreen } from './routes';
import { Done, SpeechRow } from './speech-window';
import { KMoon } from './char-icons';
import { ROW } from './set/rows';
import { KKeyboard, KSound } from './voice-icons';
import { KeyWindow, MicWindow, OutputWindow, OwnVoiceRow, ToggleRow, VoicesApartRow, VolumeRow, keyLine, useMicChoice, useOutputChoice } from './voice-input';
import '../kit/areas/set-voice.css';

/**
 * The talk's settings and how they are changed. With the app's own ear they are the gateway's (the app works with its window
 * closed); without it the sounds and the marks are this window's, kept in the browser, and the rest is not there.
 */
function useTalkSettings() {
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

/** Whether this window can listen at all: not through a speaker's window, not in a browser without a microphone. */
const listensHere = (): boolean => !VIA && recordingSupport().ok;

/** How many settings of the fold are not as they came (`TalkVoice::default` of the gateway). */
function changedOf(talk: Talk, speakerOnStrip: boolean): number {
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
        app?.output,
    ].filter(Boolean).length;
}

/** The page's body: the example, the rows in sight and the fold. `example` — a Turbo's own panel goes without the picture. */
export function TalkParts() {
    const t = tr.voiceInput;
    const s = tr.setPages.talk;
    const talk = useTalkSettings();
    const mic = useMicChoice();
    const key = useTalkKeyChoice();
    const speakerOnStrip = useStripSpeaker();
    const [open, setOpen] = useState<'mic' | 'key' | 'output' | null>(null);
    const here = listensHere();
    const { app } = talk;
    const speaker = usePanel().health?.placement?.role === 'station';
    if (speaker && !VIA) return <SpeakerTalk />;
    return (
        <>
            {app?.access === 'denied' && <MicDenied />}
            {here && <HowExample kind="talk" />}
            <Section label={tr.one.pages.talk.title} group>
                <SpeechRow part="hearing" />
                {here && (
                    <Row
                        icon={
                            <Tile>
                                <KMic size={16} />
                            </Tile>
                        }
                        title={t.inputTitle}
                        value={<span class="k-set-main-clip">{mic.current || t.micAuto}</span>}
                        onClick={() => setOpen('mic')}
                    />
                )}
                {here && (
                    <div class="k-row k-set-voice-wrap">
                        <Tile>
                            <KKeyboard size={16} />
                        </Tile>
                        <span class="k-row-main">
                            <span class="k-row-t">{s.key}</span>
                            <span class="k-row-s">{keyLine(app, (all) => (all ? s.keySub : s.keySubWindow))}</span>
                        </span>
                        <span class="k-row-end">
                            <kbd class="k-set-voice-key">{keyLabel(key)}</kbd>
                            <Button aria-label={t.keyTitle} onClick={() => setOpen('key')}>
                                {t.keyChange}
                            </Button>
                        </span>
                    </div>
                )}
                {app && (
                    <Row
                        icon={
                            <Tile>
                                <KWave size={16} />
                            </Tile>
                        }
                        title={t.aloudTitle}
                        sub={s.aloudSub}
                        end={<Toggle checked={app.aloud ?? true} label={t.aloudTitle} disabled={!talk.may} onChange={(aloud) => void talk.change({ aloud })} />}
                    />
                )}
                {here && (
                    <Row
                        icon={
                            <Tile>
                                <KSound size={16} />
                            </Tile>
                        }
                        title={s.sounds}
                        sub={s.soundsSub}
                        end={<Toggle checked={talk.sounds} label={s.sounds} disabled={!talk.may} onChange={talk.setSounds} />}
                    />
                )}
                {here && talk.sounds && <VolumeRow label={t.soundsVolume} volume={talk.volume} disabled={!talk.may} onChange={talk.setVolume} />}
            </Section>
            {talk.problem && <Note tone="danger">{talk.problem}</Note>}
            {(here || app) && (
                <More id="talk" inside={app ? s.more : s.moreWindow} changed={changedOf(talk, speakerOnStrip)}>
                    <TalkFold talk={talk} here={here} speakerOnStrip={speakerOnStrip} onOutput={() => setOpen('output')} />
                </More>
            )}
            {open === 'mic' && <MicWindow onClose={() => setOpen(null)} />}
            {open === 'key' && <KeyWindow onClose={() => setOpen(null)} />}
            {open === 'output' && <OutputWindow onClose={() => setOpen(null)} />}
        </>
    );
}

/** The system does not let DuoWave hear: the first card of the page, with the button that asks for it. */
function MicDenied() {
    const perms = usePermissions();
    return (
        <Note tone="warn">
            <div class="k-talk-denied">
                <p class="k-h3">{tr.setPages.talk.micDenied}</p>
                {perms.view?.items.some((row) => row.item === 'microphone') ? <PermissionRows perms={perms} items={['microphone']} /> : <p class="k-text">{tr.voiceInput.appNoAccess}</p>}
            </div>
        </Note>
    );
}

/** The page with the hub on a speaker. */
function SpeakerTalk() {
    const s = tr.setPages.talk;
    const panel = usePanel();
    const [routes, setRoutes] = useState(false);
    return (
        <>
            <HowExample kind="talk" speaker />
            <Section label={tr.one.pages.talk.title} group>
                <SpeechRow part="hearing" />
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
                {can('connectors.view') && (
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
            </Section>
            {can('station.mode') && panel.health?.panelMode !== 'relay' && (
                <Section label={s.backByVoice} group>
                    <Row title={s.backByVoice} sub={s.backByVoiceSub(tr.device.phraseYandexMode)} />
                </Section>
            )}
            {routes && (
                <Sheet title={s.whoDoes} icon={<KList size={20} />} onClose={() => setRoutes(false)} footer={<Done onClose={() => setRoutes(false)} />}>
                    <RoutesScreen health={panel.health} catalog={panel.catalog} title={s.whoDoes} bare />
                </Sheet>
            )}
        </>
    );
}

function TalkFold({ talk, here, speakerOnStrip, onOutput }: { talk: Talk; here: boolean; speakerOnStrip: boolean; onOutput: () => void }) {
    const t = tr.voiceInput;
    const s = tr.setPages.talk;
    const { app, may, change } = talk;
    const output = useOutputChoice();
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
                <Section title={s.howItGoes} group>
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
                        </>
                    )}
                    {talk.marks !== undefined && <ToggleRow title={t.marksTitle} text={t.marksText} on={talk.marks} disabled={!may} onChange={talk.setMarks} />}
                    {talk.marks && <VolumeRow label={t.marksVolume} volume={talk.marksVolume} disabled={!may} onChange={talk.setMarksVolume} />}
                </Section>
            )}
            {app && (
                <Section title={t.stripTitle} group>
                    <ToggleRow title={s.showIsland} text={t.stripText} on={app.strip} disabled={!may} onChange={(strip) => void change({ strip })} />
                    {app.strip && <ToggleRow title={t.stripSpeakerTitle} text={t.stripSpeakerText} on={speakerOnStrip} onChange={setStripSpeaker} />}
                </Section>
            )}
            {app && (
                <Section title={tr.setVoice.hearing} group>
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
            {here && (
                <Section title={t.outputTitle} group>
                    <Row
                        icon={
                            <Tile>
                                <KSpeaker size={16} />
                            </Tile>
                        }
                        title={s.output}
                        value={<span class="k-set-main-clip">{output.bySystem ? t.micAuto : output.name}</span>}
                        onClick={onOutput}
                    />
                </Section>
            )}
        </>
    );
}

