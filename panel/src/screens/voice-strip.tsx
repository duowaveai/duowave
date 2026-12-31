// Полоса поверх окон (docs/plans/voice-pill.md; docs/plans/audio-interface-3.md, «К8»; docs/plans/onboarding-computer.md,
// часть J): остров у выреза экрана. Своё окно приложения DuoWave, прозрачное, поверх всех окон и без фокуса: печатать в
// своей программе оно не мешает. Страница решает, что показать и сколько (voice/pill-model.ts), и говорит приложению
// рамку пилюли (`POST /api/v1/talk/voice/strip`): приложение ставит окно ровно по ней. Вырез экрана и строку меню
// приложение передаёт в адресе: `#/voice-strip?notch=200&top=37&bar=37` (без выреза — нули).
//
// Когда ничего не идёт, остров — тонкая линия наверху (28.11, владелец: «чтоб она там висела всегда»): у выреза чуть
// ниже него, без выреза посреди строки меню. Нажатие на линию открывает остров «готов слушать» с кнопкой «Говорить»
// или вопрос работы, если он ждёт. Пока впереди окно DuoWave, здесь только линия: остров тогда над доком в самом окне.
//
// Остров как в макете (доска «Chosen»): в верхней строке знак слева и то, что идёт, справа; текст строками ниже.
// Крестика в разговоре нет: справа всегда стоит то, что идёт (уровень, «думаю», голос), ответ сворачивается сам.
//
// Приложение говорит странице то, чего ей самой не узнать (desktop/src-tauri/src/strip.rs): впереди ли окно DuoWave и
// над окном ли полосы мышь — событием `duowave-strip`, в `window.__duowaveStrip`. Окну без фокуса WebKit не сообщает,
// что мышь ушла: без этого остров, раз тронутый мышью, держался вечно.
//
// Работы приходят и без уха (компьютер без своего микрофона): вопрос с кнопками держит остров 2 минуты, потом
// сворачивается в огонёк на линии; итог — 15 секунд. Опасное «да» хаб здесь не даёт: его кнопка открывает окно DuoWave.
//
// Таймеры компьютера (этап 6 docs/plans/agent-first-decisions.md) шлюз держит и звенит сам, канал уха говорит о них в
// `voice` (`timers`): звенящий держит остров со «Стоп», пока его не остановят, — и поверх окна DuoWave, и мимо щелчка
// рядом; идущий ведёт отсчёт на линии.

import { useEffect, useMemo, useRef, useState } from 'preact/hooks';

import { api, problemOf, type ClientCardView, type LiveVoice, type StripFit, type TimerView } from '../api';
import { cardRows } from '../cards/answers-model';
import { useAsksShown } from '../chat/asks-shown';
import { tr } from '../i18n';
import { onAppVoice, useLive } from '../live';
import { liveOver } from '../voice/live-over';
import {
    type Notch,
    PILL_MORE_ROOM,
    Pill,
    type PillAgent,
    type PillButton,
    type PillFace,
    type PillRow,
    type PillView,
    pillHeightGuess,
    pillWidth,
} from '../voice/pill';
import {
    type CardButton,
    type StripShown,
    PROBLEM_FOR_MS,
    READY_FOR_MS,
    askedAloud,
    askedOf,
    cardButtons,
    islandTop,
    lineBox,
    lineFit,
    minutesAgo,
    readMs,
    speakerTurn,
    splitAnswer,
    stripShown,
    thinkPlace,
    timerClock,
    timerCount,
} from '../voice/pill-model';
import { useStripSpeaker } from '../voice/strip-speaker';
import { keyLabel, talkKey } from '../voice/talk-key';
import { ENOUGH_AFTER_MS, SCREEN_NAME, readTouch, touchOffered, touchReady, useTouch } from '../voice/touch';
import '../ui/voice-strip.css';

/** Полоса для хаба: её детали — без поля (фокуса нет) и без картинок; остальное хаб заменит кнопкой «в пульте». */
const STRIP_CLIENT = 'strip/1.0; parts=cap,rows,buttons,choice,empty';
/** Тень вокруг пилюли: окно шире и выше её на столько (CSS px). У линии тень меньше: окно не закрывает лишнего. */
const SHADOW = { side: 24, bottom: 28 };
const LINE_SHADOW = { side: 12, bottom: 14 };
/** Ответ хаба на нажатие держится на острове столько. */
const SAID_FOR_MS = 2_500;
/** «Говорить» нажали: столько остров ждёт, что ухо начнёт слушать, потом сворачивается. */
const PRESSED_FOR_MS = 4_000;

/** Вырез экрана и строка меню из адреса окна. */
function notchOf(): Notch {
    const params = new URLSearchParams(location.hash.split('?')[1] ?? '');
    const width = Number(params.get('notch')) || 0;
    const height = Number(params.get('top')) || 0;
    const bar = Number(params.get('bar')) || 0;
    return { width: Math.max(0, Math.min(400, width)), height: Math.max(0, Math.min(60, height)), bar: Math.max(0, Math.min(80, bar)) };
}

/**
 * Что говорит приложение (desktop/src-tauri/src/strip.rs): впереди ли окно DuoWave, над островом ли мышь, и высоту строки
 * меню сейчас (она прячется в полноэкранной программе). Before, a new height reloaded the page and the window flashed
 * empty; now it comes here.
 */
interface AppSays {
    front: boolean;
    over: boolean;
    bar?: number;
}

declare global {
    interface Window {
        __duowaveStrip?: AppSays;
    }
}

/** Слова приложения о полосе; в браузере (проверка страницы) их нет — null. */
function useAppSays(): AppSays | null {
    const [says, setSays] = useState<AppSays | null>(() => window.__duowaveStrip ?? null);
    useEffect(() => {
        const heard = () => setSays(window.__duowaveStrip ? { ...window.__duowaveStrip } : null);
        heard();
        window.addEventListener('duowave-strip', heard);
        return () => window.removeEventListener('duowave-strip', heard);
    }, []);
    return says;
}

/** Что известно об ухе сейчас. */
interface Voice {
    state: LiveVoice['state'];
    level: number;
    why?: string;
    wait?: number;
    request?: string;
    parked?: string;
    heard?: string;
    saying?: string;
    problem?: LiveVoice['problem'];
    problemWhy?: string;
    language?: string;
    /** Таймеры компьютера: звенящие первыми. */
    timers?: TimerView[];
    /** Сессия части (`touch`): каждая фраза — команда экрану (docs/plans/touch-voice.md). */
    session?: string;
    /** Where the session's last phrase went while a work acted (docs/plans/continuous-talk.md, А4). */
    went?: LiveVoice['went'];
    /** The answer's lines shown and not said (А5). */
    shown?: string;
    /** The service whose live model hears and speaks in this call. */
    live?: string;
}

/** Только что прозвучавший ответ: его дочитывают. */
interface Answered {
    you: string;
    text: string;
    until: number;
    /** No voice said it: why, in the hub's words. Without a word the computer has no voice at all. */
    voiceless?: { why?: string };
    /** Запрос этого ответа: у ответа с окном инструмента — «Открыть». */
    request?: string;
}

