// «План и результаты» of a project (docs/plans/task-threads.md, section 10; simpler-hub.md, decision 5): its plan, its
// tasks as the same rows as in «Задачи», and what they made, each drawn as it is. A task opens at this place's side, a
// result takes the room, and «Все» leads to the page with this project chosen.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { api, type BoardCard, type ResultView, type TaskRow } from '../api';
import { useOpenResult, useOpenTask } from '../chat/open';
import { useTalkVersion } from '../chat/state';
import { isOver } from '../chat/task';
import { useOpenFolder } from '../folders/open';
import { tr } from '../i18n';
import { KChevron, KFolder, KList } from '../kit/icons';
import { usePoll } from '../poll';
import { ResultCard } from '../results/parts';
import { usePanel } from '../shell/context';
import { useSlowTick } from '../shell/spans';
import { TaskLine } from './task-row';
import { showTasksOf } from './tasks-head';
import { gatewayNow } from './works';

const TASKS = 5;
const THINGS = 6;
const GOING_MS = 4_000;

export function ProjectSide({ id, title, card, onPlan }: { id: string; title: string; card: BoardCard; onPlan?: () => void }) {
    const t = tr.projects;
    const panel = usePanel();
    const version = useTalkVersion();
    const now = gatewayNow(panel.feed.skew, useSlowTick(true));
    const openTask = useOpenTask();
    const openResult = useOpenResult(title);
    const openFolder = useOpenFolder(title);
    const [tasks, setTasks] = useState<{ rows: TaskRow[]; more: boolean } | null>(null);
    const [things, setThings] = useState<{ rows: ResultView[]; more: boolean } | null>(null);
    usePoll({
        version,
        deps: [id],
        every: tasks?.rows.some((row) => !isOver(row)) ? GOING_MS : 0,
        settle: 400,
        read: (signal) =>
            Promise.all([
                api.talkTasks({ project: id, limit: TASKS }, signal).then((page) => !signal.aborted && setTasks({ rows: page.tasks, more: page.next !== undefined })),
                api.results({ project: id, limit: THINGS }, signal).then((page) => !signal.aborted && setThings({ rows: page.results, more: page.next !== undefined })),
            ]),
    });
    const all = (tab: '' | 'results') => {
        showTasksOf(id);
        panel.openItem('tasks', tab, null);
    };
    const nothing = !card.plan && tasks?.rows.length === 0 && things?.rows.length === 0;
    return (
        <>
            {card.plan && onPlan && <SideButton icon={<KList size={18} />} words={tr.hub.planOpen} onClick={onPlan} />}
            {!!tasks?.rows.length && (
                <Part title={tr.tasks.tabTasks} all={tasks.more ? () => all('') : undefined}>
                    <ul class="k-tk-ul">
                        {tasks.rows.map((row) => (
                            <TaskLine key={row.id} row={row} now={now} plain project={false} onOpen={() => openTask(row.id)} />
                        ))}
                    </ul>
                </Part>
            )}
            {!!things?.rows.length && (
                <Part title={t.results} all={things.more ? () => all('results') : undefined}>
                    <div class="k-rs-grid">
                        {things.rows.map((result) => (
                            <ResultCard key={result.id} result={result} open={openResult} />
                        ))}
                    </div>
                </Part>
            )}
            {nothing && <p class="k-sub">{t.resultsEmpty}</p>}
            {card.files && <SideButton icon={<KFolder size={18} />} words={t.openOutput(card.files.count)} onClick={() => openFolder(card.files!.address)} />}
        </>
    );
}

function Part({ title, all, children }: { title: string; all?: () => void; children: ComponentChildren }) {
    return (
        <section aria-label={title}>
            <h3 class="k-tk-h k-board-part">
                {title}
                {all && (
                    <button type="button" class="k-tk-go is-seen" aria-label={tr.tasks.allOf(title)} onClick={all}>
                        {tr.tasks.all}
                    </button>
                )}
            </h3>
            {children}
        </section>
    );
}

const SideButton = ({ icon, words, onClick }: { icon: ComponentChildren; words: string; onClick: () => void }) => (
    <button type="button" class="k-board-folder" onClick={onClick}>
        {icon}
        <span>{words}</span>
        <KChevron size={16} />
    </button>
);
