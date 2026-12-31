// What the pages of «Возможности» share (docs/plans/settings-simple.md): the row with the feature's switch and how much
// memory and RAM it takes (docs/plans/simpler-hub.md, decision 16), what hears with its window, the microphone's window,
// and the line that hearing is not ready, which stands first on the page.

import type { ComponentChildren, JSX } from 'preact';

import type { DictationHearing, DictationHearingState, DictationView } from '../../api';
import { tr } from '../../i18n';
import { KMic, KWave } from '../../kit/icons';
import { Banner, Button, Chip, Note, Tile, Toggle } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { Sheet } from '../../ui/sheet';
import { VIA } from '../../via';
import { RadioRows } from '../voice-input';
import { pageTitle } from './page';
import '../../kit/areas/set-voice.css';
import '../../kit/areas/set-features.css';

/** «Микрофон»: «Автоматически» stands for none chosen. */
const AUTO = '__auto';

/** A button inside a row that is a choice: its press is not the row's. */
export const own =
    (act: () => void) =>
    (event: JSX.TargetedMouseEvent<HTMLButtonElement>): void => {
        event.stopPropagation();
        act();
    };

/** The feature's switch, with a button beside it («Начать запись») where it has one. */
export function FeatureRow({
    icon,
    title,
    sub,
    size,
    on,
    busy,
    onChange,
    children,
}: {
    icon: ComponentChildren;
    title: string;
    sub?: ComponentChildren;
    size: string;
    on: boolean;
    busy?: boolean;
    onChange: (on: boolean) => void;
    children?: ComponentChildren;
}) {
    return (
        <div class={`k-row${children ? ' k-set-voice-wrap' : ''}`}>
            <Tile>{icon}</Tile>
            <span class="k-row-main">
                <span class="k-row-t">{title}</span>
                <span class="k-row-s">{sub || size}</span>
                {sub && <span class="k-row-note">{size}</span>}
            </span>
            <span class="k-row-end">
                {children}
                <Toggle checked={on} label={title} busy={busy} onChange={onChange} />
            </span>
        </div>
    );
}

/** A chosen device or a side as a row's value: a long name is cut, the row stays one line. */
export function Picked({ children }: { children: ComponentChildren }) {
    return <span class="k-set-feat-picked">{children}</span>;
}

/** What hears with a choice now, or why not. */
export function hearsLine(state: DictationHearingState, where: 'home' | 'cloud'): string {
    const t = tr.dictation;
    if (state.ready) {
        if (!state.model) return where === 'home' ? t.hearingHome : t.hearingCloud;
        return where === 'home' ? t.hearsHome(state.model) : t.hearsCloud(state.model);
    }
    if (state.why === 'noHome') return t.whyNoHome;
    if (state.why === 'notReady') return t.whyNotReady;
    // DuoWave's hearing closed by its budget or its plan says so in the gateway's own words.
    if (state.problem) return state.problem;
    return t.whyNoCloud;
}

/** The choice of what hears as a row's value. */
export const hearingName = (hearing: DictationHearing): string =>
    hearing === 'talk' ? tr.dictation.hearingTalk : hearing === 'home' ? tr.setFeatures.thisComputer : tr.dictation.hearingCloud;

/** The way to the home's hearing: «Разговор». Through the pass that page is the other device's, so no way there. */
function OpenTalk({ small }: { small?: boolean }) {
    const panel = usePanel();
    if (VIA) return null;
    return (
        <Button size={small ? 'sm' : undefined} onClick={own(() => panel.go('settings', 'talk'))}>
            {tr.setFeatures.openPage(pageTitle('talk'))}
        </Button>
    );
}

/** A feature is on and cannot hear: a model still coming down, no cloud set up. First on its page, with the way out. */
export function DeafBanner({ state, where, onCloud }: { state: DictationHearingState; where: 'home' | 'cloud'; onCloud?: () => void }) {
    const t = tr.dictation;
    return (
        <Banner
            tone="warn"
            icon={<KMic size={16} />}
            title={t.endNotReady}
            text={hearsLine(state, where)}
            actions={VIA ? undefined : onCloud ? <Button onClick={onCloud}>{t.setUpCloud}</Button> : <OpenTalk />}
        />
    );
}

