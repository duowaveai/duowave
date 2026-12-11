// «Настройки → Чутьё» (stage 7 of docs/plans/agent-first-decisions.md): what the night's «Чутьё учится» found in what
// people corrected — examples of this home for «Чутьё» and for the conversation window, and moves of its thresholds —
// and what is in use. With «Применять самой» off each finding waits for «Принять» or «Отклонить»; on, the night puts
// it in use and «Убрать» takes it away. «Вернуть как было» takes away all that is in use. Each threshold shows the
// code's value, the tuned one and its bounds; below, the last 7 days from the event log. Looking takes journal.view,
// changing settings.edit, as «Сам или агенту» beside it.

import { useState } from 'preact/hooks';

import { api, can, problemOf, type SenseExample, type SenseLessonsView, type SenseMove } from '../../api';
import { language, tr } from '../../i18n';
import { Button, Note, Row, RowGroup, Section, SkeletonRows, Toggle } from '../../kit/parts';
import { usePoll } from '../../poll';
import { usePanel } from '../../shell/context';
import { ask } from '../../ui/confirm';
import { SetPage } from './page';
import { thresholdAbout, thresholdMove, thresholdName, thresholdNumber } from './sense-words';

/** 0.85 → «0,85» in the panel's language. */
const number = (value: number) => thresholdNumber(value, language());