/** Ответы с окном инструмента помнятся не больше стольких: запрос → место его строки. */
const WINDOWS_KEPT = 20;

/** Имя системы по её id, когда списка систем нет (нет прав): `claude-code` — «Claude Code», `bb` как есть. */
const nameOf = (id: string): string =>
    id
        .split(/[-_]/)
        .map((word) => (word.length > 2 ? word[0].toUpperCase() + word.slice(1) : word))
        .join(' ');

function agentOf(card: ClientCardView, systems: Map<string, string>): PillAgent | undefined {
    const system = card.from.system;
    if (!system) return undefined;
    const name = systems.get(system) ?? nameOf(system);
    return { name, mark: /claude/i.test(system) || /claude/i.test(name) ? 'claude' : 'letters' };
}

const quiet = (): Promise<void> => Promise.resolve();
const openPanel = (): void => void api.voicePanel().catch(() => undefined);

export function VoiceStripPage() {
    const opened = useRef(notchOf()).current;
    const [version, setVersion] = useState(0);
    // Ответы с окном инструмента (`talk.view`, docs/plans/mcp-apps.md, решение 1): запрос → где стоит его строка, `chat`
    // или проект. Такой ответ получает «Открыть»: окно DuoWave открывается там, где стоит окно.
    const [windows, setWindows] = useState<Map<string, string>>(new Map());
    const feed = useLive(true, (name, subject, change) => {
        if (name === 'client.now' || name === 'work.changed') setVersion((n) => n + 1);
        // «Вот вопрос. Скажите ещё раз.»: a yes was said to a question nobody could see here, so it opens.
        if (name === 'work.changed' && change === 'look' && subject) lookRef.current(`work:${subject}`);
        if (name === 'talk.view' && subject && change)
            setWindows((was) => {
                const next = new Map(was);
                next.delete(subject);
                next.set(subject, change);
                while (next.size > WINDOWS_KEPT) next.delete(next.keys().next().value as string);
                return next;
            });
    });
    const lookRef = useRef<(card: string) => void>(() => undefined);
    const [voice, setVoice] = useState<Voice>({ state: 'quiet', level: 0 });
    const speakerOnStrip = useStripSpeaker();
    const [now, setNow] = useState(Date.now());
    // Мышь на пилюле: по слову приложения, а в браузере — по событиям мыши самой страницы.
    const app = useAppSays();
    const bar = app?.bar;
    const notch = useMemo<Notch>(() => (bar === undefined ? opened : { ...opened, bar }), [opened, bar]);
    const [pointer, setPointer] = useState(false);
    const hover = app ? app.over : pointer;
    const front = app?.front ?? false;
    const [readyUntil, setReadyUntil] = useState(0);
    // «Говорить» нажали на острове: до ответа уха остров уже показывает разговор (не сворачивается в капсулу). The
    // talk began on the island: until your first words, it says it listens.
    const [pressedUntil, setPressedUntil] = useState(0);
    const talkFromIsland = useRef(false);
    // «Стоп» нажали: кнопка гаснет сразу, пока ухо не замолчит.
    const [hushed, setHushed] = useState(false);
    // Нажали на линию: остров показывается, даже пока впереди окно DuoWave.
    const [tappedUntil, setTappedUntil] = useState(0);
    const [index, setIndex] = useState(0);
    const [busy, setBusy] = useState(false);
    // What a press came to, in the hub's words: «Разрешаю.», «Остановила…», or why it could not be done (`wrong`).
    const [said, setSaid] = useState<{ text: string; agent?: PillAgent; wrong?: boolean; until: number } | null>(null);
    const [answered, setAnswered] = useState<Answered | null>(null);
    // Сбой уха приходит один раз, в момент сбоя: страница держит его сама.
    const [problem, setProblem] = useState<{ code: NonNullable<Voice['problem']>; why?: string; until: number } | null>(null);
    // В этом разговоре у компьютера не было голоса: ответ только текстом.
    const voiceless = useRef<Answered['voiceless']>(undefined);
    const [cards, setCards] = useState<{ asking: ClientCardView[]; done: ClientCardView[] }>({ asking: [], done: [] });
    const [dotted, setDotted] = useState<Set<string>>(new Set());
    const [closed, setClosed] = useState<Set<string>>(new Set());
    const [summaries, setSummaries] = useState<Record<string, string | null>>({});
    const [systems, setSystems] = useState<Map<string, string>>(new Map());
    const seen = useRef(new Map<string, number>());
    // Фразы прозвучавшего ответа по порядку: когда в журнале ответа ещё нет (или это «Готово» работы).
    const spoken = useRef<string[]>([]);
    const ring = useRef(0);
    // Крестик разговора: остров уходит сразу, ответ не остаётся дочитывать.
    const stoppedAt = useRef(0);
    // A click beside the island while the computer thinks or speaks: the island folds into the line and the talk goes
    // on (owner 04.12: the click stopped the talk, and its answer never came). Its answer opens the island again.
    const [folded, setFolded] = useState(false);
    // Folded while it spoke: that answer was heard, the island does not open again at its end to read it.
    const foldedSpeech = useRef(false);

    // Часы: сроки показа считаются раз в секунду.
    useEffect(() => {
        const timer = window.setInterval(() => setNow(Date.now()), 1000);
        return () => window.clearInterval(timer);
    }, []);

    // Ухо: сначала как есть, потом по живому каналу.
    useEffect(() => {
        const failed = ({ problem: code, problemWhy: why }: Pick<Voice, 'problem' | 'problemWhy'>) => {
            if (code === 'voice') voiceless.current = { why };
            // A voice that was late is told of in a call as it goes (`liveOver`), else under the answer.
            if (code && (code !== 'voice' || why)) setProblem({ code, why, until: Date.now() + PROBLEM_FOR_MS });
        };
        void api
            .talkVoice()
            .then((view) => {
                setVoice((was) => ({ ...was, ...view.state, level: 0 }));
                failed(view.state);
            })
            .catch(() => undefined);
        return onAppVoice((message) => {
            setVoice({
                state: message.state,
                level: message.level ?? 0,
                why: message.why,
                wait: message.wait,
                request: message.request,
                parked: message.parked,
                heard: message.heard,
                saying: message.saying,
                problem: message.problem,
                problemWhy: message.problemWhy,
                language: message.language,
                timers: message.timers,
                session: message.session,
                went: message.went,
                shown: message.shown,
                live: message.live,
            });
            failed(message);
        });
    }, []);

    const request = voice.request ? feed.requests.find((one) => one.id === voice.request) : undefined;

    // Звучащие фразы копятся; разговор кончился — его ответ остаётся дочитать.
    const before = useRef<Voice['state']>('quiet');
    const lastTurn = useRef<{ you: string; answer: string; request?: string }>({ you: '', answer: '' });
    // A notice said by itself (a work's «Готово», its news) has no request: no phrase of the person's goes with it, and
    // its words begin a line of their own (layer 5 of docs/plans/continuous-talk-b9-fixes.md: the pill showed an older
    // phrase over a notice).
    const notice = voice.state === 'speaking' && !voice.request;
    useEffect(() => {
        if (notice && (before.current !== 'speaking' || lastTurn.current.request)) spoken.current = [];
        if (voice.state === 'speaking' && voice.saying && spoken.current[spoken.current.length - 1] !== voice.saying) {
            spoken.current = [...spoken.current, voice.saying];
        }
        // An answer shown and not said («Отвечать голосом» off) is read as one that sounded.
        const answer = request?.answer?.trim() || spoken.current.join(' ') || voice.shown || '';
        if (voice.state === 'thinking' || voice.state === 'speaking') {
            lastTurn.current = { you: notice ? '' : (request?.text ?? lastTurn.current.you), answer, request: voice.request };
        }
        if (voice.state === 'window' && before.current !== 'window') ring.current = Math.max(1, voice.wait ?? 6);
        const was = before.current;
        before.current = voice.state;
        if (voice.state !== 'quiet') setPressedUntil(0);
        if (voice.state !== 'speaking') setHushed(false);
        // A folded talk opens again when there is something new to see: its answer begins to sound, or the microphone
        // hears again. It ends with the talk; an answer that sounded while it was folded is not opened to read.
        const heardFolded = foldedSpeech.current;
        const unfolds =
            (voice.state === 'speaking' && was !== 'speaking') ||
            voice.state === 'listening' ||
            (voice.state === 'window' && !!voice.heard) ||
            // A session listens on after each quiet: folded, it stays folded until it ends or you speak.
            (voice.state === 'quiet' && !voice.session);
        if (unfolds) {
            setFolded(false);
            foldedSpeech.current = false;
        }
        if (voice.state === 'listening' && was !== 'listening') {
            spoken.current = [];
            voiceless.current = undefined;
            setAnswered(null);
            setProblem(null);
        }
        if (voice.state === 'quiet' && (was === 'speaking' || was === 'thinking')) {
            const text = lastTurn.current.answer || answer;
            if (text && Date.now() - stoppedAt.current > 3000 && !heardFolded) {
                setAnswered({ you: lastTurn.current.you, text, until: Date.now() + readMs(text), voiceless: voiceless.current, request: lastTurn.current.request });
            }
            spoken.current = [];
        }
    }, [voice, notice, request?.answer, request?.text]);

    // Работы ленты «Сейчас»: что ждёт ответа и что кончилось.
    useEffect(() => {
        const abort = new AbortController();
        api.clientNowAs(STRIP_CLIENT, abort.signal)
            .then((view) => {
                const of = (id: string) => view.sections.find((section) => section.id === id)?.cards ?? [];
                // A ringing timer is the island's own (`voice.timers`), not a work's question.
                const asking = of('asking').filter((card) => card.from.kind !== 'timer');
                const done = of('done').filter((card) => card.state === 'done' || card.state === 'failed');
                const at = Date.now();
                for (const card of [...asking, ...done]) if (!seen.current.has(card.id)) seen.current.set(card.id, at);
                setCards({ asking, done });
                // Вопрос ушёл (ответили где угодно): его точки больше нет.
                setDotted((all) => new Set([...all].filter((id) => asking.some((card) => card.id === id))));
            })
            .catch(() => undefined);
        return () => abort.abort();
    }, [version]);

    // Имена систем работ: «Claude Code», «bb».
    useEffect(() => {
        api.workSystems()
            .then((view) => setSystems(new Map(view.systems.map((system) => [system.id, system.title]))))
            .catch(() => undefined);
    }, []);

    // The question opens on the island as if it came just now, whatever folded it.
    lookRef.current = (card) => {
        const at = Date.now();
        seen.current.set(card, at);
        setDotted((all) => new Set([...all].filter((id) => id !== card)));
        setIndex(Math.max(0, cards.asking.findIndex((one) => one.id === card)));
        setNow(at);
    };

    // The press is over (the ear answered and went quiet again, or never answered): later talks began by the key.
    if (voice.state === 'quiet' && pressedUntil <= now && before.current === 'quiet') talkFromIsland.current = false;
    const results = cards.done.filter((card) => !closed.has(card.id));
    // The computer's timers: one that rings holds the island; the soonest going one counts down on the line, by the
    // gateway's clock.
    const timers = voice.timers ?? [];
    const ringingTimer = timers.find((timer) => timer.ringing);
    const count = timerCount(timers, now + feed.skew) ?? undefined;
    const shown = stripShown({
        now,
        voice: voice.state,
        answeredUntil: answered?.until ?? 0,
        problemUntil: problem && problem.code !== 'voice' ? problem.until : 0,
        readyUntil,
        parked: !!voice.parked,
        questions: cards.asking.map((card) => ({ id: card.id, seenAt: seen.current.get(card.id) ?? now, dotted: dotted.has(card.id) })),
        results: results.map((card) => ({ id: card.id, updatedAt: card.updatedAt, seenAt: seen.current.get(card.id) ?? now })),
        hover,
        index,
        pressed: pressedUntil > now,
        folded,
        ringing: !!ringingTimer,
    });

    // «Экран» of the ready island: «Управление экраном» as the gateway says now, read again each time the island opens.
    // Where it is not set up yet, the button opens its settings page; a computer that cannot run it has no button.
    useTouch();
    const screenWork = useScreenWork();
    const touchOn = touchReady();
    const touchHas = touchOffered();
    useEffect(() => {
        if (shown.kind === 'ready') void readTouch();
    }, [shown.kind]);

    // Итог работы — из последнего сообщения агента, а не строка для голоса.
    const resultCard = shown.kind === 'result' ? results.find((card) => card.id === shown.id) : undefined;
    useEffect(() => {
        if (!resultCard || resultCard.from.kind !== 'work' || resultCard.from.id in summaries) return;
        const id = resultCard.from.id;
        api.work(id)
            .then((work) => setSummaries((all) => ({ ...all, [id]: work.result?.summary?.trim() || null })))
            .catch(() => setSummaries((all) => ({ ...all, [id]: null })));
    }, [resultCard?.id]);

    const key = keyLabel(talkKey());
    const stop = () => {
        stoppedAt.current = Date.now();
        void api.voiceStop().catch(() => undefined);
    };
    const hush = () => {
        setHushed(true);
        void api.voiceHush().catch(() => setHushed(false));
    };
    // «Стоп» of a ringing timer: what rings stops; the button waits for the channel to say so.
    const [stoppingTimers, setStoppingTimers] = useState(false);
    const stopTimers = () => {
        setStoppingTimers(true);
        void api
            .voiceTimersStop()
            .catch(() => undefined)
            .finally(() => setStoppingTimers(false));
    };
    const talk = () => {
        // The island goes straight on to the talk; if the ear does not answer in a few seconds, it folds.
        const at = Date.now();
        talkFromIsland.current = true;
        setPressedUntil(at + PRESSED_FOR_MS);
        setReadyUntil(0);
        setNow(at);
        void api.voicePress().catch(() => setPressedUntil(0));
    };
    // «Экран» (docs/plans/touch-voice.md): the session of «Управление экраном» — every phrase a command for the screen
    // until «хватит», a minute of quiet or the island's «Хватит».
    const screen = () => {
        const at = Date.now();
        talkFromIsland.current = true;
        setPressedUntil(at + PRESSED_FOR_MS);
        setReadyUntil(0);
        setNow(at);
        void api.touchListen().catch(() => setPressedUntil(0));
    };
    // In its first moments a session's «Хватит» does nothing: it may stand where «Экран» stood (continuous-talk.md, А1).
    const sessionSince = useRef(0);
    useEffect(() => {
        sessionSince.current = voice.session ? Date.now() : 0;
    }, [voice.session]);
    const enough = () => {
        if (Date.now() - sessionSince.current < ENOUGH_AFTER_MS) return;
        // «Разговор» ends whole in one press: the answer being thought or said stops with it, as the call's own end
        // (voice/call.ts). ScreenWave's session ends alone: what was said to it goes on.
        if (voice.session === 'talk') return stop();
        void api.touchListenStop().catch(() => undefined);
    };
    // Not set up yet (off, the model, a permission): «Настройки» → «Управление экраном» in DuoWave's window.
    const screenSettings = () => {
        setReadyUntil(0);
        setTappedUntil(0);
        void api.voicePanel({ place: 'settings:touch' }).catch(() => undefined);
    };
    // «Шаги» of a finished ScreenWave work: its card in the chat, where its steps are; no work known — its page.
    const screenSteps = (work?: string | null) => {
        if (!work) return screenSettings();
        setReadyUntil(0);
        setTappedUntil(0);
        void api.voicePanel({ work }).catch(() => undefined);
    };
    // «Стоп» of the island while ScreenWave acts: the work stops (`POST /api/v1/touch/stop`).
    const stopScreen = () => void api.stopTouch().catch(() => undefined);
    // A press that could not be done says why.
    const refused = (error: unknown) => ({ text: problemOf(error), wrong: true });
    // «Продолжить» and «Стоп» of a held ScreenWave work: the works' own acts, by the button (continuous-talk-b9.md, rule
    // 4); what DuoWave says to them stands on the island for a while, as `stopWork`'s does.
    const actOnHeld = (work: string, action: 'resume' | 'stop') => {
        setBusy(true);
        api.workDo(work, action)
            .then(({ said: text }) => ({ text }), refused)
            .then((came) => setSaid({ ...came, until: Date.now() + SAID_FOR_MS }))
            .finally(() => {
                setBusy(false);
                setVersion((n) => n + 1);
            });
    };
    // ScreenWave while it is not ready: its window of first steps in DuoWave's window (screenwave-look.md, decision 5).
    const screenSetup = () => {
        setReadyUntil(0);
        setTappedUntil(0);
        void api.voicePanel({ place: 'settings:touch-setup' }).catch(() => undefined);
    };
    // «Открыть DuoWave»: the island folds at once, DuoWave's window shows the talk; before, it stayed open over the
    // window for the 8 seconds of «готов слушать».
    const openDuoWave = () => {
        setReadyUntil(0);
        setTappedUntil(0);
        openPanel();
    };
    // «Открыть» у ответа с окном инструмента: окно DuoWave открывается в чате или проекте, где стоит окно.
    const openWindow = (place: string) => {
        setReadyUntil(0);
        setTappedUntil(0);
        void api.voicePanel({ place }).catch(() => undefined);
    };
    const windowOf = (request: string | undefined): (() => void) | undefined => {
        const place = request ? windows.get(request) : undefined;
        return place ? () => openWindow(place) : undefined;
    };

    const tap = (card: ClientCardView, button: CardButton) => {
        // A page of the account at DuoWave opens from DuoWave's window: this one is only a strip over the others.
        if (button.tap === 'account') return openWindow('settings:thinking');
        setBusy(true);
        api.clientTapAs(STRIP_CLIENT, card.id, button.tap, button.with)
            .then((tapped) => {
                // «Показать» и «Весь ответ»: окно DuoWave открывается в чате у карточки этого дела.
                if (tapped.open === 'panel') void api.voicePanel(card.from.kind === 'work' ? { work: card.from.id } : {}).catch(() => undefined);
                if (tapped.said) setSaid({ text: tapped.said, agent: agentOf(card, systems), until: Date.now() + SAID_FOR_MS });
                setVersion((n) => n + 1);
            })
            .catch((error) => setSaid({ ...refused(error), agent: agentOf(card, systems), until: Date.now() + SAID_FOR_MS }))
            .finally(() => setBusy(false));
    };

    // A work's question is left by the work's stop too, not only by an answer (17.12, the owner: «Ждёт вас» of «Управление
    // экраном» could not be left).
    const stopWork = (card: ClientCardView) => {
        if (card.from.kind !== 'work') return;
        setBusy(true);
        api.workDo(card.from.id, 'stop')
            .then(({ said: text }) => ({ text }), refused)
            .then((came) => setSaid({ ...came, agent: agentOf(card, systems), until: Date.now() + SAID_FOR_MS }))
            .finally(() => {
                setBusy(false);
                setVersion((n) => n + 1);
            });
    };

    // What a work's question asks to allow, as the island shows it: its words, the command, the sum.
    const questionRows = (card: ClientCardView): PillRow[] => {
        const question = typeof card.card.cap === 'string' ? card.card.cap : card.title;
        const rows: PillRow[] = [{ t: 'title', text: question }];
        if (question !== card.title) rows.push({ t: 'sub', text: card.title });
        if (typeof card.card.empty === 'string') rows.push({ t: 'sub', text: card.card.empty });
        for (const row of cardRows(card.card)) rows.push({ t: 'text', text: row });
        return rows;
    };
    const answerButtons = (card: ClientCardView): PillButton[] =>
        cardButtons(card.card).buttons.map((button) => ({
            label: button.label,
            tone: button.main ? ('lime' as const) : ('dark' as const),
            act: () => tap(card, button),
            disabled: busy,
        }));

    const more = (count: number) => (count > 0 ? { count, next: () => setIndex((n) => n + 1) } : undefined);

    // ScreenWave's work goes (it acts, asks, or a press of it is held): its island stands with «Стоп» over the voice's,
    // and the session's listening or a phrase by the key shows as its dots only (fixes 9 and 28 of
    // docs/plans/continuous-talk-b9-fixes.md: the island jumped between the question's amber and the session's blue, and
    // the session's «Хватит» stood where «Стоп» stands). Its question keeps its amber card.
    const screenGoes = !!screenWork && ['acting', 'waiting', 'held'].includes(screenWork.tone);
    const screenAsking =
        screenGoes && screenWork?.tone === 'waiting' ? cards.asking.find((card) => card.from.kind === 'work' && card.from.id === screenWork.work) : undefined;
    // Held, it stands over its own session's listening too (fix 30: the blue island hid «Продолжить» and «Стоп»); not over
    // «Разговор» or a phrase by the key, a work may stay held for hours.
    const screenPaused = screenWork?.tone === 'paused' && !!voice.session && voice.session !== 'talk';
    const voiceUnder = (screenGoes || screenPaused) && shown.kind === 'voice';
    const look: StripShown = voiceUnder ? (screenAsking ? { kind: 'question', id: screenAsking.id, more: 0 } : { kind: 'line' }) : shown;
    // Held, its grey edge gone (work.rs, `GREY_FOR`): the island folds into the pill with the pause's word, and opens
    // again with «Продолжить» and «Стоп» under the mouse (fix 29).
    const screenFolded = look.kind === 'line' && !!screenWork && screenWork.tone === 'paused' && !!screenWork.folded && !voiceUnder;

    // The dangerous question the island shows now: a yes by voice to it counts only while it does.
    let asks: ClientCardView | null = null;
    let view: PillView | null = null;
    if (said && said.until > now && look.kind !== 'voice') {
        // The press's words alone: «Готово» would say that the work is done (the hand check of 23.12: «Агент · готово»
        // over «Не разрешаю.», and the work went on).
        view = { agent: said.agent, face: said.agent ? undefined : said.wrong ? 'sad' : 'success', alert: said.wrong, rows: [{ t: 'text', text: said.text }] };
    } else if (look.kind === 'voice') {
        const talking = voice.state === 'quiet' ? { ...voice, state: 'listening' as const, level: 0 } : voice;
        view = voiceView(talking, notice ? '' : (request?.text ?? lastTurn.current.you), request?.answer?.trim() || spoken.current.join(' '), request?.steps, {
            key,
            ring: ring.current,
            lastAnswer: lastTurn.current.answer,
            hush,
            hushed,
            fromIsland: talkFromIsland.current,
            open: openDuoWave,
            window: windowOf(voice.request),
            enough,
            liveOver: problem && problem.until > now ? liveOver({ problem: problem.code, problemWhy: problem.why }) : undefined,
        });
        // It listens for the answer to a dangerous question: the question stands over the words heard.
        if (['listening', 'window', 'recognizing'].includes(talking.state)) {
            asks = askedAloud(cards.asking, (id) => seen.current.get(id) ?? now, (id) => dotted.has(id), now);
            if (asks) {
                const heard = view.rows.filter((row) => row.t === 'words' || row.t === 'sub');
                const own = view.rows.flatMap((row) => (row.t === 'buttons' ? row.items : []));
                view = { ...view, rows: [...questionRows(asks), ...heard, { t: 'buttons', items: [...answerButtons(asks), ...own] }] };
            }
        }
    } else if (look.kind === 'ringing' && ringingTimer) {
        view = {
            face: 'surprise',
            note: tr.voice.pillTimerRings,
            rows: [
                { t: 'title', text: timerTitle(ringingTimer) },
                { t: 'sub', text: tr.voice.pillTimeUp },
                { t: 'buttons', items: [{ label: tr.voice.pillStop, tone: 'stop', act: stopTimers, disabled: stoppingTimers }] },
            ],
        };
    } else if (look.kind === 'answered' && answered) {
        const rows: PillRow[] = [];
        if (answered.you) rows.push({ t: 'you', text: answered.you, language: voice.language });
        rows.push({ t: 'text', text: answered.text });
        const openThere = windowOf(answered.request);
        const buttons: PillButton[] = openThere ? [{ label: tr.voice.pillOpenWindow, tone: 'dark', act: openThere }] : [];
        if (answered.voiceless) {
            // A voice that was only late this time needs no settings.
            const { why } = answered.voiceless;
            rows.push({ t: 'sub', text: why ?? tr.voice.pillVoiceText });
            if (!why) buttons.push({ label: tr.voice.pillOpenSettings, act: openDuoWave });
        }
        if (buttons.length) rows.push({ t: 'buttons', items: buttons });
        view = { face: 'success', rows, open: openThere ?? openDuoWave };
    } else if (look.kind === 'problem' && problem) {
        view = problemView(problem.code, problem.why, () => setProblem(null));
    } else if (look.kind === 'ready') {
        const items: PillButton[] = [{ label: tr.voice.pillTalk, tone: 'lime', act: talk }];
        if (touchHas) items.push({ label: SCREEN_NAME, tone: 'screen', act: touchOn ? screen : screenSetup });
        items.push({ label: tr.voice.pillOpen, tone: 'dark', act: openDuoWave });
        view = {
            face: 'idle',
            rows: [
                { t: 'sub', text: tr.voice.pillReady(key) },
                { t: 'buttons', items },
            ],
            keycap: key,
            open: openDuoWave,
        };
    } else if (look.kind === 'parked' && voice.parked) {
        view = {
            face: 'tender',
            rows: [
                { t: 'text', text: `…${voice.parked}` },
                { t: 'sub', text: tr.voice.pillParked(key) },
            ],
            open: openPanel,
            close: stop,
        };
    } else if (look.kind === 'question') {
        const card = cards.asking.find((one) => one.id === look.id);
        if (card) {
            asks = card;
            const rows = questionRows(card);
            const items = answerButtons(card);
            if (cardButtons(card.card).moreChoices) items.push({ label: tr.voice.pillMoreInPanel, tone: 'dark', act: openPanel, disabled: false });
            // A question of ScreenWave's work (that work waits on it): amber, its own mark. A held work asks nothing: its
            // pause stands on the island's line, below.
            const screenAsks = card.from.kind === 'work' && screenWork && screenWork.work === card.from.id && ['waiting', 'held'].includes(screenWork.tone) ? screenWork : null;
            if (card.from.kind === 'work' && !card.watched) items.push({ label: tr.voice.pillStop, tone: 'stop', act: () => stopWork(card), disabled: busy });
            if (items.length) rows.push({ t: 'buttons', items });
            const agent = agentOf(card, systems);
            view = {
                agent,
                face: agent ? undefined : 'surprise',
                screen: screenAsks ? 'wait' : undefined,
                status: screenAsks?.tone,
                note: tr.voice.pillWaits,
                rows,
                close: () => setDotted((all) => new Set(all).add(card.id)),
                more: more(look.more),
            };
        }
    } else if (look.kind === 'result' && resultCard) {
        const failed = resultCard.state === 'failed';
        const summary = resultCard.from.kind === 'work' ? summaries[resultCard.from.id] : null;
        const rows: PillRow[] = [{ t: 'title', text: resultCard.title }];
        if (summary) rows.push({ t: 'sub', text: summary });
        const { buttons } = cardButtons(resultCard.card);
        if (buttons.length) {
            rows.push({
                t: 'buttons',
                items: buttons.map((button) => ({ label: button.label, tone: 'dark' as const, act: () => tap(resultCard, button), disabled: busy })),
            });
        }
        const agent = agentOf(resultCard, systems);
        const ago = minutesAgo(resultCard.updatedAt, now);
        view = {
            agent,
            face: agent ? undefined : failed ? 'sad' : 'success',
            alert: failed,
            check: failed ? undefined : `${tr.voice.pillDone} · ${ago ? tr.voice.pillMinutes(ago) : tr.voice.pillJustNow}`,
            note: failed ? tr.voice.pillFailed : undefined,
            rows,
            close: () => setClosed((all) => new Set(all).add(resultCard.id)),
            more: more(look.more),
        };
    }

    // ScreenWave acts (strip.rs, `duowave-touch`; docs/plans/screenwave-look.md, decision 2): its mark and the step on
    // top, the command and what is being done below, «Стоп» at the right end, the only place the island takes the mouse
    // while the work acts (strip.rs, `STOP_ROOM`); Escape twice stops it too. Done: the lime check and «Шаги». Held —
    // by a «стоп», the planner or the person's mouse, one pause (work.rs, `idle_look`) —: grey, «Продолжить» goes on
    // from its next step and «Стоп» ends it, as the works' own buttons do.
    if (look.kind === 'line' && screenWork && !(screenFolded && !hover)) {
        const ended = screenWork.tone === 'done' || screenWork.tone === 'failed';
        const held = screenWork.tone === 'paused' && screenWork.work ? screenWork.work : null;
        // How far it is by its plan (the owner's choice of 21.12): «шаг 2 из 4», held «сделано 2 из 4» as the voice says
        // it; the limit only at its edge, «осталось шагов: 3».
        const { done, of, left } = screenWork;
        const planned = done != null && of ? (held ? tr.voice.pillScreenDone(done, of) : tr.voice.pillScreenStep(Math.min(done + 1, of), of)) : undefined;
        const edge = left && !held ? tr.voice.pillScreenLeft(left) : undefined;
        const step = [planned, edge].filter(Boolean).join(' · ') || undefined;
        const rows: PillRow[] = [];
        if (screenWork.command) rows.push({ t: 'title', text: screenWork.command });
        if (screenWork.line) rows.push({ t: 'sub', text: screenWork.line });
        rows.push({
            t: 'buttons',
            items: ended
                ? [{ label: tr.voice.pillScreenSteps, tone: 'dark', act: () => screenSteps(screenWork.work) }]
                : held
                  ? [
                        { label: tr.hub.resume, tone: 'lime', act: () => actOnHeld(held, 'resume'), disabled: busy },
                        { label: tr.voice.pillStop, tone: 'stop', act: () => actOnHeld(held, 'stop'), disabled: busy },
                    ]
                  : [{ label: tr.voice.pillStop, tone: 'stop', act: stopScreen }],
        });
        view = {
            screen: screenWork.tone === 'done' ? 'done' : screenWork.tone === 'paused' ? 'pause' : ['waiting', 'held'].includes(screenWork.tone) ? 'wait' : 'act',
            alert: screenWork.tone === 'failed',
            check: screenWork.tone === 'done' ? tr.voice.pillDone : undefined,
            note: ended ? undefined : step,
            status: ended ? undefined : screenWork.tone,
            rows,
        };
    }
    if (view && voiceUnder) view = { ...view, dots: true };

    // A speaker of the home hears (the setting «Показывать, что слышит колонка», off by default): while the computer's
    // own ear is quiet and nothing of its own is open, the island shows the speaker's words and answer. Only a look: no
    // buttons, the speaker is not stopped from here.
    const speaker = speakerOnStrip && voice.state === 'quiet' && (shown.kind === 'line' || shown.kind === 'ready') ? speakerTurn(feed.requests, now) : null;
    if (speaker) {
        const rows: PillRow[] = [];
        const hears = speaker.phone ? tr.voice.pillPhoneHears : tr.voice.pillSpeakerHears;
        if (speaker.phase === 'listen') rows.push(speaker.you ? { t: 'words', text: speaker.you } : { t: 'sub', text: hears });
        else if (speaker.you) rows.push({ t: 'you', text: speaker.you });
        if ((speaker.phase === 'speak' || speaker.phase === 'answered') && speaker.answer) rows.push({ t: 'text', text: speaker.answer });
        if (!rows.length) rows.push({ t: 'sub', text: hears });
        view = {
            face: speaker.phase === 'listen' ? 'listen' : speaker.phase === 'think' ? 'think' : speaker.phase === 'speak' ? 'speak' : 'success',
            dots: speaker.phase === 'think',
            wave: speaker.phase === 'speak',
            note: speaker.phone ? tr.voice.pillPhone : tr.voice.pillSpeaker,
            rows,
            open: openDuoWave,
        };
    }

    // Пока впереди окно DuoWave, остров над доком там; здесь только линия — если на неё не нажали только что. Вопрос
    // работы тогда огонёк на линии. A ringing timer is not the dock's: its island stays over the window too.
    const onlyLine = front && tappedUntil <= now && shown.kind !== 'ringing';
    if (onlyLine) view = null;
    // Whole: nothing of it is behind «Показать», cut off, or under a scroll.
    const root = useRef<HTMLDivElement>(null);
    const [clipped, setClipped] = useState(false);
    useEffect(() => {
        const rows = [...(root.current?.querySelectorAll<HTMLElement>('.vpill-title, .vpill-text, .vpill-sub') ?? [])];
        setClipped(rows.some((row) => row.scrollHeight > row.clientHeight + 1 || row.scrollWidth > row.clientWidth + 1));
    });
    const asked = view && asks && !speaker ? asks : null;
    const hidden = !!asked && cardButtons(asked.card).buttons.some((button) => button.tap === 'panel');
    useAsksShown('strip', asked && askedOf(asked.card), !clipped && !hidden);
    const waiting = shown.kind === 'line' ? shown.waiting : onlyLine ? cards.asking[0]?.id : undefined;
    // Нажатие на линию: ждущий вопрос работы разворачивается, иначе остров «готов слушать». A talk folded by a click
    // beside opens again first: it is what goes on.
    const tapLine = () => {
        if (folded) {
            setFolded(false);
            foldedSpeech.current = false;
        } else if (waiting) {
            seen.current.set(waiting, Date.now());
            setDotted((all) => {
                const next = new Set(all);
                next.delete(waiting);
                return next;
            });
        } else {
            setReadyUntil(Date.now() + READY_FOR_MS);
        }
        setTappedUntil(Date.now() + READY_FOR_MS);
        setNow(Date.now());
    };

    // Мышь ушла (по слову приложения или самой страницы): ответ ещё пару секунд дочитать.
    const over = useRef(hover);
    useEffect(() => {
        if (over.current && !hover) setAnswered((was) => (was ? { ...was, until: Math.max(was.until, Date.now() + 2000) } : was));
        over.current = hover;
    }, [hover]);

    // Сколько места в окне: остров его не перерастает (окно у выреза одного размера, strip.rs).
    const [viewport, setViewport] = useState({ width: window.innerWidth, height: window.innerHeight });
    useEffect(() => {
        const resized = () => setViewport({ width: window.innerWidth, height: window.innerHeight });
        window.addEventListener('resize', resized);
        return () => window.removeEventListener('resize', resized);
    }, []);
    // The count stands in the capsule's right wing while no work's light takes it; a timer's first, then a folded
    // pause's word.
    const pauseMark = screenFolded ? screenWork?.line || undefined : undefined;
    const lineCount = waiting ? undefined : (count ?? pauseMark);
    const restBox = lineBox(notch, !!waiting, hover, key, lineCount);
    const room = {
        width: viewport.width - 2 * LINE_SHADOW.side - (view?.more ? 2 * PILL_MORE_ROOM : 0),
        height: viewport.height - (view ? islandTop(notch) : restBox.top) - LINE_SHADOW.bottom,
    };

    // Рамка для приложения (где остров ловит мышь): до замера — по прикидке, после — как есть.
    const [measured, setMeasured] = useState<{ width: number; height: number } | null>(null);
    const shape = view ? `${view.rows.length}:${view.rows.map((row) => row.t).join(',')}:${!!view.more}` : `line:${!!waiting}`;
    useEffect(() => setMeasured(null), [shape]);
    const fit: StripFit = (() => {
        if (!view) {
            // Мышь — сразу по капсуле под мышью (она подрастает внутри этой рамки) и только в строке меню: ниже неё
            // окно мышь не ловит, вкладки под ним нажимаются (04.12).
            const rest = lineFit(notch, !!waiting, key, lineCount);
            return { width: rest.width, height: rest.height, shown: true, open: false };
        }
        const width = measured?.width || pillWidth(view, notch);
        const height = measured?.height || pillHeightGuess(view, notch);
        const moreRoom = view.more ? 2 * PILL_MORE_ROOM : 0;
        return { width: width + 2 * SHADOW.side + moreRoom, height: islandTop(notch) + height + SHADOW.bottom, shown: true, open: true };
    })();
    useFitPost(fit);

    // A work of «Управление экраном» began to act (strip.rs, `duowave-strip-fold`): the island folds once and stops
    // nothing. A talk goes on (folded while it thinks or speaks, open while it listens: the key was pressed for it).
    const foldRef = useRef<() => void>(() => undefined);
    foldRef.current = () => {
        if (shown.kind === 'voice') {
            if (voice.state !== 'listening') {
                foldedSpeech.current = voice.state === 'speaking';
                setFolded(true);
            }
        } else if (shown.kind !== 'parked' && shown.kind !== 'ringing') dismissRef.current();
    };

    // Escape и щелчок мимо острова (28.11, владелец): приложение ловит их, пока остров раскрыт, и говорит странице
    // событием `duowave-strip-close`. Сворачивает так же, как крестик того, что видно: разговор останавливается, ответ
    // и сбой уходят, вопрос работы становится огоньком на капсуле, итог закрывается. While the computer thinks or
    // speaks, the talk is not stopped (owner 04.12): the island only folds, and its answer opens it again by itself.
    // While it listens, the microphone stops, as before. A ringing timer stays: only its «Стоп» (or one said) stops it,
    // not a stray click.
    const dismissRef = useRef<() => void>(() => undefined);
    dismissRef.current = () => {
        setSaid(null);
        setTappedUntil(0);
        // A session goes on too: a click beside (or a click of its own command) only folds the island.
        const goesOn = voice.state === 'recognizing' || voice.state === 'thinking' || voice.state === 'speaking' || !!voice.session;
        if (shown.kind === 'voice' && goesOn) {
            foldedSpeech.current = voice.state === 'speaking';
            setFolded(true);
        } else if (shown.kind === 'voice' || shown.kind === 'parked') stop();
        else if (shown.kind === 'answered') setAnswered(null);
        else if (shown.kind === 'problem') setProblem(null);
        else if (shown.kind === 'ready') setReadyUntil(0);
        else if (shown.kind === 'question') setDotted((all) => new Set(all).add(shown.id));
        else if (shown.kind === 'result') setClosed((all) => new Set(all).add(shown.id));
    };
    useEffect(() => {
        const close = () => dismissRef.current();
        const fold = () => foldRef.current();
        window.addEventListener('duowave-strip-close', close);
        window.addEventListener('duowave-strip-fold', fold);
        return () => {
            window.removeEventListener('duowave-strip-close', close);
            window.removeEventListener('duowave-strip-fold', fold);
        };
    }, []);

    // A folded talk: DuoWave's mark in the left wing thinks or speaks on, so the answer is seen to be coming.
    const foldedFace: PillFace | undefined = !folded
        ? undefined
        : voice.state === 'speaking'
          ? 'speak'
          : voice.state === 'thinking' || voice.state === 'recognizing'
            ? 'think'
            : undefined;

    return (
        <div class="strip-root" ref={root}>
            <Pill
                view={view}
                place="notch"
                notch={notch}
                line={{
                    waiting: !!waiting,
                    live: voice.state !== 'quiet',
                    face: foldedFace,
                    hint: key,
                    count: lineCount,
                    countLabel: count ? tr.voice.pillTimerLeft(count) : pauseMark,
                    tap: tapLine,
                }}
                hovered={hover}
                room={room}
                onSize={(width, height) => setMeasured({ width, height })}
                onHover={setPointer}
            />
        </div>
    );
}

