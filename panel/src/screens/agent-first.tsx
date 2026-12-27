/**
 * «Сам или агенту» (docs/plans/agent-first.md, stage 4) in the hidden developer options: the numbers of
 * «Чутьё»'s answers for 30 days and the small model's check (decision 14) with «Проверить». Then the small model on
 * phrases said while works act (`aim`, docs/plans/continuous-talk-b.md, Б5): off, in shadow, on after its own check;
 * the words say what it costs and where the phrases go. Last, each model's own numbers by question
 * (docs/plans/sense-decision-models.md, stage 0): a model that is down is told from one that is unsure.
 *
 * A decision model in the small model's place (stage А of the same plan) has no switch: its three kinds of question
 * go on by their own checks, shown here with the bar and the wait each check gave. Beside it, up to three more
 * decision models are asked the same questions and only written down, to be compared in the table by model.
 *
 * Each kind is asked two ways (stage Б): alone, and in one reading with the phrase's other questions. Each way has a
 * check of its own, and the table by model keeps a reading's numbers apart from the same model's asked alone.
 */

import { useEffect, useState } from 'preact/hooks';
import { api, can, problemOf, type AgentFirstCheck, type AgentFirstView, type BrainPick, type DeciderKind, type DeciderWay, type ProviderView, type SenseAimMode } from '../api';
import { formatNumber, tr } from '../i18n';
import { Button, Note, Row, Section, Select } from '../kit/parts';

