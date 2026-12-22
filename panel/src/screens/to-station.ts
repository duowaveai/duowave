// The helper's workshop → the station (docs/plans/desk.md, stage 4; mockup WindowWorkshop): a plugin is written and
// tried on the computer, then installed and run on the station, also without the computer. The draft goes to the
// station's workshop through the helper's pass-through (files as they are, extra ones removed there), and the trial and
// install run there, next to the previous version.

import { DraftView, InstallPlan, InstallReport, PackageView, api, stationCall } from '../api';

const draftPath = (id: string, path = '') => `/api/v1/workshop/drafts/${encodeURIComponent(id)}${path}`;
const filePath = (id: string, file: string) => draftPath(id, `/files/${file.split('/').map(encodeURIComponent).join('/')}`);

/** The computer's draft to the station's workshop: create it there if missing, rewrite files, remove extra ones. */
export async function pushDraft(station: string, id: string): Promise<DraftView> {
    const draft = await api.workshopDraft(id);
    let there: DraftView | null = null;
    try {
        there = await stationCall<DraftView>(station, 'GET', draftPath(id));
    } catch {
        there = await stationCall<DraftView>(station, 'POST', '/api/v1/workshop/drafts', { id, kind: draft.kind ?? 'plugin', title: draft.title ?? undefined });
    }
    for (const file of draft.files) {
        const { content } = await api.readDraftFile(id, file.path);
        there = await stationCall<DraftView>(station, 'PUT', filePath(id, file.path), { content });
    }
    const ours = new Set(draft.files.map((file) => file.path));
    for (const file of there?.files ?? []) {
        if (!ours.has(file.path)) there = await stationCall<DraftView>(station, 'DELETE', filePath(id, file.path));
    }
    return there ?? draft;
}

/** What the install on the station will do: versions, rights and hosts, shown to the administrator before the "yes". */
export function stationPlan(station: string, id: string): Promise<InstallPlan> {
    return stationCall<InstallPlan>(station, 'GET', draftPath(id, '/install'));
}

export function stationInstall(station: string, id: string): Promise<InstallReport> {
    return stationCall<InstallReport>(station, 'POST', draftPath(id, '/install'), { approve: true });
}

export function stationTrial(station: string, id: string, minutes: number): Promise<InstallReport> {
    return stationCall<InstallReport>(station, 'POST', draftPath(id, '/trial'), { approve: true, minutes });
}

/** Which plugin version is installed on the station; null when it is not installed or the station is offline. */
export async function stationVersion(station: string, id: string): Promise<string | null> {
    try {
        const view = await stationCall<PackageView>(station, 'GET', `/api/v1/packages/${encodeURIComponent(id)}`);
        return view?.version ?? null;
    } catch {
        return null;
    }
}
