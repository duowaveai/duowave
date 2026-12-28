// The third screen, «Первая фраза» (docs/plans/onboarding-simple.md), on every branch. On this computer the system's
// permissions come first, as a screen of their own (onb/perms.tsx). Then a real talk at the left: what the key does, the
// button «Сказать», and under it three lines from the log of this request (what was heard, thought and said, each with
// its time and where it ran); dictation's switch and key stand under them. At the right «Попробуйте сами» (try.tsx): a
// show of what one can say, nothing done for real. Keys, microphone, output and voice are in «Расширенные настройки».

import { useEffect, useState } from 'preact/hooks';

import { api, type Place, type RequestStep, type RequestView } from '../../api';
import { tr } from '../../i18n';
import { KMic } from '../../kit/icons';
import { Button, Card, Chip, Row, RowGroup } from '../../kit/parts';
import { usePoll } from '../../poll';
import { micOn, onMic, toggleListening } from '../../voice/mic';
import type { Permissions } from '../../ui/permissions';
import { needs } from '../../ui/permissions';
import { Sheet } from '../../ui/sheet';
import { readAppVoice } from '../../voice/app-voice';
import { useDictation } from '../../voice/dictation';
import { wakeNow } from '../setup-notes';
import { useSetupTruth } from '../setup-truth';
import { useVariants } from '../variants';
import { DictationKeys, KeyPicker } from './key-picker';
import { DictationCard, TalkKeyRows } from './key-rows';
import { MicCheck } from './mic';
import { useStepNav } from './nav';
import { PermsScreen, permRows, usePermsShown } from './perms';
import { PartWindow } from './sign-in-card';
import type { Branch } from './steps';
import { pendingOf } from './trip';
import { TryStep } from './try';
import '../../ui/onb-first.css';
import '../../ui/onb-steps.css';

/** The log is read this often while the step is open: the answer shows right after the talk. */
const TRACE_MS = 1_500;

/** The step of the request's way by its phase. */
function stepOf(request: RequestView, phase: RequestStep['phase']): RequestStep | undefined {
    return request.steps.find((step) => step.phase === phase);
}

/** Where a step ran: on this computer or through the internet. */
function placeOf(by: Place | undefined): 'here' | 'cloud' | null {
    if (by === 'own') return 'here';
    if (by === 'cloud' || by === 'agent') return 'cloud';
    return null;
}

/** The read while a talk goes on: the answer's steps show as they come. */
const TRACE_LIVE_MS = 400;

/** One line of the talk: what, by what, how long and where; the line under way shows a spinner and what goes on. */
function TraceLine({ label, text, step, pending }: { label: string; text?: string; step?: RequestStep; pending?: string }) {
    const t = tr.onbComputer.hello;
    const where = placeOf(step?.by);
    return (
        <li class={`of-line${pending ? ' is-pending' : ''}`} aria-busy={pending ? true : undefined}>
            <span class="of-line-top">
                <span class="of-label">{label}</span>
                {pending && <span class="k-spinner of-spin" aria-hidden="true" />}
                {!pending && step?.ms != null && <span class="of-ms">{t.seconds(step.ms)}</span>}
                {where && <Chip tone={where === 'here' ? 'ok' : 'outline'}>{tr.variants.side[where]}</Chip>}
            </span>
            {text && <span class="of-text">«{text}»</span>}
            {pending && <span class="of-what">{pending}</span>}
            {!pending && step?.what && <span class="of-what">{step.what}</span>}
        </li>
    );
}

/** The last request since the step was opened: the way of this talk. */
function useLastTrip(listening: boolean): RequestView | null {
    const [since] = useState(() => Date.now());
    const [trip, setTrip] = useState<RequestView | null>(null);
    // Read often while the person talks or the answer is on its way, so each step shows when it comes.
    const live = listening || trip?.status === 'active';
    usePoll({
        every: live ? TRACE_LIVE_MS : TRACE_MS,
        read: (signal) =>
            api
                .requests({ limit: 3 })
                .then(({ requests }) => {
                    if (signal.aborted) return;
                    const fresh = requests.find((request) => Date.parse(request.startedAt) >= since - 1000);
                    if (fresh) setTrip(fresh);
                })
                .catch(() => undefined),
    });
    return trip;
}

