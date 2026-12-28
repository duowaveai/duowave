// «Возможности» (docs/plans/settings-simple.md): what DuoWave does on this computer beside the talk, each as a card with its
// moving picture, its key and its switch. A press on a card opens the feature's page, the switch only turns it on or off.
// Under them, the apps that keep settings on a page of their own (`contributes.panel.menu.settings`).

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { type DictationView, type MeetingsView, type TouchView, api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { KChevron } from '../../kit/icons';
import { Chip, Kbd, Row, Section, Toggle } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { useMenuApps } from '../../shell/menu-apps';
import { AppIcon } from '../../ui/app-icon';
import { dictationKeyLabel, dictationShown, useDictation } from '../../voice/dictation';
import { meetingsShown, saveMeetings, useMeetings } from '../../voice/meetings';
import { useTalkKeyChoice } from '../../voice/talk-key';
import { setTouchView, touchShown, touchStepsLeft, useTouch } from '../../voice/touch';
import { switchDictation } from '../dictation';
import { HowExample } from '../how-example';
import { TouchExample, TouchKeyWindow, touchUnready } from '../touch';
import { TouchSetupWindow } from '../touch-setup';
import { SetPage, pageTitle } from './page';
import '../../kit/areas/set-voice.css';
import '../../kit/areas/set-features.css';

type FeatureId = 'dictation' | 'meetings' | 'touch';

export function FeaturesPage() {
    const panel = usePanel();
    const dictation = useDictation();
    const meetings = useMeetings();
    const touch = useTouch();
    const apps = [...useMenuApps().values()].filter((app) => app.settings).sort((one, two) => one.title.localeCompare(two.title));
    const cards = [
        dictation && dictationShown() && <DictationCard key="dictation" view={dictation} />,
        meetings && meetingsShown() && <MeetingsCard key="meetings" view={meetings} />,
        touch && touchShown() && <TouchCard key="touch" view={touch} />,
    ].filter(Boolean);
    return (
        <SetPage id="features">
            {cards.length > 0 && <div class="k-set-feat-cards">{cards}</div>}
            {apps.length > 0 && (
                <Section title={tr.setFeatures.apps} group>
                    {apps.map((app) => (
                        <Row
                            key={app.id}
                            icon={<AppIcon id={app.id} title={app.title} icon={app.icon} image={app.picture} size={32} quiet />}
                            title={app.title}
                            onClick={() => panel.go(app.page, app.settings)}
                        />
                    ))}
                </Section>
            )}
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

/**
 * A feature's card. The title is the button and its press area covers the card; the switch stands above that area, so
 * neither is inside the other. No `onChange`: this computer cannot run the feature, and there is no switch.
 */
function FeatureCard({
    id,
    picture,
    line,
    chip,
    on,
    busy,
    note,
    problem,
    onChange,
}: {
    id: FeatureId;
    picture: ComponentChildren;
    line: string;
    chip?: ComponentChildren;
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
                <span class="k-set-feat-chip">{chip}</span>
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
    const change = (next: boolean): void => {
        setMoved(null);
        flip(async () => setMoved(await switchDictation(next, view, talk)));
    };
    return (
        <FeatureCard
            id="dictation"
            picture={<HowExample kind="dictation" />}
            line={tr.setFeatures.dictation}
            chip={on && !view.trusted ? <Chip tone="warn">{tr.setFeatures.needsAccess}</Chip> : <Kbd>{dictationKeyLabel(key, view.os)}</Kbd>}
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
    return (
        <FeatureCard
            id="meetings"
            picture={<HowExample kind="meetings" />}
            line={tr.setFeatures.meetings}
            chip={<Chip>{tr.setFeatures.recordings(view.meetings.length)}</Chip>}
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
    const change = (next: boolean): void =>
        flip(async () => {
            const fresh = await api.setTouch({ on: next });
            setTouchView(fresh);
            if (next && touchUnready(fresh)) setOpen({ setup: true, key: false });
        });
    const chip = unfit ? (
        <Chip>{tr.setFeatures.unfit}</Chip>
    ) : on && touchUnready(view) ? (
        <Chip tone="warn">{tr.touch.cardLeft(Math.max(touchStepsLeft(view), 1))}</Chip>
    ) : view.wayland ? undefined : (
        <Kbd>{dictationKeyLabel(key, view.os)}</Kbd>
    );
    return (
        <>
            <FeatureCard
                id="touch"
                picture={<TouchExample />}
                line={tr.setFeatures.touch}
                chip={chip}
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
