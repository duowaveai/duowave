// Первые шаги компьютера → «Агент» (docs/plans/own-agent/home-agent.md, этап 1, решение 12): только на Mac, где шлюз
// запускает встроенного агента; иначе шага нет (screens/onb/steps.ts, `computerSteps`). Машины две
// (docs/plans/own-agent/light-box-build.md, этап 6): Hermes уже выбран, лёгкий агент — по выбору, и под ним четыре
// пункта до кнопки. Повторное нажатие снимает выбор. «Дальше» выбирает машину, включает агента и сразу идёт дальше:
// машина скачивается в фоне, её не ждём. «Позже» — дальше без агента. Шлюз постарше машин не называет: тогда один
// вариант «Включить агента», как раньше. Сменить машину потом можно на странице «Агент» (screens/set/agent.tsx).

import { useState } from 'preact/hooks';

import { api } from '../../api';
import { tr } from '../../i18n';
import { Progress, sizeText } from '../../ui/needs';
import { ownAgentLine, ownAgentNeeds, useOwnAgent } from '../agent-connect';
import { boxName, boxSize, boxSub, boxesOf, chosenBox, lightPoints, useSmartModel } from '../agent-boxes';
import { ownAgentPercent } from '../own-agent-model';
import { useOnboarding, useStepNav } from './nav';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-computer.css';

export function AgentStep() {
    const t = tr.onbComputer.agent;
    const own = tr.agentConnect.own;
    const onboarding = useOnboarding();
    const status = useOwnAgent().status;
    const boxes = boxesOf(status);
    // null — агента не включать; иначе id машины. Сначала — та, что уже выбрана в шлюзе (Hermes по умолчанию).
    const [picked, setPicked] = useState<string | null>(null);
    const [touched, setTouched] = useState(false);
    const chosen = touched ? picked : chosenBox(status);
    const smart = useSmartModel(boxes.some((box) => box.needsStrongModel));
    // «Пройти заново», а агент уже включён: шаг говорит, где он, и «Дальше» просто идёт дальше.
    const already = !!status?.on;
    const pick = (id: string) => {
        setTouched(true);
        setPicked(chosen === id ? null : id);
    };
    useStepNav(
        {
            secondary: already ? undefined : { label: t.later, onClick: onboarding.next },
            // Ответ шлюза приходит сразу: он только запоминает выбор и «включён» и будит агента. Отказ — словами над
            // кнопками.
            onNext: async () => {
                if (!chosen || already) return;
                if (boxes.length > 0 && chosen !== chosenBox(status)) await api.ownAgentChoose(chosen);
                await api.ownAgentOn();
            },
        },
        [chosen, already, status?.box, boxes.length],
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
                ) : boxes.length > 0 ? (
                    <>
                        <p class="small oc-note">{t.choose}</p>
                        <div class="onb-opts">
                            {boxes.map((box) => (
                                <button
                                    key={box.id}
                                    type="button"
                                    class={`opt${chosen === box.id ? ' on' : ''}${box.available ? '' : ' off'}`}
                                    aria-pressed={chosen === box.id}
                                    disabled={!box.available}
                                    onClick={() => pick(box.id)}
                                >
                                    <span class="radio" />
                                    <span class="opt-body">
                                        <span class="opt-title">
                                            {boxName(box.id)}
                                            <span class="chip">{box.available ? boxSize(box) : tr.agentConnect.boxes.notReleased}</span>
                                        </span>
                                        <span class="opt-sub">{boxSub(box.id)}</span>
                                    </span>
                                </button>
                            ))}
                        </div>
                        {boxes.some((box) => box.id === chosen && box.needsStrongModel) && (
                            <ul class="oc-box-points">
                                {lightPoints(smart).map((point) => (
                                    <li key={point}>{point}</li>
                                ))}
                            </ul>
                        )}
                    </>
                ) : (
                    <div class="onb-opts">
                        <button type="button" class={`opt${chosen ? ' on' : ''}`} aria-pressed={!!chosen} onClick={() => pick(chosenBox(status))}>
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
                {needs && !already && boxes.length === 0 && <p class="small oc-note">{needs}</p>}
                <p class="small oc-note">{t.changeLater}</p>
            </section>
        </div>
    );
}
