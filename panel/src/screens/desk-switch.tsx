// Desks of projects (docs/plans/widgets-apps.md, stage 2): the switch «Мой стол · <проект> · …» over the desk, and a
// project's top line: its name, how many of its works wait for a yes, and «Сделать своё», which opens its chat. A
// project's desk (`#/apps/desk/<thread>`) is one for everyone who sees the project; the helper's panel and a window
// through the pass have no switch.

import { useState } from 'preact/hooks';

import { api, type ThreadView, type ThreadsView } from '../api';
import { projectNow, useTalkVersion } from '../chat/state';
import { tr } from '../i18n';
import { KPlus } from '../kit/icons';
import { Button, Segments } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { useDeskContext } from '../shell/widgets';
import { PopMenu } from '../ui/widget';
import { VIA } from '../via';
import { mayAnswer } from './desk-system';
import { switchProjects } from './desk-switch-model';

const MINE = 'mine';

/** The person's chats (`GET /api/v1/talk/threads`), read again on the chat's changes; `on` false reads nothing. */
export function useDeskThreads(on: boolean): ThreadsView | null {
    const version = useTalkVersion();
    const [threads, setThreads] = useState<ThreadsView | null>(null);
    usePoll({
        on,
        version,
        settle: 600,
        read: (signal) =>
            api
                .talkThreads(signal)
                .then((next) => !signal.aborted && setThreads(next))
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

/** A project's top line: its name, the works waiting for a yes (yours and others'), «Сделать своё» to its chat. */
export function ProjectTopLine({ id }: { id: string }) {
    const panel = usePanel();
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
            <Button class="desk-top-make" kind="dark" size="sm" icon={<KPlus size={14} />} onClick={() => panel.go('projects', id)}>
                {tr.apps.makeOwn}
            </Button>
        </div>
    );
}
