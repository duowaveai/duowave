// «Результаты» (docs/plans/task-threads.md, section 10): everything the tasks made and what was kept from the chat, by
// day, each drawn as it is; the sorts are the kinds. A press opens the thing (screens/result-place.tsx).

import { useState } from 'preact/hooks';

import { api, type ResultSort, type ResultView } from '../api';
import { useOpenResult } from '../chat/open';
import { useTalkVersion } from '../chat/state';
import { tr } from '../i18n';
import { Button, Note } from '../kit/parts';
import { usePages } from '../pages';
import { SORTS } from '../results/kinds';
import { ResultCard } from '../results/parts';
import { dayTitle } from '../time';
import { TasksHead, useTasksProject } from './tasks-head';

const PAGE = 48;

/** The sort chosen, till the panel is closed: a result opened and left leads back to the same page. */
let chosen: ResultSort | null = null;

export function ResultsPage() {
    const t = tr.results;
    const version = useTalkVersion();
    const [project, setProject] = useTasksProject();
    const [sort, setSort] = useState(chosen);
    const openResult = useOpenResult(t.backAll);
    const { items, more, problem, reread } = usePages<ResultView>({
        of: `${project ?? ''}/${sort ?? ''}`,
        page: PAGE,
        version,
        read: (asked, signal) => api.results({ project, sort: sort ?? undefined, ...asked }, signal).then((page) => ({ items: page.results, next: page.next })),
    });
    const pick = (next: ResultSort | null) => {
        chosen = next;
        setSort(next);
    };
    const days: Array<{ title: string; results: ResultView[] }> = [];
    for (const result of items ?? []) {
        const title = dayTitle(result.at);
        const last = days[days.length - 1];
        if (last?.title === title) last.results.push(result);
        else days.push({ title, results: [result] });
    }
    return (
        <div class="k-rs-place">
            <TasksHead at="results" project={project} onProject={setProject} />
            <div class="k-kd">
                <div class="k-kd-in">
                    <div class="k-kd-sorts" role="group" aria-label={t.sortsLabel}>
                        <button type="button" class="k-tk-tab" aria-pressed={sort === null} onClick={() => pick(null)}>
                            {t.sorts.all}
                        </button>
                        {SORTS.map(({ id, icon: Icon }) => (
                            <button key={id} type="button" class="k-tk-tab" aria-pressed={sort === id} onClick={() => pick(id)}>
                                <Icon size={15} />
                                {t.sorts[id]}
                            </button>
                        ))}
                    </div>
                    {problem && (
                        <Note tone="warn">
                            {problem} <Button size="sm" onClick={reread}>{tr.chat.retry}</Button>
                        </Note>
                    )}
                    {days.map((day) => (
                        <section key={day.title} aria-label={day.title}>
                            <h2 class="k-tk-h">{day.title}</h2>
                            <div class="k-kd-grid">
                                {day.results.map((result) => (
                                    <ResultCard key={result.id} result={result} open={openResult} />
                                ))}
                            </div>
                        </section>
                    ))}
                    {items?.length === 0 && <p class="k-kd-none">{sort ? t.noneOfSort : t.none}</p>}
                    {more && (
                        <Button size="sm" class="k-tk-later" onClick={more}>
                            {t.earlier}
                        </Button>
                    )}
                </div>
            </div>
        </div>
    );
}
