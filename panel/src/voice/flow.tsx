// Что пульт делает по вестям мастерской и работ (docs/plans/voice-creation.md; docs/plans/audio-interface.md,
// «Пульт»): работа кончилась — полоса со строкой итога шлюза и подсказками; работу этого компьютера в режиме «Микрофон»
// пульт ещё и говорит своим голосом, договорил — сообщает шлюзу и 6 секунд слушает ответ без нажатия (ответ идёт слою:
// «да» ставит на стол). Колонка попросила открыть «Примерку» или «да» — окно открывается; приложению на столе не хватает
// ключа (`open:needs`) — открывается его окно с полями. Рисовать нечего: только слушает вести.

import { useEffect, useRef } from 'preact/hooks';

import { WorkView, api, can } from '../api';
import { tr } from '../i18n';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { takeDraftTheme } from '../shell/theme-apply';
import { screenAvailable } from '../float/floats';
import { announceReady, failed } from './creation';
import { onWorkshopChange } from './drafts';
import { listenFor, micOn, onMic } from './mic';
import { answering, onAnswering, sayAloud } from './speak';
import { hideStrip, showStrip, stripNow } from './strip';
import { setWorkShower } from './waiting';
import { SAID_ON, askedHere, onWorkChange, readWork, speaksHere, workHead } from './works';
import { appVoiceHere } from './app-voice';
import { answersOf, cardOfWork } from '../cards/answers-model';

/** Перемены работы, после которых её вопрос отвечен (gateway talk/layer.rs, ready.rs, works.rs `told`). */
const ANSWERED_ON = ['answered', 'declined', 'decided', 'removed', 'closed'];

/** Сколько пульт слушает ответ на «Готово», если работа — его. */
export const ANSWER_SECONDS = 6;
/** «Готово» ждёт паузы не дольше: потом остаётся на полосе и в «Ждёт вас». */
const IDLE_WAIT_MS = 120_000;

/**
 * Пульт не слушает и не говорит (docs/plans/audio-interface-2.md, «К4»: не перебивать): true — пауза настала, false —
 * не дождались за `ms`.
 */
function idle(ms: number): Promise<boolean> {
    const quiet = () => !micOn() && !answering();
    if (quiet()) return Promise.resolve(true);
    return new Promise((resolve) => {
        const stops: Array<() => void> = [];
        const done = (value: boolean) => {
            stops.forEach((stop) => stop());
            window.clearTimeout(timer);
            resolve(value);
        };
        const check = () => quiet() && done(true);
        const timer = window.setTimeout(() => done(false), ms);
        stops.push(onMic(check), onAnswering(check));
    });
}

/** Строки «Готово» звучат по одной: вторая ждёт, пока договорится первая. */
let saying: Promise<void> = Promise.resolve();

