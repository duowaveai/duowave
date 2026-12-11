// Which desks the switch over the desk names (screens/desk-switch.tsx). No DOM here: scripts/panel-check.ts runs it.

/** Projects the switch names besides «Мой стол»: the newest live ones. */
export const SHOWN = 4;

export interface SwitchProject {
    id: string;
    archived?: boolean;
    updatedAt: number;
}

/**
 * The projects the switch shows, and the rest for «⋯». The newest live projects in one order that does not hang on the
 * one chosen: a tap chooses a desk where it stands, and nothing moves (the hand check of 11.12: the chosen desk jumped
 * to the second place, the title under it moved). The current one — the desk's own project, else the one last open in
 * «Проекты» (`last`) — is named too when it is not among them: last, in the place of the oldest of them. An archived
 * project is named only while its own desk is open (one opened from the archive): the one last open in «Проекты» may be
 * archived, and it does not come back into the switch by itself.
 */
export function switchProjects<P extends SwitchProject>(desk: string | null, last: string | null, projects: P[]): { shown: P[]; rest: P[] } {
    const live = projects.filter((project) => !project.archived).sort((a, b) => b.updatedAt - a.updatedAt);
    const currentId = desk ?? last;
    const current = projects.find((project) => project.id === currentId && (project.id === desk || !project.archived)) ?? null;
    const newest = live.slice(0, SHOWN);
    const shown = !current || newest.some((project) => project.id === current.id) ? newest : [...newest.slice(0, SHOWN - 1), current];
    return { shown, rest: live.filter((project) => !shown.includes(project)) };
}
