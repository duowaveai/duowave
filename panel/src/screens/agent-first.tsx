/**
 * «Сам или агенту» (docs/plans/agent-first.md, stage 4) in the hidden developer options: the numbers of
 * «Чутьё»'s answers for 30 days and the small model's check (decision 14) with «Проверить».
 */

import { useEffect, useState } from 'preact/hooks';
import { api, can, problemOf, type AgentFirstView, type ProviderView } from '../api';
import { tr } from '../i18n';
import { Button, Note, Row, Section, Select } from '../kit/parts';

export function AgentFirstOptions() {
    const t = tr.places;
    const seen = can('journal.view');
    const editable = can('settings.edit');
    const [view, setView] = useState<AgentFirstView | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [providers, setProviders] = useState<ProviderView[]>([]);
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
    if (small && !choices.some((choice) => choice.value === picked)) choices.unshift({ value: picked, title: `${small.provider}: ${small.model}` });
    const pick = (value: string) => {
        const [provider, model] = value.split('\n');
        change(() => api.setAgentFirstSmall(provider && model ? { provider, model } : null));
    };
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
                </>
            )}
        </Section>
    );
}
