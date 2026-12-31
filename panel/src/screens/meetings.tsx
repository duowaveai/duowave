// «Настройки» → «Встречи» (docs/plans/hearing-core-and-apps.md, stage 3): call notes on this computer. The page shows
// only when the DuoWave app here gave its ears (voice/meetings.ts, `meetingsShown`); everything on it goes to this
// computer's own gateway, past the pass. In order: what is missing, the picture or the meeting going on with its live
// transcript, the switch with «Начать запись», the last recordings; what hears, the microphone and the kind of notes are
// in «Дополнительно» (docs/plans/settings-simple.md). A meeting opens deeper, at `#/settings/meetings/<id>`: its notes,
// its transcript, its folder, its removal.

import { useEffect, useRef, useState } from 'preact/hooks';

import { type MeetingLine, type MeetingListed, type MeetingsSettings, type MeetingWhole, ApiError, api, problemOf } from '../api';
import { formatDate, tr } from '../i18n';
import { KEdit, KStop, KTrash, type KIcon, type KIconProps } from '../kit/icons';
import { More } from '../kit/more';
import { Banner, Button, Chip, Note, Row, RowGroup, Section, Select, SkeletonRows, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { VIA } from '../via';
import { DICTATION_LANGUAGES } from '../voice/dictation-model';
import { readMeetings, saveMeetings, setMeetingsView, useMeetingEvents, useMeetings } from '../voice/meetings';
import { type Live, lengthOf, liveNext, liveOf, minutesOf, notesBlocks, notesBody, strongParts } from '../voice/meetings-model';
import { CloudSpeechWindow } from './cloud-speech';
import { HowExample } from './how-example';
import { languageName } from './local-asr';
import { DeafBanner, FeatureRow, HearingWindow, MicrophoneWindow, Picked, hearingName, hearsLine, micNow } from './set/feature';
import { SetPage, pageTitle } from './set/page';
import { MicDenied } from './talk-parts';
import '../kit/areas/set-voice.css';
import '../kit/areas/set-meetings.css';

/** «Встречи» in the list: two voices, a line of text under them. */
export const KMeetings: KIcon = ({ size = 18, class: cls }: KIconProps) => (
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
        <circle cx="8" cy="8" r="3" />
        <circle cx="16.5" cy="9" r="2.5" />
        <path d="M3 17c.6-2.6 2.6-4 5-4s4.4 1.4 5 4M13.5 16c.5-1.7 1.6-2.7 3-2.7s2.6 1 3 2.7" />
        <path d="M4 21h16" />
    </svg>
);

/** The live transcript shows the last lines: a long meeting's whole text is in its page. */
const LIVE_LINES = 200;

/** A meeting's start as the list says it: «5 декабря, 14:30». */
function whenOf(iso: string): string {
    const day = new Date(iso);
    const thisYear = day.getFullYear() === new Date().getFullYear();
    return formatDate(day, { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit', ...(thisYear ? {} : { year: 'numeric' }) });
}

function titleOf(meeting: MeetingListed): string {
    return meeting.title ?? tr.meetings.untitled(whenOf(meeting.started));
}

/** The clock of the meeting going on, a tick a second. */
function useNow(on: boolean): number {
    const [now, setNow] = useState(Date.now());
    useEffect(() => {
        if (!on) return;
        const timer = window.setInterval(() => setNow(Date.now()), 1_000);
        return () => window.clearInterval(timer);
    }, [on]);
    return now;
}

export function MeetingsSetPage() {
    const panel = usePanel();
    const id = panel.link.item;
    return id ? <MeetingPage key={id} id={id} /> : <MeetingsMain />;
}

/** As many recordings as stand in sight; the rest open in place. */
const RECENT = 3;

/** How many settings of the fold are not as they came (`Meetings::default` of the gateway). */
const changedOf = (settings: MeetingsSettings, supported: boolean): number =>
    [supported && !settings.systemSound, settings.microphone, settings.language, settings.hearing !== 'home', settings.template !== 'standard_meeting'].filter(Boolean).length;

function MeetingsMain() {
    const t = tr.meetings;
    const s = tr.setFeatures;
    const panel = usePanel();
    const view = useMeetings();
    const [live, setLive] = useState<Live | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [open, setOpen] = useState<'hearing' | 'cloud' | 'microphone' | null>(null);
    const [whole, setWhole] = useState(false);
    const app = !!view?.app;
    const now = useNow(!!live);

    // The page opened while a meeting went: what the gateway keeps of it, until the stream says more.
    useEffect(() => {
        const recording = view?.recording;
        if (!recording) return;
        setLive((old) => (old && old.id === recording.id ? old : liveOf(recording)));
    }, [view?.recording?.id]);

    useMeetingEvents(
        (event) => {
            setLive((old) => liveNext(old, event));
            if (event.type === 'started' || event.type === 'stopped' || event.type === 'failed' || (event.type === 'notes' && event.state !== 'writing'))
                void readMeetings();
        },
        app,
        () => void readMeetings(),
    );

    // What stands first on the page while the notes are on: a hearing that is not ready. The line goes by itself.
    const on = app && view?.settings.on !== false;
    const side = view?.settings.hearing ?? 'home';
    const deaf = on && !!view && !view[side].ready;
    useEffect(() => {
        if (!deaf) return;
        const timer = window.setInterval(() => void readMeetings(), 2_000);
        return () => window.clearInterval(timer);
    }, [deaf]);

    if (!view) {
        return (
            <SetPage id="meetings">
                <SkeletonRows rows={4} label={t.reading} />
            </SetPage>
        );
    }
    if (!view.app) {
        return (
            <SetPage id="meetings">
                <Note>{t.notHere}</Note>
            </SetPage>
        );
    }

    const settings = view.settings;
    const systemSound = settings.systemSound && view.systemSound.supported;
    const change = async (patch: Partial<MeetingsSettings>, what: string): Promise<void> => {
        setBusy(what);
        setProblem(null);
        try {
            await saveMeetings(patch);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const start = async (): Promise<void> => {
        setBusy('start');
        setProblem(null);
        try {
            const next = await api.startMeeting();
            setMeetingsView(next);
            if (next.recording) setLive(liveOf(next.recording));
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const stop = async (): Promise<void> => {
        setBusy('stop');
        setProblem(null);
        try {
            const stopped = await api.stopMeeting();
            setLive(null);
            await readMeetings();
            panel.openItem('settings', 'meetings', stopped.id, {});
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const microphone = micNow(settings.microphone, view.microphones);
    const systemSoundWhy = view.os === 'mac' ? t.systemSoundMac : view.os === 'linux' ? t.systemSoundLinux : t.systemSoundNo;
    const listed = view.meetings.filter((meeting) => meeting.state !== 'recording' || meeting.id !== live?.id);
    const name = pageTitle('meetings');

    return (
        <SetPage id="meetings">
            {on && <MicDenied />}
            {deaf && <DeafBanner state={view[side]} where={side} onCloud={side === 'cloud' ? () => setOpen('cloud') : undefined} />}
            {on && !view.writer && <WriterNone />}

            {on && live ? <LiveMeeting live={live} now={now} busy={busy === 'stop'} onStop={() => void stop()} /> : <HowExample kind="meetings" />}
            {/* The feature's switch with what it takes (docs/plans/simpler-hub.md, decision 16 and H8), and beside it the
                recording: what is recorded is said before the press. */}
            <RowGroup label={name}>
                <FeatureRow
                    icon={<KMeetings size={16} />}
                    title={name}
                    sub={on && (systemSound ? t.startSub : t.startSubMic)}
                    size={tr.hub.sharedHearing}
                    on={on}
                    busy={busy === 'on'}
                    onChange={(next) => void change({ on: next }, 'on')}
                >
                    {on && !live && (
                        <Button kind="dark" size="sm" busy={busy === 'start'} disabled={deaf} onClick={() => void start()}>
                            {t.start}
                        </Button>
                    )}
                </FeatureRow>
                <Row
                    icon={
                        <Tile>
                            <KEdit size={16} />
                        </Tile>
                    }
                    title={t.notesAtEnd}
                    sub={
                        // Who writes them, and that the transcript leaves this computer for it: before the switch is turned.
                        view.writer ? (
                            <>
                                {view.writer.model ? t.writer(view.writer.model) : t.writerAny} {view.writer.inCloud && t.writerCloud}
                                <span class="k-row-note">{t.notesAtEndSub}</span>
                            </>
                        ) : (
                            t.notesAtEndSub
                        )
                    }
                    end={<Toggle checked={settings.notesAtEnd} label={t.notesAtEnd} busy={busy === 'notesAtEnd'} onChange={(next) => void change({ notesAtEnd: next }, 'notesAtEnd')} />}
                />
            </RowGroup>

            <Section
                title={s.recent}
                aside={
                    listed.length > RECENT && (
                        <button type="button" class="k-link k-link-button" aria-expanded={whole} onClick={() => setWhole(!whole)}>
                            {whole ? s.fewer : s.all(listed.length)}
                        </button>
                    )
                }
            >
                {listed.length ? (
                    <RowGroup label={s.recent}>
                        {(whole ? listed : listed.slice(0, RECENT)).map((meeting) => (
                            <Row
                                key={meeting.id}
                                title={titleOf(meeting)}
                                sub={`${meeting.title ? `${whenOf(meeting.started)} · ` : ''}${t.minutes(minutesOf(meeting.lengthMs))}`}
                                value={
                                    meeting.writing ? (
                                        <Chip tone="outline">{t.writingChip}</Chip>
                                    ) : meeting.state === 'cut' ? (
                                        <Chip tone="warn">{t.stateCut}</Chip>
                                    ) : meeting.state === 'recording' ? (
                                        <Chip tone="warn">{t.stateRecording}</Chip>
                                    ) : meeting.notes ? (
                                        <Chip tone="ok">{t.notesChip}</Chip>
                                    ) : undefined
                                }
                                onClick={() => panel.openItem('settings', 'meetings', meeting.id, {})}
                            />
                        ))}
                    </RowGroup>
                ) : (
                    <p class="k-set-voice-note">{t.listEmpty}</p>
                )}
            </Section>

            {problem && <Note tone="danger">{problem}</Note>}
            <More id="meetings" inside={s.moreMeetings} changed={changedOf(settings, view.systemSound.supported)}>
                <Section title={t.recordSection}>
                    <RowGroup>
                        <Row
                            title={t.systemSound}
                            sub={view.systemSound.supported ? `${t.systemSoundSub}${view.os === 'mac' ? ` ${t.systemSoundAsk}` : ''}` : systemSoundWhy}
                            end={
                                <Toggle
                                    checked={systemSound}
                                    label={t.systemSound}
                                    disabled={!view.systemSound.supported}
                                    busy={busy === 'systemSound'}
                                    onChange={(next) => void change({ systemSound: next }, 'systemSound')}
                                />
                            }
                        />
                        <Row
                            title={t.micTitle}
                            sub={microphone.missing && <span class="k-row-s is-warn">{tr.dictation.micMissing}</span>}
                            value={<Picked>{microphone.name}</Picked>}
                            disabled={!!live}
                            onClick={() => setOpen('microphone')}
                        />
                    </RowGroup>
                    <p class="k-set-voice-note">{t.kept}</p>
                </Section>

                <Section title={s.transcriptAndNotes} group>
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
                                onChange={(event) => void change({ language: (event.currentTarget as HTMLSelectElement).value || null }, 'language')}
                            >
                                <option value="">{tr.dictation.languageHomeUnknown}</option>
                                {DICTATION_LANGUAGES.map((code) => (
                                    <option key={code} value={code}>
                                        {languageName(code)}
                                    </option>
                                ))}
                            </Select>
                        </span>
                    </div>
                    {/* The gateway has only this computer and the cloud for call notes: no «Как в разговоре» here. */}
                    <Row
                        title={tr.dictation.hearingTitle}
                        sub={hearsLine(view[side], side)}
                        value={<Picked>{hearingName(side)}</Picked>}
                        disabled={!!live}
                        onClick={() => setOpen('hearing')}
                    />
                    <div class="k-row k-set-voice-wrap">
                        <span class="k-row-main">
                            <span class="k-row-t">{t.templateTitle}</span>
                            <span class="k-row-s">{t.templateSub}</span>
                        </span>
                        <span class="k-row-end">
                            <TemplateSelect
                                templates={view.templates}
                                value={settings.template}
                                disabled={busy === 'template'}
                                onPick={(template) => void change({ template }, 'template')}
                            />
                        </span>
                    </div>
                </Section>
            </More>

            {open === 'hearing' && (
                <HearingWindow
                    value={side}
                    view={view}
                    note={t.hearingNote}
                    problem={problem}
                    busy={busy === 'hearing' || !!live}
                    onPick={(next) => next !== 'talk' && void change({ hearing: next }, 'hearing')}
                    onCloud={() => setOpen('cloud')}
                    onClose={() => setOpen(null)}
                />
            )}
            {open === 'microphone' && (
                <MicrophoneWindow
                    chosen={settings.microphone}
                    microphones={view.microphones}
                    problem={problem}
                    busy={busy === 'microphone' || !!live}
                    onPick={(id) => void change({ microphone: id }, 'microphone')}
                    onClose={() => setOpen(null)}
                />
            )}
            {open === 'cloud' && <CloudSpeechWindow part="hearing" onClose={() => setOpen(null)} onChanged={() => void readMeetings()} />}
        </SetPage>
    );
}

/** «Мышление» writes the notes, and it is not set up: the way there. */
function WriterNone() {
    const panel = usePanel();
    return (
        <Banner
            tone="warn"
            icon={<KEdit size={16} />}
            title={tr.meetings.writerNone}
            actions={!VIA && <Button onClick={() => panel.go('settings', 'thinking')}>{tr.setFeatures.openPage(pageTitle('thinking'))}</Button>}
        />
    );
}

function TemplateSelect({ templates, value, disabled, onPick }: { templates: string[]; value: string; disabled?: boolean; onPick: (template: string) => void }) {
    const t = tr.meetings;
    return (
        <Select aria-label={t.templateTitle} value={value} disabled={disabled} onChange={(event) => onPick((event.currentTarget as HTMLSelectElement).value)}>
            {templates.map((template) => (
                <option key={template} value={template}>
                    {t.templates[template] ?? template}
                </option>
            ))}
        </Select>
    );
}

/** A line of the transcript: who, when in the meeting, what. */
function Said({ line }: { line: MeetingLine }) {
    const t = tr.meetings;
    return (
        <div class={`k-set-meet-line is-${line.who}`}>
            <span class="k-set-meet-who">
                {line.who === 'you' ? t.you : t.others}
                <span class="k-set-meet-at">{lengthOf(line.startMs)}</span>
            </span>
            <span class="k-set-meet-text">{line.text}</span>
        </div>
    );
}

/** The meeting going on: its clock, what hears, what went wrong, and the transcript as it comes. */
function LiveMeeting({ live, now, busy, onStop }: { live: Live; now: number; busy: boolean; onStop: () => void }) {
    const t = tr.meetings;
    const box = useRef<HTMLDivElement>(null);
    const lines = live.lines.slice(-LIVE_LINES);
    // The newest line in view, unless the person scrolled up to read.
    useEffect(() => {
        const element = box.current;
        if (!element) return;
        const near = element.scrollHeight - element.scrollTop - element.clientHeight < 80;
        if (near) element.scrollTop = element.scrollHeight;
    }, [lines.length]);
    const trouble = live.trouble;
    return (
        <div class="k-set-meet-live" aria-live="polite">
            <div class="k-set-meet-head">
                <span class="k-set-meet-dot" aria-hidden="true" />
                <span class="k-set-meet-state">{live.finishing !== undefined ? t.finishing(live.finishing) : t.recording}</span>
                <span class="k-set-meet-clock">{lengthOf(now - live.startedMs)}</span>
                <Button kind="dark" size="sm" icon={<KStop size={14} />} busy={busy || live.finishing !== undefined} onClick={onStop}>
                    {t.stop}
                </Button>
            </div>
            <p class="k-set-voice-note">
                {t.microphone(live.microphone)}. {live.systemSound ? t.withSystem : t.withoutSystem}
            </p>
            {live.fellBack && <p class="k-set-voice-note is-warn">{t.fellBack}</p>}
            {trouble && (
                <p class="k-set-voice-note is-error">
                    {trouble.kind === 'saving' ? t.savingFailed(trouble.error) : trouble.who === 'others' ? t.systemStopped(trouble.error) : t.micStopped(trouble.error)}
                </p>
            )}
            {live.missed > 0 && <p class="k-set-voice-note is-warn">{t.missed(live.missed)}</p>}
            <div class="k-set-meet-lines" ref={box}>
                {lines.length ? lines.map((line) => <Said key={line.id} line={line} />) : <p class="k-set-voice-note">{t.waitingWords}</p>}
            </div>
        </div>
    );
}

/** The notes as text: headings, points, tasks with their box, **bold** kept. */
function NotesText({ text }: { text: string }) {
    return (
        <div class="k-set-meet-notes">
            {notesBlocks(text).map((block, at) => {
                const inner = strongParts(block.text).map((part, index) => (part.strong ? <strong key={index}>{part.text}</strong> : part.text));
                if (block.kind === 'heading') return <h3 key={at}>{inner}</h3>;
                if (block.kind === 'item')
                    return (
                        <p key={at} class={`is-item is-depth-${block.depth}${block.done !== undefined ? ' is-task' : ''}`}>
                            <span class="k-set-meet-mark" aria-hidden="true">
                                {block.done === undefined ? '•' : block.done ? '☑' : '☐'}
                            </span>
                            <span>{inner}</span>
                        </p>
                    );
                return <p key={at}>{inner}</p>;
            })}
        </div>
    );
}

/** A meeting whole: deeper than the list, `#/settings/meetings/<id>`. */
function MeetingPage({ id }: { id: string }) {
    const t = tr.meetings;
    const panel = usePanel();
    const view = useMeetings();
    const [whole, setWhole] = useState<MeetingWhole | null | undefined>(undefined);
    const [template, setTemplate] = useState<string | null>(null);
    const [writing, setWriting] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [copied, setCopied] = useState(false);
    const app = !!view?.app;

    const read = (): void =>
        void api.meeting(id).then(setWhole, (error) => {
            if (error instanceof ApiError && error.status === 404) setWhole(null);
            else setProblem(problemOf(error));
        });
    useEffect(read, [id]);

    useMeetingEvents(
        (event) => {
            if (event.type === 'notes' && event.id === id) {
                setWriting(event.state === 'writing');
                if (event.state === 'failed' && event.error) setProblem(t.notesFailed(event.error));
                if (event.state !== 'writing') read();
            }
            if (event.type === 'stopped' && event.id === id) read();
        },
        app,
    );

    useEffect(() => {
        if (!copied) return;
        const timer = window.setTimeout(() => setCopied(false), 2_000);
        return () => window.clearTimeout(timer);
    }, [copied]);

    const back = () => panel.openItem('settings', 'meetings', null, {});
    if (whole === undefined)
        return (
            <div class="k-page">
                <SkeletonRows rows={4} label={t.reading} />
            </div>
        );
    if (whole === null)
        return (
            <div class="k-page">
                <Note>{t.notFound}</Note>
            </div>
        );

    const mac = view?.os === 'mac';
    const chosen = template ?? view?.settings.template ?? 'standard_meeting';
    const busy = writing || whole.writing;
    const makeNotes = async (): Promise<void> => {
        setWriting(true);
        setProblem(null);
        try {
            await api.meetingNotes(id, chosen);
            read();
            void readMeetings();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setWriting(false);
        }
    };
    const copy = async (): Promise<void> => {
        if (!whole.text) return;
        try {
            await navigator.clipboard.writeText(whole.title ? `${whole.title}\n\n${notesBody(whole.text)}` : whole.text);
            setCopied(true);
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const reveal = async (): Promise<void> => {
        setProblem(null);
        try {
            await api.revealMeeting(id);
        } catch (error) {
            setProblem(problemOf(error));
        }
    };
    const remove = async (): Promise<void> => {
        if (!(await ask({ title: t.removeTitle, text: t.removeText, ok: t.removeYes, danger: true }))) return;
        setProblem(null);
        try {
            setMeetingsView(await api.deleteMeeting(id));
            back();
        } catch (error) {
            setProblem(problemOf(error));
        }
    };

    return (
        <div class="k-page">
            <div class="k-set-meet-title">
                <h1 class="k-h1">{titleOf(whole)}</h1>
                <p class="k-sub">
                    {whenOf(whole.started)} · {lengthOf(whole.lengthMs)}
                    {whole.language ? ` · ${languageName(whole.language)}` : ''}
                </p>
            </div>
            {whole.state === 'cut' && <Note tone="warn">{t.cut}</Note>}

            <Section title={t.notesSection}>
                {whole.text ? <NotesText text={whole.text} /> : <p class="k-set-voice-note">{busy ? t.writingNotes : t.noNotes}</p>}
                {!!whole.lines.length && whole.state !== 'recording' && (
                    <div class="k-set-meet-actions">
                        {view && <TemplateSelect templates={view.templates} value={chosen} disabled={busy} onPick={setTemplate} />}
                        <Button kind={whole.text ? 'plain' : 'dark'} busy={busy} disabled={!view?.writer} onClick={() => void makeNotes()}>
                            {busy ? t.writingNotes : whole.text ? t.remakeNotes : t.makeNotes}
                        </Button>
                        {whole.text && <Button onClick={() => void copy()}>{copied ? t.copied : t.copyNotes}</Button>}
                    </div>
                )}
                {!view?.writer && <WriterNone />}
                {view?.writer?.inCloud && <p class="k-set-voice-note">{t.writerCloud}</p>}
            </Section>

            {problem && <Note tone="danger">{problem}</Note>}

            <Section title={t.transcript}>
                {whole.lines.length ? (
                    <div class="k-set-meet-lines is-whole">
                        {whole.lines.map((line) => (
                            <Said key={line.id} line={line} />
                        ))}
                    </div>
                ) : (
                    <p class="k-set-voice-note">{t.transcriptEmpty}</p>
                )}
            </Section>

            <div class="k-set-meet-actions">
                <Button onClick={() => void reveal()}>{t.reveal(mac)}</Button>
                <Button kind="outline" icon={<KTrash size={16} />} disabled={whole.state === 'recording'} onClick={() => void remove()}>
                    {t.remove}
                </Button>
            </div>
        </div>
    );
}
