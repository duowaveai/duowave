// Какие шаги у какого пути (docs/plans/onboarding-computer.md, часть A). Без DOM и текстов: порядок шагов проверяет
// scripts/panel-check.ts.
//
// Две двери первого экрана. «Начать» — компьютер без колонки: микрофон, ваш ИИ, первая фраза, инструменты (на Mac со
// встроенным агентом перед ними — «Агент»), без пароля и поиска колонки. «У меня есть колонка или дом DuoWave» —
// сегодняшние шаги колонки. Карточка «Хаб — этот компьютер» на шаге «Где работает» ведёт в шаги компьютера, так что
// пути сходятся в обе стороны.

import type { Choice } from './nav';

export type StepId =
    | 'allow'
    | 'where'
    | 'brain'
    | 'speaker'
    | 'answer'
    | 'character'
    | 'try'
    | 'store'
    | 'status'
    | 'mic'
    | 'ai'
    | 'hello'
    | 'agent'
    | 'tools'
    | 'password';

/** Какой дверью вошли: `start` — «Начать», `speaker` — «У меня есть колонка или дом DuoWave». Нет — первый экран. */
export type Door = 'start' | 'speaker';

/** Шаги компьютера без колонки. */
export const COMPUTER_STEPS: StepId[] = ['mic', 'ai', 'hello', 'tools'];

/**
 * Шаги компьютера; `agent` — с шагом «Агент» (docs/plans/own-agent/home-agent.md, этап 1): на Mac, где шлюз запускает
 * встроенного агента. Он перед «Инструментами»: после первой фразы модель слуха уже скачана, и машина агента качается
 * в фоне одна.
 */
export function computerSteps(agent = false): StepId[] {
    return agent ? COMPUTER_STEPS.flatMap((id): StepId[] => (id === 'tools' ? ['agent', id] : [id])) : [...COMPUTER_STEPS];
}

/**
 * Шаги по выбору и двери. Шлюз на самой колонке (пульт открыт на ней): где жить — уже решено, поиска нет, разрешать
 * нечего. `allow` — шаг «Разрешения» перед поиском колонки (docs/plans/permissions.md): только на пути колонки и только
 * когда системе этого компьютера есть что разрешить. `agent` — шаг «Агент» на пути компьютера (`computerSteps`).
 */
export function stepsOf(choice: Choice, onStation: boolean, allow = false, door: Door = 'speaker', password = false, agent = false): StepId[] {
    // «Ваш дом» (этап 4 плана home-setup-flow) — последним на каждом пути колонки.
    if (onStation) return ['character', 'try', 'store', 'status'];
    if (door === 'start') return computerSteps(agent);
    // Путь колонки начинается с пароля (решение 1 плана onboarding-computer): у компьютера, вошедшего окном
    // приложения без пароля, это шаг первых шагов.
    const first: StepId[] = [...(password ? (['password'] as StepId[]) : []), ...(allow ? (['allow', 'where'] as StepId[]) : ['where' as StepId])];
    if (choice === 'computer') return [...first, ...computerSteps(agent)];
    return [...first, 'speaker', 'answer', 'character', 'try', 'store', 'status'];
}

/** Ищет ли путь колонки в сети: только за второй дверью и не на самой колонке. */
export function scansOf(door: Door | undefined, onStation: boolean): boolean {
    return !onStation && door === 'speaker';
}

/** Пароль в полосе шагов: на пути колонки он первый (владелец 28.11), у компьютера без колонки его нет. */
export function passwordStep(door: Door | undefined, onStation: boolean): boolean {
    return onStation || door !== 'start';
}
