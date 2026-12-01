// Первые шаги компьютера → «Агент» (docs/plans/own-agent/home-agent.md, этап 1, решение 12): только на Mac, где шлюз
// запускает встроенного агента; иначе шага нет (screens/onb/steps.ts, `computerSteps`). «Включить агента» уже выбрано,
// рядом — сколько займёт. «Дальше» включает его и сразу идёт дальше: машина скачивается в фоне, её не ждём. «Позже» —
// дальше без агента. Включить и выключить его потом можно в «Приложениях» → «Подключения» (screens/connectors.tsx).

import { useState } from 'preact/hooks';

import { api } from '../../api';
import { tr } from '../../i18n';
import { Progress, sizeText } from '../../ui/needs';
import { ownAgentLine, ownAgentNeeds, useOwnAgent } from '../agent-connect';
import { ownAgentPercent } from '../own-agent-model';
import { useOnboarding, useStepNav } from './nav';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-computer.css';

export function AgentStep() {
    const t = tr.onbComputer.agent;
    const own = tr.agentConnect.own;
    const onboarding = useOnboarding();
    const status = useOwnAgent().status;
    const [chosen, setChosen] = useState(true);
    // «Пройти заново», а агент уже включён: шаг говорит, где он, и «Дальше» просто идёт дальше.
    const already = !!status?.on;
    useStepNav(
        {
            secondary: already ? undefined : { label: t.later, onClick: onboarding.next },
            // Ответ шлюза приходит сразу: он только запоминает «включён» и будит агента. Отказ — словами над кнопками.
            onNext: async () => {
                if (chosen && !already) await api.ownAgentOn();
            },
        },
        [chosen, already],
    );
    const size = status?.diskMb ? sizeText(status.diskMb) : null;
    const needs = status ? ownAgentNeeds(status) : null;
    const percent = status ? ownAgentPercent(status) : null;
    return (
        <div class="onb-split">
            <section class="onb-col oc-col">
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{t.lead}</p>
                {already && status ? (
                    <div class="card card-tight oc-agent" role="status">
                        <span class="h3">{t.already}</span>
                        <span class="small">{ownAgentLine(status)}</span>
                        {percent !== null && <Progress percent={percent} label={own.progressLabel} />}
                    </div>
                ) : (
                    <div class="onb-opts">
                        <button type="button" class={`opt${chosen ? ' on' : ''}`} aria-pressed={chosen} onClick={() => setChosen(!chosen)}>
                            <span class="radio" />
                            <span class="opt-body">
                                <span class="opt-title">
                                    {t.option}
                                    {size && <span class="chip">{size}</span>}
                                </span>
                                <span class="opt-sub">{t.optionSub}</span>
                            </span>
                        </button>
                    </div>
                )}
                <p class="small oc-note">{own.inVm}</p>
                {needs && !already && <p class="small oc-note">{needs}</p>}
                <p class="small oc-note">{t.changeLater}</p>
            </section>
        </div>
    );
}