/**
 * Рамка пилюли — приложению, только когда она поменялась. The window no longer follows it (strip.rs: one size, the
 * island springs inside it): the app takes the mouse only over this box and lets it through everywhere else, so the
 * box goes at once, growing or shrinking. Before, the window was resized to it after a round trip through the
 * gateway, the island waited for that, and WebKit drew the new size a frame late: the jerk and the flicker (01.12).
 */
function useFitPost(fit: StripFit) {
    const last = useRef<StripFit>({ width: 0, height: 0, shown: false, open: false });
    const width = Math.ceil(fit.width);
    const height = Math.ceil(fit.height);
    const open = !!fit.open;
    useEffect(() => {
        const next: StripFit = { width, height, shown: fit.shown, open };
        const was = last.current;
        if (next.shown === was.shown && next.open === was.open && next.width === was.width && next.height === was.height) return;
        last.current = next;
        void api.voiceStrip(next).catch(quiet);
    }, [width, height, fit.shown, open]);
}

/** A timer on the island: its own name, else how long it was set for («Таймер на 3:00»). */
function timerTitle(timer: TimerView): string {
    return timer.name ? timer.name[0].toUpperCase() + timer.name.slice(1) : tr.voice.pillTimerFor(timerClock(timer.seconds));
}

/** Разговор с ухом: что видно в острове на каждом его шаге. */
function voiceView(
    voice: Voice,
    you: string,
    answer: string,
    steps: Parameters<typeof thinkPlace>[0],
    ctx: {
        key: string;
        ring: number;
        lastAnswer: string;
        hush: () => void;
        hushed: boolean;
        fromIsland: boolean;
        open: () => void;
        /** Ответ с окном инструмента: «Открыть» рядом со «Стоп». */
        window?: () => void;
        /** «Хватит» сессии «Управления экраном». */
        enough: () => void;
        /** The live model's line is over a moment ago, and the call goes on: what to say of it. */
        liveOver?: string;
    },
): PillView {
    const openPanel = ctx.open;
    const words = (text: string): PillRow => ({ t: 'words', text, language: voice.language });
    // A session of «Управление экраном» (docs/plans/touch-voice.md) or «Разговор» (the channel's `talk`,
    // docs/plans/continuous-talk-b.md, Б2): its name over the island, and while it listens a line and its «Хватит».
    if (voice.session) {
        const talk = voice.session === 'talk';
        const listens = voice.state === 'listening' || (voice.state === 'window' && voice.why === 'session');
        // Between phrases: where the last one went (continuous-talk.md, А4) and the answer shown, not said (А5).
        const went =
            voice.went === 'added'
                ? tr.voice.pillWentAdded(you)
                : voice.went === 'queued'
                  ? tr.voice.pillWentQueued(you)
                  : voice.went === 'stopped'
                    ? tr.voice.pillWentStopped
                    : '';
        const before: PillRow[] = [];
        // The live model's line broke in the middle of the call, or never opened: another voice answers from now on.
        if (ctx.liveOver) before.push({ t: 'sub', text: ctx.liveOver });
        if (went) before.push({ t: 'sub', text: went });
        if (voice.shown) before.push({ t: 'text', text: voice.shown });
        const view: PillView = listens
            ? {
                  face: 'listen',
                  level: voice.level,
                  rows: [
                      ...(voice.heard
                          ? [words(voice.heard)]
                          : before.length
                            ? before
                            : [{ t: 'sub' as const, text: talk ? tr.voice.pillSpeakNow : tr.voice.pillScreenSay }]),
                      { t: 'buttons', items: [{ label: tr.voice.pillScreenEnough, tone: 'stop', act: ctx.enough }] },
                  ],
                  open: openPanel,
              }
            : voiceView({ ...voice, session: undefined }, you, answer, steps, ctx);
        // «Разговор» keeps the voice's own look; ScreenWave's session listens in its blue (screenwave-look.md, decision 2).
        const name = voice.live ? tr.voice.pillTalkLive(voice.live) : tr.voice.pillTalkNote;
        return { ...view, screen: talk ? undefined : 'listen', note: talk ? name : tr.voice.pillScreenNote };
    }
    switch (voice.state) {
        case 'listening': {
            // Opened from the island's «Говорить», it keeps its rows: a line until your words come, not the bare top.
            const rows: PillRow[] = voice.heard ? [words(voice.heard)] : ctx.fromIsland ? [{ t: 'sub', text: tr.voice.pillSpeakNow }] : [];
            return { face: 'listen', level: voice.level, rows, open: openPanel };
        }
        case 'window': {
            const rows: PillRow[] = [];
            if (voice.heard) rows.push(words(voice.heard));
            else if (voice.why === 'barge') rows.push({ t: 'sub', text: tr.voice.pillBarge });
            else {
                if (ctx.lastAnswer) rows.push({ t: 'text', text: ctx.lastAnswer });
                rows.push({ t: 'sub', text: tr.voice.pillAnswerNow });
            }
            return { face: 'listen', ring: ctx.ring || voice.wait || 6, rows, open: openPanel };
        }
        case 'recognizing':
            return { face: 'think', dots: true, rows: voice.heard ? [words(voice.heard)] : [], open: openPanel };
        case 'thinking': {
            const place = thinkPlace(steps);
            const rows: PillRow[] = [];
            if (you) rows.push({ t: 'you', text: you, language: voice.language });
            if (place?.tool) rows.push({ t: 'sub', text: tr.voice.looking(place.tool.name) });
            // Where it thinks is a mark beside the dots; the words and the model are the hover's (the owner's choice of 16.12).
            const said = place && (place.out ? tr.voice.pillThinksOut : tr.voice.pillThinksHome);
            const where = place && said ? { out: place.out, label: place.model ? `${said} · ${place.model}` : said } : undefined;
            return { face: 'think', dots: true, where, rows, open: openPanel };
        }
        case 'speaking': {
            const parts = splitAnswer(answer, voice.saying);
            const rows: PillRow[] = [];
            if (you) rows.push({ t: 'you', text: you, language: voice.language });
            if (parts.said || parts.now || parts.next) rows.push({ t: 'answer', ...parts });
            const items: PillButton[] = [{ label: tr.voice.pillStop, tone: 'stop', act: ctx.hush, disabled: ctx.hushed }];
            if (ctx.window) items.push({ label: tr.voice.pillOpenWindow, tone: 'dark', act: ctx.window });
            rows.push({ t: 'buttons', items, note: tr.voice.pillInterrupt(ctx.key) });
            return { face: 'speak', wave: true, rows, open: openPanel };
        }
        case 'quiet':
            return { face: 'idle', rows: [] };
    }
}

