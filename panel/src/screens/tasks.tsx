// «Задачи» (docs/plans/simpler-hub.md, decision 4): every agent's work in one section — what waits for you, what is
// going, what is done — answered from its row (screens/now.tsx `NowList`), with a filter by project, «Поручить задачу»
// and the recent works under them. A task, a work begun outside any project, opens here as its page (`#/tasks/w-<work>`,
// screens/projects.tsx `TaskTalk`); any other work as its full page (`#/tasks/<work>`, screens/work.tsx). The old
// `#/projects/w-…` and `#/works/<id>` lead here (shell/links.ts).

import { useState } from 'preact/hooks';

import { can } from '../api';
import { tr } from '../i18n';
import { KChat, KFolder, KPlus } from '../kit/icons';
import { Button, Note, Row, RowGroup, Tile } from '../kit/parts';
import { Sheet } from '../ui/sheet';
import { usePanel } from '../shell/context';
import { NowList } from './now';
import { useBoard } from './project-card';
import { TaskTalk } from './projects';
import { WorkPage } from './work';
import { WorkFoldersPage } from './work-folders';
import { RecentWorks, StartWork } from './works';
import '../kit/areas/chat.css';
import '../kit/areas/projects.css';
import '../kit/areas/face.css';
import '../kit/areas/tasks.css';

export function TasksPlace() {
    const panel = usePanel();
    const board = useBoard();
    const asked = panel.link.section === 'tasks' ? panel.link.tab || null : null;
    if (!can('settings.edit')) return <Note>{tr.router.adminOnly}</Note>;
    if (asked === 'folders') return <WorkFoldersPage />;
    if (asked) {
        // A board's task (`w-<work>`) is a page with its chat; a work the board does not list opens its full page.
        const row = asked.startsWith('w-') ? board.rows?.find((entry) => entry.id === asked) : undefined;
        if (row) return <TaskTalk key={row.id} row={row} onChanged={board.reread} />;
        if (asked.startsWith('w-') && !board.rows && !board.problem) return <p class="k-chat-quiet k-sub">{tr.chat.loading}</p>;
        const work = asked.startsWith('w-') ? asked.slice(2) : asked;
        return <WorkPage key={work} id={work} />;
    }
    return <TasksList />;
}

/**
 * The list as in the sketch (owner 18.12): the project to show and «Поручить задачу» on one line, then «Ждёт вас»,
 * «Идёт» and «Готово» as framed groups, then the works of earlier days.
 */
function TasksList() {
    const h = tr.hub;
    const panel = usePanel();
    const board = useBoard();
    const [project, setProject] = useState<string | null>(null);
    const [giving, setGiving] = useState(false);
    const projects = (board.rows ?? []).filter((row) => row.kind === 'project' && !row.archived);
    return (
        <div class="k-tasks">
            <h1 class="k-h1 k-phone-title">{h.tasks}</h1>
            <div class="k-tasks-head">
                {projects.length > 0 ? (
                    <label class="k-tasks-pick">
                        <KFolder size={16} />
                        <select aria-label={h.tasksFilter} value={project ?? ''} onChange={(event) => setProject((event.currentTarget as HTMLSelectElement).value || null)}>
                            <option value="">{h.tasksAllProjects}</option>
                            {projects.map((row) => (
                                <option key={row.id} value={row.id}>
                                    {row.title}
                                </option>
                            ))}
                        </select>
                    </label>
                ) : (
                    <span />
                )}
                <Button kind="dark" size="sm" icon={<KPlus size={16} />} onClick={() => setGiving(true)}>
                    {h.giveTask}
                </Button>
            </div>
            <NowList project={project} framed />
            {project === null && <RecentWorks quiet />}
            {giving && (
                <Sheet title={h.giveTask} onClose={() => setGiving(false)}>
                    <RowGroup>
                        <Row
                            icon={
                                <Tile>
                                    <KChat size={18} />
                                </Tile>
                            }
                            title={h.tasksInChat}
                            sub={h.tasksInChatSub}
                            onClick={() => {
                                setGiving(false);
                                panel.go('chat', '');
                            }}
                        />
                    </RowGroup>
                    <StartWork />
                </Sheet>
            )}
        </div>
    );
}
