// The pill of an install on its way (docs/plans/app-windows.md, stage 2), beside the dock and in the first steps: «Ставлю
// «Джарвис», 15 %», «Готово: «Джарвис»»; a press opens the app's page. Before it stand the voice that asks for an answer,
// a character whose voice still comes and one chosen before the speaker was ready.

import { useEffect, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { ask } from '../ui/confirm';
import { VoiceWaitingPill, useVoiceAttention, useVoiceGoing } from '../voice/pending-voice';
import { onInstallProgress, showInstall } from './install-state';
import { dropPending, retryPending, usePendingInstall } from './pending-install';
import { runsNow } from './runs';
import { settlingLine, showSettling, useSettling } from './settling';

export function InstallPill({ place }: { place: 'top' | 'side' | 'onb' }) {
    const [, rerender] = useState(0);
    useEffect(() => onInstallProgress(() => rerender((n) => n + 1)), []);
    const runs = runsNow();
    /** What the pill tells of: nothing while its page stands on the screen and says it itself. */
    const progress = runs.some((run) => !run.hidden) ? null : (runs[0] ?? null);
    const busy = runs.some((run) => !run.hidden);
    const over = !progress || progress.finished;
    const waiting = usePendingInstall();
    const settling = useSettling();
    const voiceAsks = useVoiceAttention();
    const voiceGoes = useVoiceGoing();
    const t = tr.wizard;
    // The voice waits for the owner's answer (19.11): the question goes before what is on its way.
    if (voiceAsks && !busy) return <VoiceWaitingPill place={place} />;
    // The character stands, its voice still comes (п. 67): the pill says how far it is, a press opens its window.
    if (settling && !busy && over)
        return (
            <button type="button" class={`waiting-pill waiting-pill-${place}`} onClick={showSettling}>
                {settlingLine(settling)}
            </button>
        );
    // The speaker cannot download the feed of the choice (22.11): why, by a press, and whether to go on waiting.
    if (runs.length === 0 && waiting?.blocked) {
        const { title, blocked } = waiting;
        const choose = async () => {
            const drop = await ask({ title: t.blockedTitle(t.quote(title)), text: t.blockedText(blocked), ok: t.blockedDrop, cancel: t.blockedKeep, danger: true });
            if (drop) dropPending();
            else retryPending();
        };
        return (
            <button type="button" class={`waiting-pill waiting-pill-${place} is-problem`} title={blocked} onClick={() => void choose()}>
                {t.pillBlocked(t.quote(title))}
            </button>
        );
    }
    // Chosen before the speaker was the centre (п. 63): it waits for the speaker, or is being made ready there.
    if (runs.length === 0 && waiting)
        return (
            <span class={`waiting-pill waiting-pill-${place}${waiting.problem ? ' is-problem' : ''}`} role="status" title={waiting.problem}>
                {waiting.step ? t.pillPreparing(t.quote(waiting.title)) : t.pillWaits(t.quote(waiting.title))}
            </span>
        );
    // The voice comes by itself (picked in «Персонаж»): a calm pill with its percent; an install goes before it.
    if (voiceGoes && !busy && over) return <VoiceWaitingPill place={place} />;
    if (!progress) return null;
    const going = runs.filter((run) => !run.finished && !run.failed);
    const line = progress.finished
        ? t.pillDone(t.quote(progress.title))
        : progress.failed
          ? t.pillStopped(progress.failed, t.quote(progress.title))
          : going.length > 1
            ? t.pillMany(going.length, Math.round(going.reduce((sum, run) => sum + run.percent, 0) / going.length))
            : t.pillGoing(t.quote(progress.title), progress.percent);
    return (
        <button type="button" class={`waiting-pill waiting-pill-${place}${progress.failed ? ' is-problem' : ''}`} onClick={() => showInstall(progress.key)}>
            {line}
        </button>
    );
}
