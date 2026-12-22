// Desks of projects (docs/plans/widgets-apps.md, stage 2; docs/plans/simpler-hub.md, decision 11): the title «Мой стол ▾»
// in the top bar picks the desk. A project's desk (`#/desk/<thread>`) is one for everyone who sees the project; the
// helper's panel and a window through the pass have no title to pick.

import { useState } from 'preact/hooks';

import { api, type ThreadView, type ThreadsView } from '../api';
import { projectNow, useTalkVersion } from '../chat/state';
import { tr } from '../i18n';
import { OnTopBar } from '../kit/frame';
import { KDown } from '../kit/icons';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { MoreMenu } from '../ui/sheet';
import { VIA } from '../via';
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
 * The desk's title in the top bar (docs/plans/simpler-hub.md, decision 11): «Мой стол ▾» or the project's name, and
 * the menu picks the desk: «Мой стол», then the live projects, newest first (`switchProjects`), the shown one ticked.
 * On a project's desk the line under the name says how many of its works wait for a yes. Without a live project the
 * title stays the place's own «Стол». The helper's panel and a window through the pass have none.
 */
export function DeskTitle({ project, projects, waiting }: { project: string | null; projects: ThreadView[] | null; waiting?: { yours: number; others: number } }) {
    const panel = usePanel();
    const t = tr.desk;
    if (panel.role.role === 'helper' || VIA || !projects) return null;
    if (!project && !projects.some((thread) => !thread.archived)) return null;
    const { shown, rest } = switchProjects(project, projectNow(), projects);
    const go = (id: string) => (id === MINE ? panel.go('desk', '') : panel.go('desk', id));
    const title = project ? (projects.find((thread) => thread.id === project)?.title ?? '') : t.myDesk;
    const sub = [waiting?.yours ? t.waitingYours(waiting.yours) : '', waiting?.others ? t.waitingOthers(waiting.others) : ''].filter(Boolean).join(', ');
    const items = [
        { id: MINE, label: t.myDesk, act: () => go(MINE), current: !project },
        ...[...shown, ...rest].map((thread) => ({ id: thread.id, label: thread.title, act: () => go(thread.id), current: thread.id === project })),
    ];
    return (
        <OnTopBar>
            <div class="k-proj-top">
                <MoreMenu
                    title={t.desks}
                    items={items}
                    faceLabel={tr.hub.deskPick(title)}
                    face={
                        <>
                            <span class="k-proj-words">
                                <span class="k-proj-title" role="heading" aria-level={1}>{title}</span>
                                {sub && <span class="k-proj-sub">{sub}</span>}
                            </span>
                            <KDown size={14} class="k-proj-chev" />
                        </>
                    }
                />
            </div>
        </OnTopBar>
    );
}