export function SensePage() {
    const t = tr.sense;
    const panel = usePanel();
    const seen = can('journal.view');
    const edit = can('settings.edit');
    const [view, setView] = useState<SenseLessonsView | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState<string | null>(null);
    usePoll({
        on: seen,
        every: 60_000,
        version: panel.version,
        read: (signal) =>
            api
                .senseLessons(signal)
                .then((fresh) => {
                    if (!signal.aborted) setView(fresh);
                })
                .catch((e) => {
                    if (!signal.aborted) setProblem(problemOf(e));
                }),
    });
    if (!seen) return <SetPage id="sense">{null}</SetPage>;
    const act = (key: string, job: () => Promise<SenseLessonsView>) => {
        setBusy(key);
        setProblem(null);
        job()
            .then(setView)
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(null));
    };
    const reset = async () => {
        if (await ask({ title: t.resetTitle, text: t.resetText, ok: t.resetOk })) act('reset', () => api.resetSenseLessons());
    };
    if (!view)
        return (
            <SetPage id="sense">
                {problem ? <Note tone="danger">{problem}</Note> : <SkeletonRows rows={3} label={t.reading} />}
            </SetPage>
        );
    const waiting = { examples: view.examples.filter((one) => one.state === 'proposed'), moves: view.moves.filter((one) => one.state === 'proposed') };
    const applied = { examples: view.examples.filter((one) => one.state === 'applied'), moves: view.moves.filter((one) => one.state === 'applied') };
    const waits = waiting.examples.length + waiting.moves.length;
    const inUse = applied.examples.length + applied.moves.length;
    const off = !edit || busy !== null;
    const exampleSub = (example: SenseExample) =>
        [example.part === 'window' ? t.forWindow : t.forSense, t.rights[example.right] ?? example.right, t.whys[example.why] ?? example.why].join(' · ');
    const moveTitle = (move: SenseMove) =>
        move.state === 'proposed' ? thresholdMove(move.key, move.now, move.then, t, language()) : thresholdMove(move.key, move.from, move.to, t, language());
    const decide = (id: string) =>
        edit ? (
            <span class="flex gap-6">
                <Button size="sm" busy={busy === `accept:${id}`} disabled={off} onClick={() => act(`accept:${id}`, () => api.reviewSenseLessons('accept', [id]))}>
                    {t.accept}
                </Button>
                <Button size="sm" kind="ghost" busy={busy === `reject:${id}`} disabled={off} onClick={() => act(`reject:${id}`, () => api.reviewSenseLessons('reject', [id]))}>
                    {t.reject}
                </Button>
            </span>
        ) : undefined;
    const remove = (id: string, label: string = t.remove) =>
        edit ? (
            <Button size="sm" kind="ghost" busy={busy === `remove:${id}`} disabled={off} onClick={() => act(`remove:${id}`, () => api.reviewSenseLessons('remove', [id]))}>
                {label}
            </Button>
        ) : undefined;
    const week = view.week;
    const corrections = Object.values(week.corrections).reduce((sum, n) => sum + n, 0);
    return (
        <SetPage id="sense">
            {problem && <Note tone="danger">{problem}</Note>}
            <Section title={t.learnTitle} group>
                <Row
                    title={t.learn}
                    sub={view.on ? t.learnAbout : `${t.learnAbout} ${t.learnOff}`}
                    end={<Toggle checked={view.on} label={t.learn} busy={busy === 'on'} disabled={off} onChange={(on) => act('on', () => api.setSenseLessons({ on }))} />}
                />
                <Row
                    title={t.apply}
                    sub={t.applyAbout}
                    end={<Toggle checked={view.apply} label={t.apply} busy={busy === 'apply'} disabled={off} onChange={(apply) => act('apply', () => api.setSenseLessons({ apply }))} />}
                />
            </Section>
            {!edit && <Note>{t.onlySee}</Note>}
            {waits > 0 && (
                <Section
                    title={t.waitingTitle(waits)}
                    aside={
                        edit && waits > 1 ? (
                            <span class="flex gap-6">
                                <Button size="sm" busy={busy === 'accept'} disabled={off} onClick={() => act('accept', () => api.reviewSenseLessons('accept'))}>
                                    {t.acceptAll}
                                </Button>
                                <Button size="sm" kind="ghost" busy={busy === 'reject'} disabled={off} onClick={() => act('reject', () => api.reviewSenseLessons('reject'))}>
                                    {t.rejectAll}
                                </Button>
                            </span>
                        ) : undefined
                    }
                >
                    <RowGroup>
                        {waiting.examples.map((example) => (
                            <Row key={example.id} top title={`«${example.said}»`} sub={exampleSub(example)} end={decide(example.id)} />
                        ))}
                        {waiting.moves.map((move) => (
                            <Row key={move.id} top title={moveTitle(move)} sub={t.moveWhy(move.wrong, move.missed, move.decisions)} end={decide(move.id)} />
                        ))}
                    </RowGroup>
                    <p class="k-sub">{t.waitingAbout}</p>
                </Section>
            )}
            <Section
                title={t.inUseTitle}
                aside={
                    edit && inUse > 0 ? (
                        <Button size="sm" kind="ghost" busy={busy === 'reset'} disabled={off} onClick={() => void reset()}>
                            {t.reset}
                        </Button>
                    ) : undefined
                }
            >
                {!view.on && inUse > 0 && <Note>{t.learnOff}</Note>}
                {inUse === 0 ? (
                    <Note>{t.noneInUse}</Note>
                ) : (
                    <RowGroup>
                        {applied.examples.map((example) => (
                            <Row key={example.id} top title={`«${example.said}»`} sub={exampleSub(example)} end={remove(example.id)} />
                        ))}
                        {applied.moves.map((move) => (
                            <Row
                                key={move.id}
                                top
                                title={moveTitle(move)}
                                sub={t.moveWhy(move.wrong, move.missed, move.decisions)}
                                end={remove(move.id, t.removeMove(number(move.then)))}
                            />
                        ))}
                    </RowGroup>
                )}
            </Section>
            <Section title={t.thresholdsTitle} group>
                {view.thresholds.map((threshold) => (
                    <Row
                        key={threshold.key}
                        title={thresholdName(threshold.key, t)}
                        sub={`${thresholdAbout(threshold.key, t)} ${t.bounds(number(threshold.min), number(threshold.max))}`}
                        value={t.value(number(view.on ? (threshold.tuned ?? threshold.code) : threshold.code), number(threshold.code), view.on && threshold.tuned !== null)}
                    />
                ))}
            </Section>
            <p class="k-sub">{t.thresholdsAbout}</p>
            <Section title={t.weekTitle} aside={t.weekAbout} group>
                <Row title={t.decisions} value={String(week.decisions)} />
                <Row
                    title={t.corrections}
                    sub={Object.entries(week.corrections)
                        .map(([why, n]) => `${t.whys[why] ?? why}: ${n}`)
                        .join(' · ') || undefined}
                    value={String(corrections)}
                />
                <Row
                    title={t.picks}
                    sub={Object.entries(week.picks)
                        .map(([by, n]) => `${t.by[by] ?? by}: ${n}`)
                        .join(' · ') || undefined}
                    value={String(Object.values(week.picks).reduce((sum, n) => sum + n, 0))}
                />
                <Row title={t.moved} value={String(week.moved)} />
                <Row title={t.receipts} value={String(week.receipts)} />
                <Row title={t.offers} sub={t.offersLine(week.offers.yes, week.offers.no, week.offers.expired)} value={String(week.offers.open)} />
                <Row title={t.window} sub={t.windowLine(week.window.taken, week.window.dropped, week.window.missed)} />
            </Section>
        </SetPage>
    );
}
