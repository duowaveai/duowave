// «Возможности» (docs/plans/settings-simple.md): what DuoWave does on this computer beside the talk, each as a card with its
// moving picture, its state and its switch. A press on a card opens the feature's page, the switch only turns it on or off.
// The three work on the computer the panel is open on, and the label at the head of each page says so (./page.tsx).

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { type DictationView, type MeetingsView, type TouchView, api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { KChevron } from '../../kit/icons';
import { Chip, Kbd, State, Toggle } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { dictationKeyLabel, dictationShown, readDictation, useDictation } from '../../voice/dictation';
import { meetingsShown, readMeetings, saveMeetings, useMeetings } from '../../voice/meetings';
import { useTalkKeyChoice } from '../../voice/talk-key';
import { readTouch, setTouchView, touchShown, touchStepsLeft, useTouch } from '../../voice/touch';
import { switchDictation } from '../dictation';
import { HowExample } from '../how-example';
import { TouchExample, TouchKeyWindow, touchUnready } from '../touch';
import { TouchSetupWindow } from '../touch-setup';
import { SetPage, pageTitle } from './page';
import '../../kit/areas/set-voice.css';
import '../../kit/areas/set-features.css';

type FeatureId = 'dictation' | 'meetings' | 'touch';

export function FeaturesPage() {
    const dictation = useDictation();
    const meetings = useMeetings();
    const touch = useTouch();
    return (
        <SetPage id="features">
            <div class="k-set-feat-cards">
                {dictation && dictationShown() && <DictationCard view={dictation} />}
                {meetings && meetingsShown() && <MeetingsCard view={meetings} />}
                {touch && touchShown() && <TouchCard view={touch} />}
            </div>
        </SetPage>
    );
}

/** The switch of a card: one change at a time, and what went wrong with it. */
function useFlip(): { busy: boolean; problem: string | null; flip: (work: () => Promise<unknown>) => void } {
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const flip = (work: () => Promise<unknown>): void => {
        setBusy(true);
        setProblem(null);
        void work()
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return { busy, problem, flip };
}

/** A state that changes by itself is read again while it stands: a permission is given in the system's own settings, a
 * recording ends, ScreenWave downloads its model. */
function useFresh(moving: boolean, read: () => Promise<unknown>): void {
    useEffect(() => {
        if (!moving) return;
        const timer = window.setInterval(() => void read(), 2_000);
        return () => window.clearInterval(timer);
    }, [moving]);
}

/**
 * A feature's card. The title is the button and its press area covers the card; the switch stands above that area, so
 * neither is inside the other. No `onChange`: this computer cannot run the feature, and there is no switch. `state`: what
 * it is ready for now; a card that is off says only that.
 */
function FeatureCard({
    id,
    picture,
    line,
    state,
    on,
    busy,
    note,
    problem,
    onChange,
}: {
    id: FeatureId;
    picture: ComponentChildren;
    line: string;
    state?: ComponentChildren;
    on: boolean;
    busy: boolean;
    note?: string | null;
    problem: string | null;
    onChange?: (on: boolean) => void;
}) {
    const panel = usePanel();
    const title = pageTitle(id);
    return (
        <article class="k-set-feat-card">
            <div class="k-set-feat-pic">{picture}</div>
            <div class="k-set-feat-words">
                <h2 class="k-h3">
                    <button type="button" class="k-set-feat-open" onClick={() => panel.go('settings', id)}>
                        {title}
                        <KChevron size={16} />
                    </button>
                </h2>
                <p class="k-set-feat-line">{line}</p>
            </div>
            {note && <p class="k-set-voice-note">{note}</p>}
            {problem && <p class="k-set-voice-note is-error">{problem}</p>}
            <div class="k-set-feat-foot">
                <span class="k-set-feat-state">{on || !onChange ? state : <State>{tr.common.off}</State>}</span>
                {onChange && <Toggle checked={on} label={title} busy={busy} onChange={onChange} />}
            </div>
        </article>
    );
}

function DictationCard({ view }: { view: DictationView }) {
    const { busy, problem, flip } = useFlip();
    const talk = useTalkKeyChoice();
    const [moved, setMoved] = useState<string | null>(null);
    const { on, key } = view.settings;
    useFresh(on && !view.trusted, readDictation);
    const change = (next: boolean): void => {
        setMoved(null);
        flip(async () => setMoved(await switchDictation(next, view, talk)));
    };
    return (
        <FeatureCard
            id="dictation"
            picture={<HowExample kind="dictation" />}
            line={tr.setFeatures.dictation}
            state={view.trusted ? <Kbd>{dictationKeyLabel(key, view.os)}</Kbd> : <Chip tone="warn">{tr.setFeatures.needsAccess}</Chip>}
            on={on}
            busy={busy}
            note={on ? moved : null}
            problem={problem}
            onChange={change}
        />
    );
}

function MeetingsCard({ view }: { view: MeetingsView }) {
    const { busy, problem, flip } = useFlip();
    useFresh(!!view.recording, readMeetings);
    return (
        <FeatureCard
            id="meetings"
            picture={<HowExample kind="meetings" />}
            line={tr.setFeatures.meetings}
            state={view.recording ? <State tone="run">{tr.meetings.recording}</State> : <Chip>{tr.setFeatures.recordings(view.meetings.length)}</Chip>}
            on={view.settings.on !== false}
            busy={busy}
            problem={problem}
            onChange={(on) => flip(() => saveMeetings({ on }))}
        />
    );
}

/** Turned on with steps left, ScreenWave opens its window of first steps here, as its own page does. */
function TouchCard({ view }: { view: TouchView }) {
    const { busy, problem, flip } = useFlip();
    const [open, setOpen] = useState<{ setup: boolean; key: boolean }>({ setup: false, key: false });
    const { on, key } = view.settings;
    const unfit = view.machine.fit === 'no';
    const left = on && !unfit && touchUnready(view);
    useFresh(left, readTouch);
    const change = (next: boolean): void =>
        flip(async () => {
            const fresh = await api.setTouch({ on: next });
            setTouchView(fresh);
            if (next && touchUnready(fresh)) setOpen({ setup: true, key: false });
        });
    const state = unfit ? (
        <Chip>{tr.setFeatures.unfit}</Chip>
    ) : left ? (
        <Chip tone="warn">{tr.touch.cardLeft(Math.max(touchStepsLeft(view), 1))}</Chip>
    ) : view.wayland ? (
        <State tone="ok">{tr.common.on}</State>
    ) : (
        <Kbd>{dictationKeyLabel(key, view.os)}</Kbd>
    );
    return (
        <>
            <FeatureCard
                id="touch"
                picture={<TouchExample />}
                line={tr.setFeatures.touch}
                state={state}
                on={on}
                busy={busy || !!view.acting}
                problem={problem}
                onChange={unfit ? undefined : change}
            />
            {open.setup && <TouchSetupWindow view={view} onClose={() => setOpen({ setup: false, key: false })} onKey={() => setOpen({ setup: true, key: true })} />}
            {open.key && <TouchKeyWindow view={view} onClose={() => setOpen({ setup: true, key: false })} />}
        </>
    );
}