export function AgentFirstOptions() {
    const t = tr.places;
    const seen = can('journal.view');
    const editable = can('settings.edit');
    const [view, setView] = useState<AgentFirstView | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [providers, setProviders] = useState<ProviderView[]>([]);
    // Each try of the aim switch draws it anew, so a refused «Вкл» shows the mode that stands.
    const [aimTries, setAimTries] = useState(0);
    useEffect(() => {
        if (!seen) return;
        const abort = new AbortController();
        api.agentFirst(abort.signal)
            .then((next) => !abort.signal.aborted && setView(next))
            .catch((error) => !abort.signal.aborted && setProblem(problemOf(error)));
        if (editable)
            api.brain()
                .then((brain) => !abort.signal.aborted && setProviders(brain.providers))
                .catch(() => undefined);
        return () => abort.abort();
    }, []);
    if (!seen) return null;
    const change = (work: () => Promise<AgentFirstView>) => {
        setBusy(true);
        setProblem(null);
        work()
            .then(setView)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    const word = (key: string) => t.firstWords[key] ?? key;
    const counts = (title: string, of: Record<string, number>) => {
        const entries = Object.entries(of);
        if (entries.length === 0) return null;
        return (
            <>
                <p class="k-sub">{title}</p>
                <div class="k-group">
                    {entries.map(([key, count]) => (
                        <Row key={key} title={word(key)} value={String(count)} />
                    ))}
                </div>
            </>
        );
    };
    const small = view?.small;
    // The small model's choices: each model of each provider, the local ones first; the one picked stays even when
    // its provider no longer lists it.
    const choices = [...providers]
        .sort((a, b) => Number(b.local) - Number(a.local))
        .flatMap((provider) => provider.models.map((model) => ({ value: `${provider.id}\n${model}`, title: `${provider.title}: ${model}` })));
    const picked = small ? `${small.provider}\n${small.model}` : '';
    const providerTitle = (id: string) => providers.find((provider) => provider.id === id)?.title ?? id;
    if (small && !choices.some((choice) => choice.value === picked)) choices.unshift({ value: picked, title: `${providerTitle(small.provider)}: ${small.model}` });
    const pick = (value: string) => {
        const [provider, model] = value.split('\n');
        change(() => api.setAgentFirstSmall(provider && model ? { provider, model } : null));
    };
    const checked = (check: AgentFirstCheck | null | undefined) =>
        !check ? t.firstUnchecked : check.passed ? t.firstPassed(check.right, check.total) : t.firstFailed(check.right, check.total);
    const aim = (mode: SenseAimMode) => {
        setAimTries((tries) => tries + 1);
        change(() => api.setAgentFirstAim(mode));
    };
    // A decision model: its kinds as the gateway reads them now, and the models asked beside it.
    const decider = small?.decides ? view?.decider : undefined;
    const wayLine = (way: DeciderWay) => {
        const state = way.mode === 'on' ? t.firstDeciderOn : t.firstDeciderShadow;
        if (!way.check) return decider?.checking ? t.firstDeciderChecking : t.firstDeciderLine(state, t.firstUnchecked);
        const numbers = t.firstDeciderLine(state, checked(way.check));
        const { bar, msMedian } = way.check;
        if (bar === undefined || msMedian === undefined || way.waitMs === null) return numbers;
        return (
            <>
                {numbers}
                <br />
                {t.firstDeciderBar(formatNumber(bar, { minimumFractionDigits: 2, maximumFractionDigits: 2 }), msMedian, way.waitMs)}
            </>
        );
    };
    // Asked alone and in one reading, each with its own check. A gateway before the readings tells of one way only.
    const kindLine = (kind: DeciderKind) => {
        if (!kind.alone || !kind.reading) return wayLine(kind);
        return (
            <>
                {t.firstDeciderAlone} {wayLine(kind.alone)}
                <br />
                {t.firstDeciderReading} {wayLine(kind.reading)}
            </>
        );
    };
    // A model's name in the table: one asked in a reading is the same model, counted apart.
    const modelName = (name: string) => (name.endsWith('+reading') ? t.firstModelReading(name.slice(0, -'+reading'.length)) : name);
    const candidates = view?.candidates ?? [];
    const same = (a: BrainPick, b: BrainPick) => a.provider === b.provider && a.model === b.model;
    // What can still be added: the decision models of the connected accounts, without the one in use and the ones
    // already asked beside it.
    const addable = providers.flatMap((provider) =>
        (provider.decisionModels ?? [])
            .map((model) => ({ provider: provider.id, model }))
            .filter((pick) => !candidates.some((one) => same(one, pick)) && !(small && same(small, pick))),
    );
    // Nothing to add: the accounts have no decision models, or every one of them is already in use here.
    const nothingToAdd = providers.some((provider) => (provider.decisionModels ?? []).length > 0) ? t.firstCandidatesTaken : t.firstCandidatesEmpty;
    const setCandidates = (models: BrainPick[]) => change(() => api.setSenseCandidates(models));
    const check = small?.check;
    const checkLine = !check
        ? t.firstUnchecked
        : check.passed
          ? t.firstPassed(check.right, check.total)
          : check.agentWrong > 0 && check.agentWrong * 2 >= check.total - check.right
            ? t.firstFailedAgent
            : t.firstFailed(check.right, check.total);
    return (
        <Section title={t.firstTitle}>
            <p class="k-sub">{t.firstAbout}</p>
            {problem && <Note tone="danger">{problem}</Note>}
            {!view && !problem && <p class="k-sub">{tr.common.loading}</p>}
            {view && (
                <>
                    <div class="k-group">
                        <Row title={t.firstAsked(view.numbers.asked)} />
                        {editable && (
                            <Row
                                title={t.firstSmallPick}
                                sub={t.firstSmallPickAbout}
                                end={
                                    <Select value={picked} disabled={busy} aria-label={t.firstSmallPick} onChange={(e) => pick((e.target as HTMLSelectElement).value)}>
                                        <option value="">{t.firstSmallOff}</option>
                                        {choices.map((choice) => (
                                            <option key={choice.value} value={choice.value}>
                                                {choice.title}
                                            </option>
                                        ))}
                                    </Select>
                                }
                            />
                        )}
                        <Row
                            title={small ? t.firstSmall(small.model) : t.firstSmallNone}
                            sub={small ? checkLine : undefined}
                            end={
                                small && editable ? (
                                    <Button busy={busy} disabled={busy} onClick={() => change(() => api.checkAgentFirst())}>
                                        {t.firstCheck}
                                    </Button>
                                ) : undefined
                            }
                        />
                    </div>
                    {small && decider && (
                        <>
                            <p class="k-sub">{t.firstDeciderAbout}</p>
                            <div class="k-group">
                                {decider.kinds.map((kind) => (
                                    <Row key={kind.kind} title={tr.brain.deciderKinds[kind.kind] ?? kind.kind} sub={kindLine(kind)} />
                                ))}
                            </div>
                        </>
                    )}
                    {small && !small.decides && (
                        <>
                            <p class="k-sub">{t.firstAimAbout}</p>
                            <div class="k-group">
                                <Row
                                    title={t.firstAim}
                                    sub={checked(small.aim.check)}
                                    end={
                                        editable ? (
                                            <Select
                                                key={`aim-${aimTries}`}
                                                value={small.aim.mode}
                                                disabled={busy}
                                                aria-label={t.firstAim}
                                                onChange={(e) => aim((e.target as HTMLSelectElement).value as SenseAimMode)}
                                            >
                                                <option value="off">{t.firstAimOff}</option>
                                                <option value="shadow">{t.firstAimShadow}</option>
                                                <option value="on">{t.firstAimOn}</option>
                                            </Select>
                                        ) : undefined
                                    }
                                />
                            </div>
                        </>
                    )}
                    {(candidates.length > 0 || (editable && view.candidates !== undefined)) && (
                        <>
                            <p class="k-sub">{t.firstCandidates}</p>
                            <p class="k-small">{t.firstCandidatesAbout}</p>
                            <div class="k-group">
                                {candidates.map((pick) => (
                                    <Row
                                        key={`${pick.provider}:${pick.model}`}
                                        title={pick.model}
                                        sub={providerTitle(pick.provider)}
                                        end={
                                            editable ? (
                                                <Button size="sm" disabled={busy} onClick={() => setCandidates(candidates.filter((one) => !same(one, pick)))}>
                                                    {t.firstCandidateRemove}
                                                </Button>
                                            ) : undefined
                                        }
                                    />
                                ))}
                                {editable && candidates.length < 3 && (
                                    <Row
                                        title={t.firstCandidateAdd}
                                        sub={addable.length === 0 ? nothingToAdd : undefined}
                                        end={
                                            addable.length > 0 ? (
                                                <Select
                                                    key={`candidate-${candidates.length}`}
                                                    value=""
                                                    disabled={busy}
                                                    aria-label={t.firstCandidateAdd}
                                                    onChange={(e) => {
                                                        const [provider, model] = (e.target as HTMLSelectElement).value.split('\n');
                                                        if (provider && model) setCandidates([...candidates, { provider, model }]);
                                                    }}
                                                >
                                                    <option value="">{t.firstCandidateNone}</option>
                                                    {addable.map((pick) => (
                                                        <option key={`${pick.provider}:${pick.model}`} value={`${pick.provider}\n${pick.model}`}>
                                                            {`${providerTitle(pick.provider)}: ${pick.model}`}
                                                        </option>
                                                    ))}
                                                </Select>
                                            ) : undefined
                                        }
                                    />
                                )}
                            </div>
                        </>
                    )}
                    {counts(t.firstPicks, view.numbers.picks)}
                    {counts(t.firstActed, view.numbers.acted)}
                    {counts(t.firstOutcomes, view.numbers.outcomes)}
                    {Object.keys(view.numbers.ms).length > 0 && (
                        <>
                            <p class="k-sub">{t.firstTimes}</p>
                            <div class="k-group">
                                {Object.entries(view.numbers.ms).map(([by, ms]) => (
                                    <Row key={by} title={word(by)} value={t.firstMs(ms)} />
                                ))}
                            </div>
                        </>
                    )}
                    {view.models && view.models.length > 0 && (
                        <>
                            <p class="k-sub">{t.firstModels}</p>
                            <div class="k-group">
                                {view.models.map((model) => {
                                    const question = t.firstQuestions[model.question] ?? model.question;
                                    return (
                                        <Row
                                            key={`${model.question}:${model.shadow}:${model.by}:${model.model}`}
                                            title={(model.shadow ? t.firstModelShadow : t.firstModelOn)(modelName(model.model), question)}
                                            sub={
                                                <>
                                                    {t.firstModelCounts(model.asked, model.answered, model.unsure)}
                                                    <br />
                                                    {t.firstModelTrouble(model.failed, model.unread, model.late)}
                                                    {(model.compared ?? 0) > 0 && (
                                                        <>
                                                            <br />
                                                            {t.firstModelAgreed(model.agreed ?? 0, model.compared ?? 0)}
                                                        </>
                                                    )}
                                                    {(model.corrected ?? 0) > 0 && (
                                                        <>
                                                            <br />
                                                            {t.firstModelCorrected(model.corrected ?? 0)}
                                                        </>
                                                    )}
                                                </>
                                            }
                                            value={model.medianMs === null ? undefined : t.firstMs(model.medianMs)}
                                        />
                                    );
                                })}
                            </div>
                        </>
                    )}
                </>
            )}
        </Section>
    );
}
