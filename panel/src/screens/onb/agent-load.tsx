// The built-in agent's machine on its way (owner 19.12): a thin line in the theme's accent and its numbers, inside the
// agent's row on the step «Агент» and in the agent's line on «Ещё можно», while the machine downloads, unpacks or starts.
// The line is drawn only: its words say the same to a screen reader.

import type { OwnAgentStatus } from '../../api';
import { formatNumber, tr } from '../../i18n';
import { ownAgentLine } from '../agent-connect';
import { ownAgentPercent } from '../own-agent-model';

const MIB = 1024 * 1024;

/** The machine is on its way: turned on, and not working yet. */
export function agentOnItsWay(status: OwnAgentStatus | null): status is OwnAgentStatus {
    if (!status?.on) return false;
    return status.phase === 'downloading' || status.phase === 'unpacking' || status.phase === 'starting' || status.phase === 'off';
}

export function AgentLoad({ status }: { status: OwnAgentStatus }) {
    const percent = ownAgentPercent(status);
    const mb = (bytes: number) => formatNumber(Math.round(bytes / MIB));
    const words =
        status.phase === 'downloading' && status.total > 0
            ? tr.onbHub.agentStep.loadMb(mb(status.bytes), mb(status.total))
            : ownAgentLine(status);
    return (
        <span class="oag-load">
            <span class={`oag-load-bar${percent === null ? ' is-busy' : ''}`} aria-hidden="true">
                <span style={percent === null ? undefined : { width: `${Math.max(2, Math.min(100, percent))}%` }} />
            </span>
            <span class="oag-load-words">{words}</span>
        </span>
    );
}
