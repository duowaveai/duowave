// The head of «Задачи» (docs/plans/task-threads.md, section 10): its three pages as tabs, and the project they are
// looked at by. On a wide window it stands in the top bar, else over the page's list.

import { useState } from 'preact/hooks';

import { tr } from '../i18n';
import { OnTopBar, OnTopBarEnd } from '../kit/frame';
import { KDown, KFilter } from '../kit/icons';
import { usePanel } from '../shell/context';
import { ProjectTile } from '../shell/project-tile';
import { useWide } from '../shell/wide';
import { useThreads } from './chat';

export type TasksTab = '' | 'results' | 'timed';

/** From this width the top bar has room for the tabs beside the face in its middle. */
const IN_TOP_BAR = '(min-width: 1390px)';

/** The project chosen, for all three pages, till the panel is closed. */
let chosen: string | null = null;

/** The pages will open with this project chosen. */
export const showTasksOf = (project: string): void => void (chosen = project);

export function useTasksProject(): [string | null, (project: string | null) => void] {
    const [project, setProject] = useState(chosen);
    return [
        project,
        (next) => {
            chosen = next;
            setProject(next);
        },
    ];
}

export function TasksHead({ at, project, onProject }: { at: TasksTab; project: string | null; onProject: (project: string | null) => void }) {
    const t = tr.tasks;
    const panel = usePanel();
    const above = useWide(IN_TOP_BAR);
    const tab = (id: TasksTab, title: string) => (
        <button type="button" class="k-tk-tab" aria-current={id === at ? 'page' : undefined} onClick={() => panel.openItem('tasks', id, null)}>
            {title}
        </button>
    );
    const tabs = (
        <nav class="k-tk-tabs" aria-label={t.tabs}>
            {tab('', t.tabTasks)}
            {tab('results', t.tabResults)}
            {tab('timed', t.tabTimed)}
        </nav>
    );
    const filter = <ProjectFilter project={project} onProject={onProject} />;
    if (above)
        return (
            <>
                <OnTopBar>
                    <h1 class="k-hide">{t.tabTasks}</h1>
                    {tabs}
                </OnTopBar>
                <OnTopBarEnd>{filter}</OnTopBarEnd>
            </>
        );
    return (
        <div class="k-tk-head">
            {tabs}
            {filter}
        </div>
    );
}

/** «Все проекты»: the system's own list opens from it, by a finger and by keys alike. On a phone it is a sign. */
function ProjectFilter({ project, onProject }: { project: string | null; onProject: (project: string | null) => void }) {
    const { projects } = useThreads();
    const open = (projects ?? []).filter((one) => !one.archived);
    const now = projects?.find((one) => one.id === project);
    if (open.length === 0 && !now) return null;
    return (
        <label class={`k-tk-chip k-tk-pick${now ? ' is-on' : ''}`}>
            <KFilter size={16} class="k-tk-pick-sign" />
            {now && <ProjectTile id={now.id} title={now.title} size={16} />}
            <span class="k-tk-pick-words">{now?.title ?? tr.hub.tasksAllProjects}</span>
            <KDown size={14} />
            <select aria-label={tr.hub.tasksFilter} value={project ?? ''} onChange={(event) => onProject((event.currentTarget as HTMLSelectElement).value || null)}>
                <option value="">{tr.hub.tasksAllProjects}</option>
                {open.map((one) => (
                    <option key={one.id} value={one.id}>
                        {one.title}
                    </option>
                ))}
            </select>
        </label>
    );
}
