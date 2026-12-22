// One onboarding → «Колонка» (docs/plans/simpler-hub.md, stage 6f): a hub on a speaker. Who answers on it («Как
// раньше», «Вместе», «Своё»: today's `answer` step) and how to call it: «Алиса», or a word app that stands on it.

import { useState } from 'preact/hooks';

import { problemOf } from '../../api';
import { tr } from '../../i18n';
import { aliceOnly, chooseWord, useCallWords } from '../call-words';
import { AnswerStep } from './answer';
import { notePick } from './record';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-hub.css';

function CallWords() {
    const t = tr.onbHub.speaker;
    const { words, reload, station } = useCallWords();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    if (!words || words.length === 0) return null;
    const on = words.find((word) => word.enabled)?.id ?? null;
    const pick = async (id: string | null) => {
        setBusy(true);
        setProblem(null);
        try {
            if (id) await chooseWord(station, words, id);
            else await aliceOnly(station, words);
            notePick({ what: 'wake', picked: id ?? 'alice' });
            reload();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const option = (id: string | null, label: string) => (
        <button key={id ?? 'alice'} type="button" role="radio" aria-checked={on === id} class={`chip${on === id ? ' chip-lime' : ''}`} disabled={busy} onClick={() => void pick(id)}>
            {label}
        </button>
    );
    return (
        <section class="card card-tight oh-advice">
            <h2 class="h3">{t.callTitle}</h2>
            <div class="oh-chips" role="radiogroup" aria-label={t.callTitle}>
                {option(null, `«${t.alice}»`)}
                {words.map((word) => option(word.id, `«${word.word}»`))}
            </div>
            <p class="small oh-card-note">{t.callNote}</p>
            {problem && (
                <p class="small onb-problem" role="alert">
                    {problem}
                </p>
            )}
        </section>
    );
}

export function SpeakerHubStep() {
    return (
        <div class="oh-stack">
            <AnswerStep />
            <CallWords />
        </div>
    );
}
