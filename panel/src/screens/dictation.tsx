// «Настройки» → «Диктовка» (docs/plans/dictation.md, Д6): dictation in any program, on this computer only. The page
// shows only when the DuoWave app here gave its hands (voice/dictation.ts, `dictationShown`); everything on it goes to
// this computer's own gateway, past the pass. In the board's order: the switch, the Accessibility line on a Mac, the
// key, the language and what hears, the microphone, the sounds, the switches, «Попробовать» and «Последняя диктовка».

import type { JSX } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import {
    type DictationEvent,
    type DictationHearingState,
    type DictationLast,
    type DictationSettings,
    type DictationView,
    api,
    ownApi,
    problemOf,
} from '../api';
import { formatNumber, tr } from '../i18n';
import { KMic, KPlay, KShield, type KIcon, type KIconProps } from '../kit/icons';
import { Banner, Button, Chip, Chips, Note, Row, RowGroup, Section, Segments, Select, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { timeAgo } from '../time';
import { Sheet, WinSection } from '../ui/sheet';
import { VIA } from '../via';
import {
    dictationKeyLabel,
    endingLine,
    pauseDictationKey,
    readDictation,
    saveDictation,
    setDictationView,
    sideTitle,
    useDictation,
    useDictationEvents,
} from '../voice/dictation';
import {
    DICTATION_LANGUAGES,
    type TryState,
    clockOf,
    defaultKey,
    keyFromPress,
    keyParts,
    sameKey,
    sideKeys,
    tryNext,
} from '../voice/dictation-model';
import { freeDictationKey, keysClash } from '../voice/key-clash';
import { keyLabel, setChoosingTalkKey, useTalkKeyChoice } from '../voice/talk-key';
import { CloudSpeechWindow } from './cloud-speech';
import { languageName } from './local-asr';
import { HowExample } from './how-example';
import { SetPage } from './set/page';
import { KKeyboard } from './voice-icons';
import { RadioRows } from './voice-input';
import '../kit/areas/set-voice.css';
import '../kit/areas/set-dictation.css';

/** «Диктовка» in the list: lines of text and the sound that makes them. */
export const KDictation: KIcon = ({ size = 18, class: cls }: KIconProps) => (
    <svg
        aria-hidden="true"
        class={cls}
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.75"
        stroke-linecap="round"
        stroke-linejoin="round"
    >
        <path d="M4 6h10M4 11h7M4 16h9" />
        <path d="M17.5 9v6M20.5 7v10" />
    </svg>
);

/** «Микрофон»: «Автоматически» stands for none chosen. */
const AUTO = '__auto';
/** «Попробовать» readies the key for a test for two minutes (the gateway's TRY_FOR): again before they pass. */
const ARM_EVERY_MS = 100_000;
/** «Говорить» pressed and nothing began (a dictation went on already): the window is ready again. */
const START_FOR_MS = 5_000;
/** While a new key is recorded the one set now rests; the gateway ends a pause after a minute: again before it does. */
const PAUSE_EVERY_MS = 45_000;

/** A button inside a row that is a choice: its press is not the row's. */
const own =
    (act: () => void) =>
    (event: JSX.TargetedMouseEvent<HTMLButtonElement>): void => {
        event.stopPropagation();
        act();
    };

/** What hears with a choice now, or why not. */
function hearsLine(state: DictationHearingState, where: 'home' | 'cloud'): string {
    const t = tr.dictation;
    if (state.ready) {
        if (!state.model) return where === 'home' ? t.hearingHome : t.hearingCloud;
        return where === 'home' ? t.hearsHome(state.model) : t.hearsCloud(state.model);
    }
    if (state.why === 'noHome') return t.whyNoHome;
    if (state.why === 'notReady') return t.whyNotReady;
    return t.whyNoCloud;
}

function micTags(microphone: DictationView['microphones'][number]): string | undefined {
    const t = tr.dictation;
    const tags: string[] = [];
    if (microphone.builtIn) tags.push(t.micBuiltIn);
    if (microphone.bluetooth) tags.push(t.micBluetooth);
    if (microphone.default) tags.push(t.micSystem);
    return tags.length ? tags.join(' · ') : undefined;
}

export function DictationSetPage() {
    const t = tr.dictation;
    const panel = usePanel();
    const view = useDictation();
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [open, setOpen] = useState<'key' | 'try' | 'cloud' | null>(null);
    const [household, setHousehold] = useState<string | null>(null);
    const [last, setLast] = useState<DictationLast | null | undefined>(undefined);
    const [copied, setCopied] = useState(false);
    const [asked, setAsked] = useState(false);
    const [moved, setMoved] = useState<string | null>(null);
    const talk = useTalkKeyChoice();
    /** The volume while its slider moves; saved when it is let go. */
    const [volume, setVolume] = useState<number | null>(null);
    // The test window hears the page's one stream.
    const tryHears = useRef<((event: DictationEvent) => void) | null>(null);
    const app = !!view?.app;
    const untrusted = !!view && view.app && view.os === 'mac' && !view.trusted;

    const readLast = (): void => void api.lastDictation().then(setLast, () => undefined);
    useEffect(() => {
        if (!app) return;
        readLast();
        // The home's language, for «Как в доме»: this computer's gateway, as the dictation itself.
        void ownApi.language().then(
            (answer) => setHousehold(answer.language),
            () => undefined,
        );
    }, [app]);

    useDictationEvents(
        (event) => {
            tryHears.current?.(event);
            // An earlier dictation ended while a later one goes on comes as the queue's word.
            if (event.type === 'done' || (event.type === 'queue' && event.ending)) {
                readLast();
                void readDictation();
            }
        },
        app,
        readLast,
    );

    // The Accessibility line ticks by itself: the system's answer is read every 2 s while the line is there.
    useEffect(() => {
        if (!untrusted) return;
        const timer = window.setInterval(() => void readDictation(), 2_000);
        return () => window.clearInterval(timer);
    }, [untrusted]);

    useEffect(() => {
        if (!copied) return;
        const timer = window.setTimeout(() => setCopied(false), 2_000);
        return () => window.clearTimeout(timer);
    }, [copied]);

    if (!view) {
        return (
            <SetPage id="dictation">
                <SkeletonRows rows={4} label={t.reading} />
            </SetPage>
        );
    }
    if (!view.app) {
        return (
            <SetPage id="dictation">
                <Note>{t.notHere}</Note>
            </SetPage>
        );
    }

    const settings = view.settings;
    const os = view.os;
    const kind = view.keyKind ?? (keyParts(settings.key).side ? 'modifier' : 'combination');
    const change = async (patch: Partial<DictationSettings>, what: string): Promise<void> => {
        setBusy(what);
        setProblem(null);
        try {
            const next = await saveDictation(patch);
            if (patch.key && patch.on) setMoved(t.keyMoved(keyLabel(talk), dictationKeyLabel(next.settings.key, next.os)));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const trust = async (settingsWindow: boolean): Promise<void> => {
        setProblem(null);
        try {
            setDictationView(await api.trustDictation(settingsWindow));
            if (!settingsWindow) setAsked(true);
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const copy = async (): Promise<void> => {
        setProblem(null);
        try {
            await api.copyLastDictation();
            setCopied(true);
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const kept = view.kept ?? [];
    const recognizeKept = async (id: string): Promise<void> => {
        setProblem(null);
        try {
            const answer = await api.recognizeKeptDictation(id);
            if (!answer.waiting) setProblem(endingLine(answer.ending ?? 'not_ready', os === 'mac'));
        } catch (error) {
            setProblem(problemOf(error));
        }
        void readDictation();
    };
    const deleteKept = async (id: string): Promise<void> => {
        setProblem(null);
        try {
            setDictationView(await api.deleteKeptDictation(id));
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    // Switched on over the talk key, dictation takes a spare combination and says which (owner, 19.12).
    const switchOn = (on: boolean): void => {
        setMoved(null);
        const free = on ? freeDictationKey(talk, settings.key, os) : settings.key;
        void change(free !== settings.key ? { on, key: free } : { on }, 'on');
    };
    const toggle = (name: 'sounds' | 'muteWhileDictating' | 'pill' | 'commands' | 'typing', title: string, sub: string) => {
        const flip = (on: boolean): void => {
            const patch: Partial<DictationSettings> = {};
            patch[name] = on;
            void change(patch, name);
        };
        return <Row title={title} sub={sub} end={<Toggle checked={settings[name]} label={title} busy={busy === name} onChange={flip} />} />;
    };
    const microphones = view.microphones;
    const missing = !!settings.microphone && !microphones.some((microphone) => microphone.id === settings.microphone);
    const outputs = view.outputs ?? [];
    const outputMissing = !!settings.soundOutput && !outputs.some((output) => output.id === settings.soundOutput);
    const level = volume ?? settings.soundVolume;

    return (
        <SetPage id="dictation">
            <HowExample kind="dictation" />
            <Section group label={t.onTitle}>
                <Row
                    icon={
                        <Tile>
                            <KDictation size={16} />
                        </Tile>
                    }
                    title={t.onTitle}
                    sub={
                        <>
                            {t.onText}
                            <span class="k-row-note">{tr.hub.sharedHearing}</span>
                        </>
                    }
                    end={<Toggle checked={settings.on} label={t.onTitle} busy={busy === 'on'} onChange={switchOn} />}
                />
            </Section>
            {moved && settings.on && <Note>{moved}</Note>}

            {untrusted && (
                <div>
                    <Banner
                        tone="warn"
                        icon={<KShield size={16} />}
                        title={t.trustTitle}
                        text={t.trustText}
                        actions={
                            <>
                                <Button kind="dark" onClick={() => void trust(false)}>
                                    {t.trustAsk}
                                </Button>
                                <Button onClick={() => void trust(true)}>{t.trustOpen}</Button>
                            </>
                        }
                    />
                    {asked && <p class="k-set-voice-note">{t.trustHint}</p>}
                </div>
            )}

            <Section title={t.keySection} group>
                <div class="k-row k-set-voice-wrap">
                    <Tile>
                        <KKeyboard size={16} />
                    </Tile>
                    <span class="k-row-main">
                        <span class="k-row-t">{t.keyTitle}</span>
                        <span class="k-row-s">{kind === 'modifier' ? t.keyHoldTwice : t.keyHoldOnce}</span>
                    </span>
                    <span class="k-row-end">
                        <kbd class="k-set-voice-key">{dictationKeyLabel(settings.key, os)}</kbd>
                        <Button size="sm" onClick={() => setOpen('key')}>
                            {t.keyChange}
                        </Button>
                    </span>
                </div>
            </Section>
            {view.keyProblem && <Note tone="danger">{t.keyProblem(view.keyProblem)}</Note>}

            <Section title={t.hearingSection} group>
                <div class="k-row k-set-voice-wrap">
                    <span class="k-row-main">
                        <span class="k-row-t">{t.languageTitle}</span>
                        <span class="k-row-s">{t.languageSub}</span>
                    </span>
                    <span class="k-row-end">
                        <Select
                            aria-label={t.languageTitle}
                            value={settings.language ?? ''}
                            disabled={busy === 'language'}
                            onChange={(event) =>
                                void change({ language: (event.currentTarget as HTMLSelectElement).value || null }, 'language')
                            }
                        >
                            <option value="">{household ? t.languageHome(languageName(household)) : t.languageHomeUnknown}</option>
                            {DICTATION_LANGUAGES.map((code) => (
                                <option key={code} value={code}>
                                    {languageName(code)}
                                </option>
                            ))}
                        </Select>
                    </span>
                </div>
            </Section>

            <Section title={t.hearingTitle}>
                <RadioRows
                    label={t.hearingTitle}
                    value={settings.hearing}
                    disabled={busy === 'hearing'}
                    onPick={(hearing) => void change({ hearing }, 'hearing')}
                    items={[
                        // «Как в разговоре» first: one choice for talk and dictation (owner 19.12, variant Б).
                        ...(view.talk
                            ? [
                                  {
                                      id: 'talk' as const,
                                      title:
                                          view.talk === 'cloud' ? (
                                              <span class="k-set-voice-pair">
                                                  {t.hearingTalk} <Chip tone="warn">{t.hearingCloudChip}</Chip>
                                              </span>
                                          ) : (
                                              t.hearingTalk
                                          ),
                                      sub: view[view.talk].ready ? t.hearingTalkSub(view.talk === 'cloud') : hearsLine(view[view.talk], view.talk),
                                      under: VIA ? undefined : (
                                          <div class="k-set-voice-under is-inner">
                                              <div>
                                                  <Button size="sm" onClick={own(() => panel.go('settings', 'voice'))}>
                                                      {t.openHearing}
                                                  </Button>
                                              </div>
                                          </div>
                                      ),
                                  },
                              ]
                            : []),
                        {
                            id: 'home',
                            title: t.hearingHome,
                            sub: hearsLine(view.home, 'home'),
                            // Through the pass «Голос и слух» is the other device's: no way there from here.
                            under:
                                !view.home.ready && !VIA ? (
                                    <div class="k-set-voice-under is-inner">
                                        <div>
                                            <Button size="sm" onClick={own(() => panel.go('settings', 'voice'))}>
                                                {t.openHearing}
                                            </Button>
                                        </div>
                                    </div>
                                ) : undefined,
                        },
                        {
                            id: 'cloud',
                            title: (
                                <span class="k-set-voice-pair">
                                    {t.hearingCloud} <Chip tone="warn">{t.hearingCloudChip}</Chip>
                                </span>
                            ),
                            sub: hearsLine(view.cloud, 'cloud'),
                            under:
                                !view.cloud.ready && !VIA ? (
                                    <div class="k-set-voice-under is-inner">
                                        <div>
                                            <Button size="sm" onClick={own(() => setOpen('cloud'))}>
                                                {t.setUpCloud}
                                            </Button>
                                        </div>
                                    </div>
                                ) : undefined,
                        },
                    ]}
                />
                <p class="k-set-voice-note">{t.neverFallsBack}</p>
            </Section>

            <Section title={t.micTitle}>
                <RadioRows
                    label={t.micTitle}
                    value={settings.microphone ? (missing ? null : settings.microphone) : AUTO}
                    disabled={busy === 'microphone'}
                    onPick={(id) => void change({ microphone: id === AUTO ? null : id }, 'microphone')}
                    items={[
                        { id: AUTO, title: t.micAuto, sub: t.micAutoSub },
                        ...microphones.map((microphone) => ({ id: microphone.id, title: microphone.name, sub: micTags(microphone) })),
                    ]}
                />
                {missing && <p class="k-set-voice-note is-warn">{t.micMissing}</p>}
            </Section>

            <Section title={t.soundsSection} group>
                {toggle('sounds', t.sounds, t.soundsSub)}
                {settings.sounds && (
                    <>
                        <div class="k-row k-set-voice-wrap">
                            <span class="k-row-main">
                                <span class="k-row-t">{t.soundVolume}</span>
                                <span class="k-row-s">{t.soundVolumeOf(level)}</span>
                            </span>
                            <span class="k-row-end">
                                <input
                                    type="range"
                                    class="k-set-dict-volume"
                                    min={0}
                                    max={100}
                                    step={5}
                                    value={level}
                                    aria-label={t.soundVolume}
                                    aria-valuetext={t.soundVolumeOf(level)}
                                    disabled={busy === 'soundVolume'}
                                    onInput={(event) => setVolume(Number((event.currentTarget as HTMLInputElement).value))}
                                    onChange={(event) => {
                                        const soundVolume = Number((event.currentTarget as HTMLInputElement).value);
                                        void change({ soundVolume }, 'soundVolume').then(() => setVolume(null));
                                    }}
                                />
                            </span>
                        </div>
                        <div class="k-row k-set-voice-wrap">
                            <span class="k-row-main">
                                <span class="k-row-t">{t.soundOutput}</span>
                                {outputMissing && <span class="k-row-s is-warn">{t.soundOutputMissing}</span>}
                            </span>
                            <span class="k-row-end">
                                <Select
                                    aria-label={t.soundOutput}
                                    value={outputMissing ? '' : (settings.soundOutput ?? '')}
                                    disabled={busy === 'soundOutput'}
                                    onChange={(event) =>
                                        void change(
                                            { soundOutput: (event.currentTarget as HTMLSelectElement).value || null },
                                            'soundOutput',
                                        )
                                    }
                                >
                                    <option value="">{t.soundOutputSystem}</option>
                                    {outputs.map((output) => (
                                        <option key={output.id} value={output.id}>
                                            {output.name}
                                        </option>
                                    ))}
                                </Select>
                            </span>
                        </div>
                    </>
                )}
                {toggle('muteWhileDictating', t.mute, t.muteSub)}
            </Section>

            <Section title={t.optionsSection} group>
                {toggle('pill', t.pill, t.pillSub)}
                {toggle('commands', t.commands, t.commandsSub)}
                {toggle('typing', t.typing, t.typingSub)}
            </Section>

            <Section title={t.trySection} group>
                <Row
                    icon={
                        <Tile>
                            <KPlay size={16} />
                        </Tile>
                    }
                    title={t.tryRow}
                    sub={t.tryRowSub}
                    onClick={() => setOpen('try')}
                />
            </Section>

            {kept.length > 0 && (
                <Section title={t.keptSection}>
                    <RowGroup>
                        {kept.map((sound) => (
                            <div key={sound.id} class="k-row k-set-voice-wrap">
                                <span class="k-row-main">
                                    <span class="k-row-t">{t.keptLength(clockOf(sound.seconds * 1000))}</span>
                                    <span class="k-row-s">{timeAgo(sound.at)}</span>
                                </span>
                                <span class="k-row-end">
                                    <Button size="sm" kind="dark" busy={sound.busy} onClick={() => void recognizeKept(sound.id)}>
                                        {sound.busy ? t.keptBusy : t.keptAgain}
                                    </Button>
                                    <Button size="sm" disabled={sound.busy} onClick={() => void deleteKept(sound.id)}>
                                        {t.keptDelete}
                                    </Button>
                                </span>
                            </div>
                        ))}
                    </RowGroup>
                    <p class="k-set-voice-note">{t.keptNote}</p>
                </Section>
            )}

            <Section title={t.lastSection}>
                {last ? (
                    <RowGroup>
                        <div class="k-row is-top k-set-voice-wrap">
                            <span class="k-row-main">
                                <span class="k-set-dict-text">{last.text}</span>
                                <span class="k-row-s">{t.lastMeta(timeAgo(last.at), last.words)}</span>
                            </span>
                            <span class="k-row-end">
                                <Button size="sm" onClick={() => void copy()}>
                                    {copied ? t.lastCopied : t.lastCopy}
                                </Button>
                            </span>
                        </div>
                    </RowGroup>
                ) : (
                    last === null && <p class="k-set-voice-note">{t.lastNone}</p>
                )}
                <p class="k-set-voice-note">{t.lastKept}</p>
                <p class="k-set-voice-note">{t.soundNote}</p>
            </Section>

            {problem && <Note tone="danger">{problem}</Note>}

            {open === 'key' && <DictationKeyWindow view={view} onClose={() => setOpen(null)} />}
            {open === 'try' && (
                <TryWindow
                    view={view}
                    hear={(listener) => {
                        tryHears.current = listener;
                    }}
                    onClose={() => setOpen(null)}
                />
            )}
            {open === 'cloud' && <CloudSpeechWindow part="hearing" onClose={() => setOpen(null)} onChanged={() => void readDictation()} />}
        </SetPage>
    );
}

/**
 * «Клавиша диктовки»: a modifier alone (right ⌥, right ⌘, right ⌃, fn on a Mac; right Alt, right Ctrl elsewhere), or a
 * combination recorded by pressing it. The warnings stand before the choice they are about.
 */
function DictationKeyWindow({ view, onClose }: { view: DictationView; onClose: () => void }) {
    const t = tr.dictation;
    const os = view.os;
    const mac = os === 'mac';
    const key = view.settings.key;
    const parts = keyParts(key);
    const fallback = defaultKey(os);
    const [recording, setRecording] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const kind = view.keyKind ?? (parts.side ? 'modifier' : 'combination');
    const talk = useTalkKeyChoice();

    const pick = async (next: string): Promise<void> => {
        setProblem(null);
        if (keysClash(talk, next)) return setProblem(t.keyTalk);
        setBusy(true);
        try {
            await saveDictation({ key: next });
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };

    // A press is the choice, not «Сказать» and not a dictation: the panel's own talk key keeps quiet meanwhile, and
    // the dictation key set now rests (`POST /pause`). It works again when the recording ends: a key saved, Esc,
    // «Отменить», the window or the page closed, or another window took the keys (its presses never come here).
    useEffect(() => {
        if (!recording) return;
        setChoosingTalkKey(true);
        void pauseDictationKey(true);
        const again = window.setInterval(() => void pauseDictationKey(true), PAUSE_EVERY_MS);
        const away = (): void => setRecording(false);
        const onKey = (event: KeyboardEvent) => {
            event.preventDefault();
            event.stopPropagation();
            if (event.code === 'Escape') return setRecording(false);
            const next = keyFromPress(event);
            if (!next) return;
            if ('problem' in next) {
                if (next.problem === 'editing') return setProblem(t.keyEditing(dictationKeyLabel(next.pressed, os)));
                return setProblem(next.problem === 'types' ? t.keyTypes(mac) : t.keyUnknown);
            }
            setRecording(false);
            void pick(next.key);
        };
        window.addEventListener('keydown', onKey, true);
        window.addEventListener('blur', away);
        return () => {
            window.clearInterval(again);
            window.removeEventListener('keydown', onKey, true);
            window.removeEventListener('blur', away);
            setChoosingTalkKey(false);
            // After the save of a key just pressed: the answer says whether the new key works.
            void pauseDictationKey(false);
        };
    }, [recording]);

    const combination = !parts.side;
    const items = [
        ...sideKeys(os).map((side) => ({
            id: side as string,
            title: sideTitle(side, os),
            sub: side === 'AltRight' ? t.sideAltSub : side === 'Fn' ? t.sideFnSub : undefined,
        })),
        {
            id: 'combination',
            title: t.keyCombo,
            sub: t.keyComboSub(mac),
            under: (
                <div class="k-set-dict-combo">
                    <kbd class={`k-set-voice-key${recording ? ' is-waiting' : ''}`}>
                        {recording ? t.keyPress : dictationKeyLabel(combination ? key : fallback, os)}
                    </kbd>
                    <Button
                        size="sm"
                        disabled={busy}
                        onClick={own(() => {
                            setProblem(null);
                            setRecording(!recording);
                        })}
                    >
                        {recording ? t.keyCancel : t.keyRecord}
                    </Button>
                    {combination && !recording && !sameKey(key, fallback) && (
                        <Button size="sm" disabled={busy} onClick={own(() => void pick(fallback))}>
                            {t.keyDefault(dictationKeyLabel(fallback, os))}
                        </Button>
                    )}
                </div>
            ),
        },
    ];

    return (
        <Sheet title={t.keyTitle} icon={<KKeyboard size={20} />} onClose={onClose}>
            {mac && !view.trusted && <Note tone="warn">{t.keyWarnAccess}</Note>}
            {mac && <Note>{t.keyWarnFn}</Note>}
            <WinSection>
                <RadioRows
                    label={t.keyTitle}
                    value={parts.side ?? 'combination'}
                    disabled={busy}
                    onPick={(id) => {
                        if (id !== 'combination') return void pick(id);
                        // The combination shown in its row: the one chosen before, else the usual one.
                        if (!combination) void pick(fallback);
                    }}
                    items={items}
                />
            </WinSection>
            <p class="k-set-voice-note">{recording ? t.keyPressSub : kind === 'modifier' ? t.keyHoldTwice : t.keyHoldOnce}</p>
            {problem && <Note tone="danger">{problem}</Note>}
            {view.keyProblem && <Note tone="danger">{t.keyProblem(view.keyProblem)}</Note>}
        </Sheet>
    );
}

type PhraseId = 'slip' | 'list' | 'whisper' | 'two';
const PHRASES: PhraseId[] = ['slip', 'list', 'whisper', 'two'];

function phraseOf(id: PhraseId): { title: string; text: string } {
    const t = tr.dictation;
    if (id === 'list') return { title: t.phraseList, text: t.phraseListText };
    if (id === 'whisper') return { title: t.phraseWhisper, text: t.phraseWhisperText };
    if (id === 'two') return { title: t.phraseTwo, text: t.phraseTwoText };
    return { title: t.phraseSlip, text: t.phraseSlipText };
}

/** Seconds with one decimal: «0,4». */
const secondsOf = (ms: number): string => formatNumber(ms / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/**
 * «Попробовать» (Saydrift's «Try it»): a phrase to read, then the key or «Говорить». The text is shown here, never
 * inserted, with where it was recognised, how fast and how many words a minute. While the window is open the key is
 * readied for a test (`POST /try {now:false}`, two minutes, again before they pass and after each test); closing it
 * takes the test back (`POST /finish {cancel:true}`).
 */
function TryWindow({
    view,
    hear,
    onClose,
}: {
    view: DictationView;
    hear: (listener: ((event: DictationEvent) => void) | null) => void;
    onClose: () => void;
}) {
    const t = tr.dictation;
    const [phrase, setPhrase] = useState<PhraseId>('slip');
    const [state, setState] = useState<TryState>({ phase: 'ready' });
    const [problem, setProblem] = useState<string | null>(null);
    const mac = view.os === 'mac';

    const arm = (): void => void api.tryDictation(false).catch((error) => setProblem(problemOf(error)));

    useEffect(() => {
        arm();
        const timer = window.setInterval(arm, ARM_EVERY_MS);
        hear((event) => {
            setState((was) => tryNext(was, event));
            if (event.type === 'tried' || event.type === 'done') arm();
        });
        return () => {
            window.clearInterval(timer);
            hear(null);
            // Closed: a test going on is dropped, one still waiting is taken back. The next dictation goes in again.
            void api.finishDictation(true).catch(() => undefined);
        };
    }, []);

    useEffect(() => {
        if (state.phase !== 'starting') return;
        const timer = window.setTimeout(() => setState((was) => (was.phase === 'starting' ? { phase: 'ready' } : was)), START_FOR_MS);
        return () => window.clearTimeout(timer);
    }, [state.phase]);

    const speak = async (): Promise<void> => {
        setProblem(null);
        setState({ phase: 'starting' });
        try {
            const answer = await api.tryDictation(true);
            if (!answer.waiting) setState({ phase: 'ended', ending: answer.ending ?? 'cancelled' });
        } catch (error) {
            setProblem(problemOf(error));
            setState({ phase: 'ready' });
        }
    };
    const finish = (cancel: boolean): void => {
        if (!cancel) setState((was) => (was.phase === 'listening' ? { phase: 'thinking', text: was.text } : was));
        void api.finishDictation(cancel).catch((error) => setProblem(problemOf(error)));
    };

    const shown = phraseOf(phrase);
    let heard: preact.ComponentChildren = null;
    if (state.phase === 'starting' || state.phase === 'listening') {
        const text = state.phase === 'listening' ? state.text : '';
        heard = (
            <p class={`k-set-dict-heard${text ? '' : ' is-waiting'}`} aria-live="polite">
                {text || t.listening}
            </p>
        );
    } else if (state.phase === 'thinking') {
        heard = (
            <p class={`k-set-dict-heard${state.text ? '' : ' is-waiting'}`} aria-live="polite">
                {state.text || t.thinking}
            </p>
        );
    } else if (state.phase === 'result') {
        const tried = state.tried;
        heard = tried.text.trim() ? (
            <>
                <p class="k-set-dict-heard" aria-live="polite">
                    {tried.text}
                </p>
                <Chips>
                    <Chip tone={tried.atHome ? 'ok' : 'warn'}>
                        {tried.atHome ? t.heardHere(secondsOf(tried.recognizedMs)) : t.heardCloud(secondsOf(tried.recognizedMs))}
                    </Chip>
                    {tried.perMinute > 0 && <Chip tone="outline">{t.perMinute(tried.perMinute)}</Chip>}
                </Chips>
            </>
        ) : (
            <Note tone="warn">{t.triedNothing}</Note>
        );
    } else if (state.phase === 'ended') {
        heard = <Note tone={state.ending === 'cancelled' ? undefined : 'warn'}>{endingLine(state.ending, mac)}</Note>;
    }

    return (
        <Sheet title={t.tryWindow} icon={<KDictation size={20} />} onClose={onClose}>
            <p class="k-sub">{t.tryHow(dictationKeyLabel(view.settings.key, view.os))}</p>
            <div class="k-set-dict-try">
                <Segments<PhraseId>
                    role="group"
                    label={t.phrasesLabel}
                    value={phrase}
                    onChange={setPhrase}
                    items={PHRASES.map((id) => ({ id, label: phraseOf(id).title }))}
                />
                <p class="k-set-voice-passage">{shown.text}</p>
                {heard}
                <div class="k-set-dict-actions">
                    {state.phase === 'listening' ? (
                        <>
                            <Button kind="dark" onClick={() => finish(false)}>
                                {t.finish}
                            </Button>
                            <Button onClick={() => finish(true)}>{t.cancel}</Button>
                        </>
                    ) : state.phase === 'starting' || state.phase === 'thinking' ? (
                        <Button kind="dark" busy>
                            {state.phase === 'thinking' ? t.thinking : t.speak}
                        </Button>
                    ) : (
                        <Button kind="dark" icon={<KMic size={16} />} onClick={() => void speak()}>
                            {t.speak}
                        </Button>
                    )}
                </div>
                <p class="k-set-voice-note">{t.tryKept}</p>
            </div>
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}
