// Встроенный агент на Mac (docs/plans/own-agent/home-agent.md, этап 1) без DOM и текстов: когда читать его состояние
// часто, когда он строкой карточки «Агент», сколько скачано и чьё подключение не повторять в списке подключённых.
// Проверяет scripts/panel-check.ts; слова и кнопки — screens/agent-connect.tsx и screens/connectors.tsx.

import type { AgentLinkView, OwnAgentStatus } from '../api';

/** Пока идёт перемена, состояние читается так часто. */
export const OWN_AGENT_MOVING_MS = 1500;
/** Иначе так, и ещё по переменам шлюза. */
export const OWN_AGENT_RESTING_MS = 30_000;

/**
 * Идёт перемена: машина качается, распаковывается, запускается или останавливается, только что нажали «Включить» или
 * «Выключить», или после сбоя он вот-вот попробует снова. Три сбоя подряд ждут «Повторить» — тут торопиться некуда.
 */
export function ownAgentMoving(status: OwnAgentStatus | null): boolean {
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

/** Доля скачанного или распакованного, %. Размер не известен или машина уже не качается — полосы нет. */
export function ownAgentPercent(status: OwnAgentStatus): number | null {
    if (status.phase !== 'downloading' && status.phase !== 'unpacking') return null;
    return status.total > 0 ? (status.bytes / status.total) * 100 : null;
}

/** Подключённые агенты без встроенного: он — в своей карточке, один раз. Шлюз постарше — список как есть. */
export function connectedApart(links: AgentLinkView[], status: OwnAgentStatus | null): AgentLinkView[] {
    return status?.link ? links.filter((link) => link.id !== status.link) : links;
}
