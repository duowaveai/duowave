// Desks of projects (docs/plans/widgets-apps.md, stage 2): the switch «Мой стол · <проект> · …» over the desk, and a
// project's top line: its name and how many of its works wait for a yes. «Сделать своё», to the desk's chat, stands at
// the same place on every desk (screens/apps.tsx). A project's desk (`#/apps/desk/<thread>`) is one for everyone who sees the project; the helper's panel and a window
// through the pass have no switch.

import { useState } from 'preact/hooks';

import { api, type ThreadView, type ThreadsView } from '../api';
import { projectNow, useTalkVersion } from '../chat/state';
import { tr } from '../i18n';
import { Segments } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { useDeskContext } from '../shell/widgets';
import { PopMenu } from '../ui/widget';
import { VIA } from '../via';
import { mayAnswer } from './desk-system';
import { switchProjects } from './desk-switch-model';

const MINE = 'mine';

/**
 * The chats last read, for the next desk: each desk is its own screen, and the switch over it would vanish until its
 * read came back (the hand check of 11.12: everything jumped for a second at a tap on a desk).
 */
let lastThreads: ThreadsView | null = null;

/** The person's chats (`GET /api/v1/talk/threads`), read again on the chat's changes; `on` false reads nothing. */
export function useDeskThreads(on: boolean): ThreadsView | null {
    const version = useTalkVersion();
    const [threads, setThreads] = useState<ThreadsView | null>(lastThreads);
    usePoll({
        on,
        version,
        settle: 600,
        read: (signal) =>
            api
                .talkThreads(signal)
                .then((next) => {
                    if (signal.aborted) return;
                    lastThreads = next;
                    setThreads(next);
                })
                .catch(() => undefined),
    });
    return threads;
}

/**
 * «Мой стол», the current project (the desk's own, else the one last open in «Проекты»), up to three more live
 * projects, newest first, and «⋯» with the rest. Not shown without a live project.
 */
export function DeskSwitch({ project, projects }: { project: string | null; projects: ThreadView[] | null }) {
    const panel = usePanel();
    const t = tr.desk;
    if (panel.role.role === 'helper' || VIA || !projects) return null;
    if (!project && !projects.some((thread) => !thread.archived)) return null;
    const { shown, rest } = switchProjects(project, projectNow(), projects);
    const go = (id: string) => (id === MINE ? panel.go('apps', 'desk') : panel.go('apps', 'desk', id));
    return (
        <div class="desk-switch">
            <Segments<string>
                role="group"
                size="sm"
                label={t.desks}
                value={project ?? MINE}
                onChange={go}
                items={[{ id: MINE, label: t.myDesk }, ...shown.map((thread) => ({ id: thread.id, label: thread.title, hint: thread.title }))]}
            />
            {rest.length > 0 && <PopMenu label={t.moreDesks} items={rest.map((thread) => ({ label: thread.title, act: () => go(thread.id) }))} />}
        </div>
    );
}

/**
 * A project's top line: its name and the works waiting for a yes (yours and others'). «Сделать своё» is the desk's own,
 * at the same place on every desk (screens/apps.tsx, `make`).
 */
export function ProjectTopLine() {
    const desk = useDeskContext();
    const t = tr.desk;
    const asking = (desk?.works ?? []).filter((work) => work.group === 'asking');
    const yours = asking.filter(mayAnswer).length;
    const others = asking.length - yours;
    return (
        <div class="desk-top-line">
            <h2 class="desk-top-title">{desk?.thread?.title ?? ''}</h2>
            {yours > 0 && <span class="desk-top-count is-yours">{t.waitingYours(yours)}</span>}
            {others > 0 && <span class="desk-top-count">{t.waitingOthers(others)}</span>}
        </div>
    );
}
