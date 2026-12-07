// Which desks the switch over the desk names (screens/desk-switch.tsx). No DOM here: scripts/panel-check.ts runs it.

/** Projects shown in the switch besides «Мой стол» and the current one. */
export const MORE_SHOWN = 3;

export interface SwitchProject {
    id: string;
    archived?: boolean;
    updatedAt: number;
}

/**
 * The projects the switch shows, and the rest for «⋯». First the current one: the desk's own project, else the one last
 * open in «Проекты» (`last`). An archived project is named only while its own desk is open (one opened from the
 * archive): the one last open in «Проекты» may be archived, and it does not come back into the switch by itself. Then up
 * to three more live projects, newest first.
 */
export function switchProjects<P extends SwitchProject>(desk: string | null, last: string | null, projects: P[]): { shown: P[]; rest: P[] } {
    const live = projects.filter((project) => !project.archived).sort((a, b) => b.updatedAt - a.updatedAt);
    const currentId = desk ?? last;
    const current = projects.find((project) => project.id === currentId && (project.id === desk || !project.archived)) ?? null;
    const others = live.filter((project) => project.id !== current?.id);
    return { shown: [...(current ? [current] : []), ...others.slice(0, MORE_SHOWN)], rest: others.slice(MORE_SHOWN) };
}
