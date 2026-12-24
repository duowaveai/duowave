// Встроенный агент (docs/plans/own-agent/home-agent.md, этап 1) без DOM и текстов: когда читать его состояние
// часто, когда он строкой карточки «Агент», сколько скачано и чьё подключение не повторять в списке подключённых.
// Проверяет scripts/panel-check.ts; слова и кнопки — screens/agent-connect.tsx и screens/connectors.tsx.

import type { AgentLinkView, ListedAgent, OwnAgentStatus } from '../api';

/** Пока идёт перемена, состояние читается так часто. */
export const OWN_AGENT_MOVING_MS = 1500;
/** Иначе так, и ещё по переменам шлюза. */
export const OWN_AGENT_RESTING_MS = 30_000;

/**
 * Идёт перемена: машина качается, распаковывается, запускается или останавливается, только что нажали «Включить» или
 * «Выключить», или после сбоя он вот-вот попробует снова. Три сбоя подряд ждут «Повторить» — тут торопиться некуда.
 */
export function ownAgentMoving(status: OwnAgentStatus | null): boolean {
    // The system's installer of a step is at work.
    if (status?.setup?.some((step) => step.running)) return true;
    if (!status?.supported) return false;
    switch (status.phase) {
        case 'downloading':
        case 'unpacking':
        case 'starting':
        case 'stopping':
            return true;
        case 'off':
            return status.on;
        case 'running':
            return !status.on;
        case 'failed':
            return status.on && !status.paused;
        default:
            return false;
    }
}

/** Как часто читать его состояние сейчас. */
export function ownAgentEvery(status: OwnAgentStatus | null): number {
    return ownAgentMoving(status) ? OWN_AGENT_MOVING_MS : OWN_AGENT_RESTING_MS;
}

/** Встроенный агент — строкой карточки, пока включён или идёт перемена. Выключенный — снова главная кнопка. */
export function ownAgentShown(status: OwnAgentStatus): boolean {
    return status.supported && (status.on || (status.phase !== 'off' && status.phase !== 'unsupported'));
}

/** What keeps the machine apart, for the line under the button: which of the three sentences is true here. */
export function ownAgentPlace(status: OwnAgentStatus): 'inVm' | 'inOwnVm' | 'inWindowsVm' | null {
    switch (status.machine) {
        case undefined:
        case 'vm':
            return 'inVm';
        case 'krun':
            return 'inOwnVm';
        case 'wslc':
            return 'inWindowsVm';
        default:
            // A container beside DuoWave on a server is no machine of its own.
            return null;
    }
}

/**
 * Whether the first steps offer its machines. On Windows and Linux they do not (docs/plans/own-agent/
 * agent-on-windows-linux.md, D3): there it is turned on on the page «Агент», where its set-up steps are.
 */
export function ownAgentInFirstSteps(status: OwnAgentStatus | null): boolean {
    return !!status?.supported && status.machine !== 'krun' && status.machine !== 'wslc';
}

/** Доля скачанного или распакованного, %. Размер не известен или машина уже не качается — полосы нет. */
export function ownAgentPercent(status: OwnAgentStatus): number | null {
    if (status.phase !== 'downloading' && status.phase !== 'unpacking') return null;
    return status.total > 0 ? (status.bytes / status.total) * 100 : null;
}

/** Подключённые агенты без встроенного и без простого: они в своих местах, по одному разу. Шлюз постарше — список как есть. */
export function connectedApart(links: AgentLinkView[], status: OwnAgentStatus | null): AgentLinkView[] {
    const apart = (link: AgentLinkView) => link.kind === 'simple' || link.id === status?.link;
    return links.some(apart) ? links.filter((link) => !apart(link)) : links;
}

/**
 * The agents with no way to the web (the hand check of 11.12, finding 22): with a web search connected every agent has
 * one; without it, those with no computer of their own. An agent on its own computer reads the web itself, so it is
 * never named. Empty: no hint.
 */
export function offWeb(agents: ListedAgent[], search: boolean): string[] {
    return search ? [] : agents.filter((agent) => !agent.computer).map((agent) => agent.title);
}