/** «Расширенные настройки» of the phrase: both keys, the microphone with its check, the output, DiVi's voice. */
export function AdvancedPhrase({ onClose }: { onClose: () => void }) {
    const t = tr.onbSteps.advPhrase;
    const p = tr.onbSteps.phrase;
    const variants = useVariants();
    const dictation = useDictation();
    const [voice, setVoice] = useState(false);
    return (
        <Sheet
            title={tr.onbSteps.advanced}
            about={t.about}
            onClose={onClose}
            footer={
                <Button kind="dark" onClick={onClose}>
                    {tr.onbSteps.ready}
                </Button>
            }
        >
            <section class="os-adv">
                <span class="k-sub os-cap">{t.keys}</span>
                <div class="os-adv-key">
                    <b>{t.talk}</b>
                    <KeyPicker />
                </div>
                {dictation?.settings.on && (
                    <div class="os-adv-key">
                        <b>{p.dictation}</b>
                        <DictationKeys />
                    </div>
                )}
            </section>
            <section class="os-adv">
                <span class="k-sub os-cap">{t.sound}</span>
                <MicCheck />
            </section>
            {!variants.missing && (
                <RowGroup>
                    <Row title={t.voice} sub={variants.view?.voice.title || undefined} onClick={variants.view ? () => setVoice(true) : undefined} chevron />
                </RowGroup>
            )}
            {voice && <PartWindow part="voice" variants={variants} onClose={() => setVoice(false)} />}
        </Sheet>
    );
}

export function FirstStep({ branch, perms }: { branch: Branch; perms: Permissions }) {
    const here = branch === 'computer';
    const [shown, setShown] = usePermsShown(here, perms);
    if (shown === null)
        return (
            <p class="small" role="status">
                {tr.onbSteps.hi.partGoing}
            </p>
        );
    if (shown) return <PermsScreen perms={perms} onDone={() => setShown(false)} />;
    const rows = here ? permRows(perms.view) : [];
    return (
        <Phrase
            speaker={branch === 'speaker'}
            near={rows.some((row) => row.item === 'accessibility' && needs(row))}
            onPerms={rows.length > 0 ? () => setShown(true) : undefined}
        />
    );
}

function Phrase({ speaker, near, onPerms }: { speaker: boolean; near: boolean; onPerms?: () => void }) {
    const t = tr.onbComputer.hello;
    const p = tr.onbSteps.phrase;
    const wake = wakeNow(useSetupTruth(), tr.onbTry.wake.station);
    const variants = useVariants();
    const [listening, setListening] = useState(micOn());
    const [advanced, setAdvanced] = useState(false);
    useEffect(() => onMic(setListening), []);
    // The key works everywhere from the moment Accessibility is allowed: what is said about it is read anew here.
    useEffect(() => void readAppVoice(), []);
    const trip = useLastTrip(listening);
    const pending = pendingOf(trip, listening);
    // A new talk starts with empty lines: the last one's answer does not stay under «Слушаю…».
    const shown = pending === 'listen' ? null : trip;
    // On a speaker there is no key and no dictation, so nothing to set here; «Сказать» stays (the owner, 28.12).
    useStepNav({ advanced: speaker ? undefined : () => setAdvanced(true), onBack: onPerms ? () => (onPerms(), false) : undefined }, [!!onPerms, speaker]);
    const view = variants.view;
    const allReady = !!view && view.hearing.state === 'ready' && view.thinking.state === 'ready' && view.voice.state === 'ready';
    const speak = trip ? stepOf(trip, 'speak') : undefined;
    const answered = !!trip && (trip.status === 'answered' || !!trip.answer);
    return (
        <div class="of">
            <section class="of-talk" aria-labelledby="of-title">
                <h1 id="of-title" class="h2">
                    {p.title}
                </h1>
                {speaker ? <p class="k-lead">{p.speakerSay(wake)}</p> : <TalkKeyRows />}
                <div class="of-say">
                    <Button kind={listening ? 'dark' : 'accent'} icon={<KMic />} wide aria-pressed={listening} onClick={() => toggleListening()} class={listening ? 'of-live' : undefined}>
                        {listening ? t.listening : p.say}
                    </Button>
                </div>

                <Card class="of-trace">
                    <div aria-live="polite">
                        {shown || pending ? (
                            <ul class="of-lines">
                                <TraceLine
                                    label={t.heard}
                                    text={shown?.text}
                                    step={shown ? stepOf(shown, 'recognize') : undefined}
                                    pending={pending === 'listen' ? t.listening : pending === 'heard' ? t.pendingHeard : undefined}
                                />
                                <TraceLine label={t.thought} step={shown ? stepOf(shown, 'think') : undefined} pending={pending === 'thought' ? t.pendingThought : undefined} />
                                <TraceLine label={t.said} text={shown?.answer} step={shown ? speak : undefined} pending={pending === 'said' ? t.pendingSaid : undefined} />
                            </ul>
                        ) : (
                            <p class="of-wait">{speaker ? p.speakerEmpty : p.empty}</p>
                        )}
                        {shown?.error && (
                            <p class="onb-problem of-problem" role="alert">
                                {shown.error}
                            </p>
                        )}
                        {answered && <p class="of-note">{speak ? (allReady ? t.allGood : t.notReady) : t.textOnly}</p>}
                    </div>
                </Card>
                {!speaker && <DictationCard near={near} />}
            </section>

            <TryStep />
            {advanced && <AdvancedPhrase onClose={() => setAdvanced(false)} />}
        </div>
    );
}
