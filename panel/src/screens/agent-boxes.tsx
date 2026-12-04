// The built-in agent's machines (docs/plans/own-agent/light-box-build.md, stage 6): Hermes by default, or the light
// agent (FreeHand), commands only. Shared by the onboarding step «Агент» (screens/onb/agent.tsx) and the page «Агент»
// (screens/set/agent.tsx): their names and sizes, and the four points said before the light one is chosen, the last of
// them with «Мозг»'s smart model (D2: a strong model is a cloud one).

import { useEffect, useState } from 'preact/hooks';

import { api, type OwnAgentBox, type OwnAgentStatus } from '../api';
import { tr } from '../i18n';
import { sizeText } from '../ui/needs';

/** The machines a gateway gives; an older one gives none: then there is only Hermes and no choice. */
export function boxesOf(status: OwnAgentStatus | null): OwnAgentBox[] {
    return status?.boxes ?? [];
}

/** The chosen machine's id: `hermes` for a gateway before the choice. */
export function chosenBox(status: OwnAgentStatus | null): string {
    return status?.box ?? 'hermes';
}

export function boxName(id: string): string {
    const t = tr.agentConnect.boxes;
    return id === 'light' ? t.light : id === 'hermes' ? t.hermes : id;
}

export function boxSub(id: string): string {
    const t = tr.agentConnect.boxes;
    return id === 'light' ? t.lightSub : id === 'hermes' ? t.hermesSub : '';
}

/** «1,4 ГБ · ОЗУ 700 МБ»: what it downloads (or takes, once here) and its RAM. */
export function boxSize(box: OwnAgentBox): string {
    const size = box.downloaded || !box.downloadMb ? box.diskMb : box.downloadMb;
    return `${sizeText(size)} · ${tr.agentConnect.boxes.ram(sizeText(box.ramMb))}`;
}

/** «Мозг»'s smart model: its name and whether it is a cloud one; null — not known (no right, an older gateway). */
export function useSmartModel(wanted: boolean): { model: string; cloud: boolean } | null {
    const [smart, setSmart] = useState<{ model: string; cloud: boolean } | null>(null);
    useEffect(() => {
        if (!wanted) return;
        let live = true;
        void api
            .brain()
            .then((view) => {
                const profile = view.status.profiles?.smart;
                const model = profile ? profile.title || profile.model : view.status.models.smart;
                if (live) setSmart(model ? { model, cloud: profile ? profile.cloud : view.status.cloud } : null);
            })
            .catch(() => live && setSmart(null));
        return () => {
            live = false;
        };
    }, [wanted]);
    return smart;
}

/** The four points before the light agent is chosen (the owner's words, 04.12). */
export function lightPoints(smart: { model: string; cloud: boolean } | null): string[] {
    const t = tr.agentConnect.boxes;
    const model = !smart ? t.pointModel : smart.cloud ? t.pointModelNow(smart.model) : t.pointModelHome(smart.model);
    return [t.pointApps, t.pointFolders, t.pointUpdate, model];
}

/** What a switch says before its button: the download or not, and that a task going stops. */
export function switchLines(box: OwnAgentBox): string[] {
    const t = tr.agentConnect.boxes;
    const download = box.downloaded || !box.downloadMb ? t.switchReady : t.switchDownload(sizeText(box.downloadMb));
    return [download, t.switchBusy];
}