/**
 * «Чем распознавать»: this computer or the cloud, and «Как в разговоре» first where the gateway has it (`talk`, one choice
 * for talk and dictation: owner 19.12, variant Б). Call notes choose for themselves and give no `talk`.
 */
export function HearingWindow({
    value,
    view,
    talk,
    note,
    problem,
    busy,
    onPick,
    onCloud,
    onClose,
}: {
    value: DictationHearing;
    view: { home: DictationHearingState; cloud: DictationHearingState };
    talk?: 'home' | 'cloud';
    note: string;
    problem?: string | null;
    busy: boolean;
    onPick: (hearing: DictationHearing) => void;
    onCloud: () => void;
    onClose: () => void;
}) {
    const t = tr.dictation;
    const cloudChip = <Chip tone="warn">{t.hearingCloudChip}</Chip>;
    const under = (button: ComponentChildren) => <div class="k-set-voice-under is-inner"><div>{button}</div></div>;
    return (
        <Sheet title={t.hearingTitle} icon={<KWave size={20} />} onClose={onClose}>
            <RadioRows<DictationHearing>
                label={t.hearingTitle}
                value={value}
                disabled={busy}
                onPick={onPick}
                items={[
                    ...(talk
                        ? [
                              {
                                  id: 'talk' as const,
                                  title: talk === 'cloud' ? <span class="k-set-voice-pair">{t.hearingTalk} {cloudChip}</span> : t.hearingTalk,
                                  sub: view[talk].ready ? t.hearingTalkSub(talk === 'cloud') : hearsLine(view[talk], talk),
                                  under: VIA ? undefined : under(<OpenTalk small />),
                              },
                          ]
                        : []),
                    {
                        id: 'home',
                        title: t.hearingHome,
                        sub: hearsLine(view.home, 'home'),
                        under: !view.home.ready && !VIA ? under(<OpenTalk small />) : undefined,
                    },
                    {
                        id: 'cloud',
                        title: <span class="k-set-voice-pair">{t.hearingCloud} {cloudChip}</span>,
                        sub: hearsLine(view.cloud, 'cloud'),
                        under: !view.cloud.ready && !VIA ? under(<Button size="sm" onClick={own(onCloud)}>{t.setUpCloud}</Button>) : undefined,
                    },
                ]}
            />
            <p class="k-set-voice-note">{note}</p>
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}

type Microphone = DictationView['microphones'][number];

function micTags(microphone: Microphone): string | undefined {
    const t = tr.dictation;
    const tags: string[] = [];
    if (microphone.builtIn) tags.push(t.micBuiltIn);
    if (microphone.bluetooth) tags.push(t.micBluetooth);
    if (microphone.default) tags.push(t.micSystem);
    return tags.length ? tags.join(' · ') : undefined;
}

/** The chosen microphone as a row says it: its name, «Автоматически» with none, and whether it is gone now. */
export function micNow(chosen: string | null, microphones: Microphone[]): { name: string; missing: boolean } {
    const found = microphones.find((microphone) => microphone.id === chosen);
    return { name: found?.name ?? tr.setFeatures.auto, missing: !!chosen && !found };
}

/** The feature's own microphone: «Автоматически» first, then what the computer has. */
export function MicrophoneWindow({
    chosen,
    microphones,
    problem,
    busy,
    onPick,
    onClose,
}: {
    chosen: string | null;
    microphones: Microphone[];
    problem?: string | null;
    busy: boolean;
    onPick: (id: string | null) => void;
    onClose: () => void;
}) {
    const t = tr.dictation;
    const { missing } = micNow(chosen, microphones);
    return (
        <Sheet title={t.micTitle} icon={<KMic size={20} />} onClose={onClose}>
            <RadioRows
                label={t.micTitle}
                value={chosen ? (missing ? null : chosen) : AUTO}
                disabled={busy}
                onPick={(id) => onPick(id === AUTO ? null : id)}
                items={[
                    { id: AUTO, title: t.micAuto, sub: t.micAutoSub },
                    ...microphones.map((microphone) => ({ id: microphone.id, title: microphone.name, sub: micTags(microphone) })),
                ]}
            />
            {missing && <p class="k-set-voice-note is-warn">{t.micMissing}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}
