// One onboarding → «Колонка» (docs/plans/onboarding-simple.md): a hub on a speaker. Who answers on it (onb/answer.tsx,
// three modes in plain words with examples), and one line about its word: «Алиса», or a word app that stands on it.

import { useState } from 'preact/hooks';

import { problemOf } from '../../api';
import { tr } from '../../i18n';
import { KWave } from '../../kit/icons';
import { Button, Note, Row, RowGroup, Tile } from '../../kit/parts';
import { Sheet } from '../../ui/sheet';
import { aliceOnly, chooseWord, useCallWords } from '../call-words';
import { AnswerStep } from './answer';
import { notePick } from './record';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-hub.css';
import '../../ui/onb-steps.css';

function CallWords() {
    const t = tr.onbHub.speaker;
    const s = tr.onbSteps.speaker;
    const { words, reload, station } = useCallWords();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [open, setOpen] = useState(false);
    if (!words || words.length === 0) return null;
    const on = words.find((word) => word.enabled);
    const pick = async (id: string | null) => {
        setBusy(true);
        setProblem(null);
        try {
            if (id) await chooseWord(station, id);
            else await aliceOnly(station, words);
            notePick({ what: 'wake', picked: id ?? 'alice' });
            reload();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const option = (id: string | null, label: string) => {
        const mine = (on?.id ?? null) === id;
        return (
            <button key={id ?? 'alice'} type="button" role="radio" aria-checked={mine} class={`os-way${mine ? ' is-on' : ''}`} disabled={busy} onClick={() => void pick(id)}>
                <span class="os-radio" aria-hidden="true" />
                <span class="os-way-text">
                    <b>{label}</b>
                </span>
            </button>
        );
    };
    return (
        <>
            <RowGroup>
                <Row
                    icon={
                        <Tile>
                            <KWave size={18} />
                        </Tile>
                    }
                    title={s.word(on?.word ?? t.alice)}
                    sub={s.wordSub}
                    end={
                        <Button size="sm" onClick={() => setOpen(true)}>
                            {s.wordChange}
                        </Button>
                    }
                />
            </RowGroup>
            {open && (
                <Sheet
                    title={s.wordTitle}
                    about={t.callNote}
                    icon={<KWave size={20} />}
                    onClose={() => setOpen(false)}
                    footer={
                        <Button kind="dark" onClick={() => setOpen(false)}>
                            {tr.onbSteps.ready}
                        </Button>
                    }
                >
                    <div class="os-ways" role="radiogroup" aria-label={s.wordTitle}>
                        {option(null, `«${t.alice}»`)}
                        {words.map((word) => option(word.id, `«${word.word}»`))}
                    </div>
                    {problem && <Note tone="danger">{problem}</Note>}
                </Sheet>
            )}
        </>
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