/** Сбой уха: что сломалось и кнопка, которая это чинит. */
function problemView(problem: NonNullable<Voice['problem']>, why: string | undefined, dismiss: () => void): PillView {
    const later = { label: tr.voice.pillLater, tone: 'dark' as const, act: dismiss };
    const fix = (label: string, act: () => void) => ({ label, tone: 'lime' as const, act });
    const lines: Record<Exclude<typeof problem, 'voice'>, [string, string, ReturnType<typeof fix>]> = {
        mic: [
            tr.voice.pillMicTitle,
            tr.voice.pillMicText,
            fix(tr.voice.pillMicButton, () => void api.openPermission('microphone', true).catch(() => openPanel())),
        ],
        hearing: [tr.voice.pillHearingTitle, tr.voice.pillHearingText, fix(tr.voice.pillOpenSettings, openPanel)],
        silent: [tr.voice.pillSilentTitle, tr.voice.pillSilentText, fix(tr.voice.pillOpenSettings, openPanel)],
        thinking: [tr.voice.pillThinkingTitle, tr.voice.pillThinkingText, fix(tr.voice.pillOpen, openPanel)],
        live: [tr.voice.pillLiveTitle, why ?? tr.voice.pillLiveText, fix(tr.voice.pillOpenSettings, openPanel)],
        no_live: [tr.voice.pillNoLiveTitle, why ?? tr.voice.pillLiveText, fix(tr.voice.pillOpenSettings, openPanel)],
    };
    const [title, text, button] = lines[problem === 'voice' ? 'thinking' : problem];
    return {
        face: 'sad',
        alert: true,
        rows: [
            { t: 'title', text: title },
            { t: 'sub', text },
            { t: 'buttons', items: [button, later] },
        ],
        close: dismiss,
    };
}

/** What «Управление экраном» does now, as the app tells the page (strip.rs, `touch_status`). */
interface ScreenWork {
    /** The work's command as it was said (ScreenWave's second line). */
    command?: string | null;
    /** The work's id: «Шаги» opens its card. */
    work?: string | null;
    tone: 'acting' | 'waiting' | 'paused' | 'held' | 'done' | 'failed';
    line: string;
    /** Its plan's entries done and all of them, two or more (work.rs, `Count`); none — no number. */
    done: number | null;
    of: number | null;
    /** The acts left at its limit's edge, three or fewer. */
    left: number | null;
    /** Held, its grey edge gone (work.rs, `GREY_FOR`): the island folds into the pill until the mouse points at it. */
    folded?: boolean;
}

declare global {
    interface Window {
        __duowaveTouch?: ScreenWork | null;
    }
}

function useScreenWork(): ScreenWork | null {
    const [work, setWork] = useState<ScreenWork | null>(window.__duowaveTouch ?? null);
    useEffect(() => {
        const heard = () => setWork(window.__duowaveTouch ?? null);
        window.addEventListener('duowave-touch', heard);
        return () => window.removeEventListener('duowave-touch', heard);
    }, []);
    return work;
}
