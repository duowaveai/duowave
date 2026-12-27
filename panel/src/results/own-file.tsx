// A changed file of the person's own folder (docs/plans/file-marks.md, section 10): the agent changed a copy, and the
// folder has the file as it was until the person says where the new one goes. Under an answer and over an opened result:
// what changed, «Заменить в папке» and «Положить рядом», then «Вернуть прежний».

import { useEffect, useState } from 'preact/hooks';

import { ApiError, api, problemOf, type ResultOpened, type ResultView } from '../api';
import { noteTalkChange } from '../chat/state';
import { tr } from '../i18n';
import { KCheck, KChevron } from '../kit/icons';
import { Button } from '../kit/parts';

/** What was pressed while this page lives: the words stay where the buttons stood. */
type Pressed = { how: 'put'; ids: string[] } | { how: 'beside'; name: string } | { how: 'back' };
const pressed = new Map<string, Pressed>();
const keyOf = (result: ResultView): string => `${result.id}/${result.version}`;

/** The folder has not this version yet, or has just got it. */
export const standsAside = (result: ResultView): boolean => result.version === result.newest && (!!result.waits || pressed.has(keyOf(result)));

/** Under an answer: its files that wait, all by one press. */
export function OwnFiles({ results }: { results: ResultView[] }) {
    const waiting = results.filter(standsAside);
    const [first] = waiting;
    const [view, setView] = useState<ResultOpened | null>(null);
    const key = first && keyOf(first);
    useEffect(() => {
        if (!first) return;
        const stop = new AbortController();
        api.result(first.id, first.version, stop.signal)
            .then((found) => !stop.signal.aborted && setView(found))
            .catch(() => undefined);
        return () => stop.abort();
    }, [key, first?.waits]);
    if (!first || !view || view.result.id !== first.id) return null;
    // One file of the answer is asked about alone, whatever else of its task waits.
    return <OwnFile view={view} all={waiting.length > 1} />;
}

/** `all`: the others of its task that wait go in the same press. */
export function OwnFile({ view, all }: { view: ResultOpened; all: boolean }) {
    const t = tr.results.own;
    const { result, waits, can } = view;
    const key = keyOf(result);
    const [, redraw] = useState(0);
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<{ text: string; changed: boolean } | null>(null);
    const others = all ? (waits?.with ?? []).map((other) => other.id) : [];
    const count = others.length + 1;
    const run = (id: string, what: () => Promise<Pressed>) => {
        if (busy) return;
        setBusy(id);
        setProblem(null);
        what()
            .then((done) => {
                pressed.set(key, done);
                noteTalkChange('talk.changed');
            })
            .catch((error: unknown) => setProblem({ text: problemOf(error), changed: error instanceof ApiError && error.status === 409 }))
            .finally(() => {
                setBusy(null);
                redraw((n) => n + 1);
            });
    };
    const put = (anyway: boolean) => run('put', () => api.resultPut(result.id, result.version, others, anyway).then(() => ({ how: 'put', ids: [result.id, ...others] })));
    const beside = () => run('beside', () => api.resultBeside(result.id, result.version, others).then((done) => ({ how: 'beside', name: done.put?.name ?? result.title })));
    const back = (ids: string[]) =>
        run('back', async () => {
            for (const id of ids) await api.resultUnput(id);
            return { how: 'back' };
        });
    const words = problem && (
        <p class="k-rs-own-no" role="alert">
            {problem.text}
        </p>
    );
    const did = pressed.get(key);
    if (did && did.how !== 'back')
        return (
            <div class="k-rs-own" role="status">
                <p class="k-rs-own-did">
                    <KCheck size={16} />
                    <span>{did.how === 'put' ? t.didPut(did.ids.length) : t.didBeside(did.name)}</span>
                    {did.how === 'put' && (
                        <button type="button" class="k-tk-go" disabled={!!busy} onClick={() => back(did.ids)}>
                            {t.back(did.ids.length)}
                        </button>
                    )}
                </p>
                {words}
            </div>
        );
    if (!waits) return null;
    const goes = (id: string, label: string, act: () => void, first: boolean) => (
        <Button size="sm" kind={first ? 'dark' : 'plain'} busy={busy === id} disabled={!!busy && busy !== id} onClick={act}>
            {label}
        </Button>
    );
    // The person changed the file there meanwhile: beside it is the safe way, so it comes first.
    const changed = !!problem?.changed;
    const putIt = can.put && goes('put', changed ? t.anyway : count > 1 ? t.putAll(count) : t.put, () => put(changed), !changed);
    const besideIt = can.beside && goes('beside', count > 1 ? t.besideAll : t.beside, beside, changed || !can.put);
    return (
        <div class="k-rs-own">
            <p class="k-rs-own-where">{did ? t.didBack(count) : t.waits(waits.folder, count)}</p>
            {count === 1 && !!waits.rows?.length && (
                <ul class="k-rs-own-rows" aria-label={t.changed}>
                    {waits.rows.map((row, at) => (
                        <li key={at}>
                            {row.was && <s>{row.was}</s>}
                            {row.was && row.now && <KChevron size={14} />}
                            {row.now && <b>{row.now}</b>}
                        </li>
                    ))}
                    {!!waits.more && <li class="is-more">{t.more(waits.more)}</li>}
                </ul>
            )}
            {words}
            {(putIt || besideIt) && (
                <div class="k-rs-own-acts">
                    {changed ? besideIt : putIt}
                    {changed ? putIt : besideIt}
                </div>
            )}
            {waits.why && <p class="k-rs-own-no">{waits.why}</p>}
        </div>
    );
}