export function CreationFlow() {
    const panel = usePanel();
    const latest = useRef(panel);
    latest.current = panel;
    useEffect(() => {
        if (!can('plugins.manage')) return;
        return onWorkshopChange((draft, change) => {
            if (!draft) return;
            const go = latest.current.go;
            if (change === 'open:fitting') return go('fitting', draft);
            if (change === 'open:consent') return go('fitting', draft, undefined, { yes: '' });
            // На столе, но не хватает ключа: окно приложения с его полями.
            if (change === 'open:needs') return go('skills', 'installed', draft);
        });
    }, []);
    useEffect(() => {
        if (!can('plugins.manage')) return;
        return onWorkChange((id, change) => {
            if (id && change === 'decided') void themeOn(id);
            if (id && ANSWERED_ON.includes(change) && stripNow()?.work === id) return void settle(id);
            // Вопрос, что держит идущую работу (docs/plans/work-systems.md): разрешение системы (этап 3), «Делаю?» плана
            // (этап 6) — на полосе с кнопками ответа сразу, и вслух, где этот пульт говорит.
            // One the person may be answering elsewhere, in a program's own terminal, is only shown; `aloud` says it is
            // time to say it (docs/plans/agent-sessions.md).
            if (id && (change === 'asks' || change === 'aloud'))
                return void readWork(id).then((work) => work && askHolding(work, change === 'asks' && !!work.question?.aloudAt));
            if (!id || !SAID_ON.includes(change)) return;
            void readWork(id).then((work) => work && announce(work));
        });
    }, []);
    // «Ждёт вас»: работа показывается на полосе с кнопками ответа, без голоса. Не показалась — пилюля откроет её страницу.
    useEffect(() => {
        // Вопрос, что держит идущую работу (лимит, разрешение, план), — на полосе с его кнопками, без голоса.
        setWorkShower(async (work) => {
            if (work.question && work.holds) return askHolding(work, true).then(() => true);
            return announce(work, true);
        });
        return () => setWorkShower(null);
    }, []);
    /**
     * Тему «применили» голосом («да», «применить» на «Применить тему или пока примерить?»): шлюз ставит её пакет, а
     * выбор темы — у пульта; без этого голос говорил «На столе», а тема не менялась (замечание 7 теста 19.11).
     */
    const themeOn = async (id: string): Promise<void> => {
        const work = await readWork(id);
        if (work?.face === 'theme' && work.result?.end === 'desk' && work.target) await takeDraftTheme(work.target).catch(() => false);
    };
    /**
     * На вопрос полосы ответили — голосом, кнопкой здесь или на другом устройстве: вопрос с кнопками уходит, чтобы его
     * не ответили второй раз (замечание 5 теста 19.11: «на стол» голосом поставило виджет, а «на стол» на полосе осталось).
     * Общее правило для всех полос, что спрашивают о работе (`work` в сообщении). На столе — итог строкой шлюза.
     */
    const settle = async (id: string): Promise<void> => {
        const work = await readWork(id);
        if (stripNow()?.work !== id) return;
        if (work?.question && !work.question.outcome) return; // ещё ждёт ответа — это не ответ
        const line = work?.result?.end === 'desk' ? work.result.line : '';
        if (line) showStrip({ kind: 'done', head: tr.voice.done, text: line }, 8000);
        else hideStrip();
    };
    /**
     * Вопрос, что держит идущую работу, на полосе: кнопки — ответы хаба, те же, что в чате и «Работах»; ответ шлюза —
     * строкой. Такую работу нельзя показать как черновик мастерской: у неё нет черновика (проверка руками 27.11 — полоса
     * молчала).
     */
    const askHolding = async (work: WorkView, quiet = false): Promise<void> => {
        const question = work.question;
        // What holds a work — a permission, a plan, a limit, a budget, an agent's own question — the hub says by the
        // question's kind (`holds`); nothing here lists the kinds (the hand check of 11.12, finding 24). Where the open
        // conversation shows the work's card with its buttons, the strip is not drawn over it (voice/strip.tsx).
        if (!question || !work.holds) return;
        const left = Math.max(5_000, (question.until ?? 0) - Date.now());
        const answered = (reply: Promise<{ said: string }>) =>
            void reply
                .then((reply) => showStrip({ kind: 'done', head: workHead(work), text: reply.said }, 6000))
                .catch((e) => showStrip({ kind: 'note', head: tr.voice.failedHead, text: failed(e) }, 6000));
        // The hub's answers, as sent (the stage's hand check of 11.12, finding 9): its buttons, a choice's own options
        // («Да», «Всегда можно», «Нет»: находка 2 проверки руками 09.12). A field is answered by voice or in the chat.
        const card = cardOfWork(await api.clientNow().catch(() => null), work.id);
        const answers = answersOf(card?.card);
        const tap = (fn: string, input: unknown) => () => card && answered(api.clientTap(card.id, fn, input));
        const chips = [
            ...(answers.choice?.options ?? []).map((option) => ({ label: option.text, act: tap(answers.choice!.tap, { id: option.id }) })),
            ...answers.buttons.map((button) => ({ label: button.text, act: tap(button.tap, button.with ?? {}) })),
        ];
        showStrip({ kind: 'ready', head: work.title, text: question.text, chips, work: work.id }, Math.min(left, 150_000));
        if (quiet || !speaksHere(work) || appVoiceHere()) return;
        if (await sayAloud(question.text)) listenFor(ANSWER_SECONDS * 1000, 'ready');
    };
    /**
     * Строка итога работы на полосе — и голосом, когда это работа этого компьютера в режиме «Микрофон». `quiet` — только
     * полоса («Ждёт вас»). true — полоса показана.
     */
    const announce = async (work: WorkView, quiet = false): Promise<boolean> => {
        const line = work.result?.line;
        if (!line) return false;
        const go = latest.current.go;
        const draft = work.target;
        if (work.kind === 'tool' || work.kind === 'task') {
            // Фоновое дело (docs/plans/long-tools.md): строка «Готово» и кнопка с пересказом и тем, что пришло.
            const { summary, data } = work.result ?? { line };
            const shown = [summary && `${tr.voice.resultRetold}: ${summary}`, data && `${tr.voice.resultData}:\n${data.slice(0, 4000)}`]
                .filter(Boolean)
                .join('\n\n');
            const chips = shown
                ? [{ label: tr.voice.resultChip, act: () => void ask({ title: work.title, text: shown, ok: tr.voice.resultClose }) }]
                : undefined;
            showStrip({ kind: work.state === 'failed' ? 'note' : 'done', head: workHead(work), text: line, chips, inChat: true }, 20_000);
        } else if (work.state === 'failed' || work.state === 'done' || !draft) {
            showStrip({ kind: work.state === 'done' ? 'done' : 'note', head: workHead(work), text: line, inChat: true }, 10_000);
        } else {
            // Черновика уже нет (удалили, его вещь поставили и убрали): показывать нечего.
            const view = await api.workshopDraft(draft).catch(() => null);
            if (!view) return false;
            const voice = !quiet && speaksHere(work) && askedHere(work) && !!work.question;
            // A widget of the home's own desk (a project's desk has no desktop windows): the computer's desktop too.
            const screen = view.meta.kind === 'widget' && !view.project && (await screenAvailable());
            announceReady(
                view,
                {
                    fit: () => go('fitting', draft),
                    desk: () => go('fitting', draft, undefined, { yes: '' }),
                    screen: screen ? () => go('fitting', draft, undefined, { yes: '', screen: '' }) : undefined,
                    redo: () => go('fitting', draft, undefined, { redo: '' }),
                    park: () => void api.parkDraft(draft).catch((e) => showStrip({ kind: 'note', head: tr.voice.failedHead, text: failed(e) }, 6000)),
                    drop: () =>
                        void ask({ title: tr.voice.deleteDraftTitle, text: tr.voice.deleteDraftText(view.title ?? draft), ok: tr.voice.delete, danger: true }).then(
                            (yes) => yes && api.deleteDraft(draft),
                        ),
                },
                voice ? ANSWER_SECONDS : 0,
                line,
                workHead(work),
                work.id,
            );
        }
        if (quiet || !speaksHere(work) || !askedHere(work)) return true;
        // Ухо приложения на этом компьютере говорит «Готово» само (этап 3, «К6»): пульт только показывает.
        if (appVoiceHere()) return true;
        // Компьютер говорит «Готово…» сам, но не перебивает: ждёт, пока пульт не слушает и не говорит. Договорил —
        // шлюз открывает вопрос, пульт слушает ответ.
        const turn = saying.then(async () => {
            if (!(await idle(IDLE_WAIT_MS))) return;
            if (!(await sayAloud(line))) return;
            const said = await api.workSaid(work.id).catch(() => null);
            if (said?.question) listenFor(ANSWER_SECONDS * 1000, 'ready');
            // Микрофон слушает ответ: следующее «Готово» подождёт и его.
            await idle(IDLE_WAIT_MS);
        });
        saying = turn.catch(() => undefined);
        await turn;
        return true;
    };
    return null;
}
