// Первые шаги → «Кто отвечает на колонке?» — доски Answer / AnswerOnly холста «Онбординг» 1:1 (на узком — одной
// колонкой, как PhoneAnswer). Режимы «Как раньше · Вместе · Своё» — тот же режим колонки, что переключатель на столе
// (api.mode / api.setMode; DuoWave уже на колонке — через проход помощника к её шлюзу). «Чей ИИ отвечает» — те же
// вызовы, что у «Мышления» (screens/brain.tsx): добавить провайдера, войти через DuoWave или OpenRouter, ключ, модель на
// компьютере, проверить и выбрать. DuoWave первым, с тихой ссылкой «Есть код приглашения?», как на шаге «Кто думает»
// пути компьютера (onb/brain.tsx; замечание 19 после 0.18.2: по пути через колонку код было негде ввести). DuoWave уже
// на колонке — вход, ключ и код уходят к ней (у «Только колонка» отсюда предупреждение доски про SSH); модель на
// компьютере остаётся у компьютера.
// Пока колонка перезагружается после «Дальше, не ждать», здесь видно, пришла ли она (onb/speaker.tsx). Пока DuoWave
// переезжает на колонку, шаг ждёт: вход, код и режим легли бы на этот компьютер, а не к хабу. Хаб перезапускается после
// переноса (около 40 с) — запросы к нему ждут его самого (api.hubCall): ни очереди, ни копии, строка «подождите».

import { useEffect, useRef, useState } from 'preact/hooks';

import {
    BrainPick,
    BrainView,
    ModeView,
    PanelMode,
    ProviderCheck,
    ProviderInput,
    ProviderPreset,
    ProviderView,
    SignInStart,
    SignInStatus,
    api,
    can,
    hubCall,
    problemOf,
    stationCall,
} from '../../api';
import { tr } from '../../i18n';
import { inviteCode } from '../../invite-code';
import { usePanel } from '../../shell/context';
import { NoArrival, linkActive, restoreLink, useSpeakerLink } from './speaker';
import { useOnboarding, useStepNav } from './nav';
import { pageOnPress } from '../../ui/open-page';
import { Button, Input } from '../../kit/parts';
import { Said } from './brain';
import { advisedOf, picksFor } from '../brain-connect';
import { ownSignInShown, useOwnSignIn } from './own-sign-in';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-connect.css';

/** Куда идут вызовы: шлюз этого пульта или шлюз колонки через проход помощника (`/station/<колонка>/…`). */
interface Gate {
    mode: () => Promise<ModeView>;
    setMode: (mode: PanelMode) => Promise<ModeView>;
    brain: () => Promise<BrainView>;
    addProvider: (input: ProviderInput) => Promise<ProviderView>;
    updateProvider: (id: string, input: ProviderInput) => Promise<ProviderView>;
    removeProvider: (id: string) => Promise<void>;
    checkProvider: (id: string, model?: string) => Promise<ProviderCheck>;
    signInProvider: (id: string) => Promise<SignInStart>;
    signInStatus: (id: string) => Promise<SignInStatus>;
    completeSignIn: (id: string, text: string) => Promise<{ title: string }>;
    chooseBrain: (choice: { fast?: BrainPick | null; smart?: BrainPick | null }) => Promise<BrainView>;
    /** Код приглашения DuoWave: шлюз приложит его к следующему входу DuoWave; null — забыть. */
    setInvite: (code: string | null) => Promise<BrainView>;
}

const direct: Gate = {
    mode: () => api.mode(),
    setMode: (mode) => api.setMode(mode),
    brain: () => api.brain(),
    addProvider: (input) => api.addProvider(input),
    updateProvider: (id, input) => api.updateProvider(id, input),
    removeProvider: (id) => api.removeProvider(id),
    checkProvider: (id, model) => api.checkProvider(id, model),
    signInProvider: (id) => api.signInProvider(id),
    signInStatus: (id) => api.signInStatus(id),
    completeSignIn: (id, text) => api.completeSignIn(id, text),
    chooseBrain: (choice) => api.chooseBrain(choice),
    setInvite: (code) => api.setInvite(code),
};

/**
 * Шлюз колонки через проход помощника. Каждый вызов ждёт сам хаб (hubCall): пока он перезапускается, правка не ложится
 * в очередь компьютера, а ответ — всегда хаба, не слова «правка сохранена» и не копия (24.11: «Применить» у кода
 * приглашения отдавало шагу эти слова вместо мозга — шаг падал, а провайдер без id давал `providers/undefined/signin`).
 * `waiting` — ждём хаб: шаг говорит «колонка перезапускается, подождите».
 */
function viaStation(key: string, waiting?: (on: boolean) => void, signal?: AbortSignal): Gate {
    const enc = encodeURIComponent;
    const hub = <T,>(method: string, path: string, body?: unknown) => hubCall<T>(key, method, path, body, waiting, signal);
    return {
        mode: () => hub<ModeView>('GET', '/api/v1/station/mode'),
        setMode: (mode) => hub<ModeView>('POST', '/api/v1/station/mode', { mode }),
        brain: () => hub<BrainView>('GET', '/api/v1/brain'),
        addProvider: (input) => hub<ProviderView>('POST', '/api/v1/brain/providers', input),
        updateProvider: (id, input) => hub<ProviderView>('PATCH', `/api/v1/brain/providers/${enc(id)}`, input),
        removeProvider: (id) => hub<void>('DELETE', `/api/v1/brain/providers/${enc(id)}`),
        checkProvider: (id, model) => hub<ProviderCheck>('POST', `/api/v1/brain/providers/${enc(id)}/check`, model ? { model } : {}),
        signInProvider: (id) => hub<SignInStart>('POST', `/api/v1/brain/providers/${enc(id)}/signin`),
        // Опрос входа раз в 2 с — сам себе повтор: не ждёт, мигнувшая связь — следующий раз.
        signInStatus: (id) => stationCall<SignInStatus>(key, 'GET', `/api/v1/oauth/${enc(id)}`),
        completeSignIn: (id, text) => hub<{ title: string }>('POST', '/api/v1/oauth/complete', { id, text }),
        chooseBrain: (choice) => hub<BrainView>('PUT', '/api/v1/brain/choice', choice),
        setInvite: (code) => hub<BrainView>('PUT', '/api/v1/brain/invite', { code }),
    };
}

const MODES: PanelMode[] = ['relay', 'gateway', 'own'];

type ModelPath = 'duowave' | 'openrouter' | 'key' | 'local';
/** Пути, где вход — на странице сервиса. */
type SignInPath = 'duowave' | 'openrouter';
const DUOWAVE = 'duowave';

/**
 * Сервис по виду ключа (как у шага «Кто думает»): sk-ant- — Anthropic, sk-or- — OpenRouter, sk- и 32 шестнадцатеричных
 * знака — DeepSeek, прочие sk- — OpenAI, AIza — Gemini, gsk_ — Groq, AQVN — Yandex Cloud. Не узнали — null.
 */
function keyService(raw: string): string | null {
    const key = raw.trim();
    if (/^sk-ant-/.test(key)) return 'claude';
    if (/^sk-or-/.test(key)) return 'openrouter';
    if (/^sk-[0-9a-f]{32}$/.test(key)) return 'deepseek';
    if (/^sk-/.test(key)) return 'openai';
    if (/^AIza/.test(key)) return 'gemini';
    if (/^gsk_/.test(key)) return 'groq';
    if (/^AQVN/.test(key)) return 'yandexgpt';
    return null;
}

/** Какой путь у провайдера: вход DuoWave или OpenRouter, модель на компьютере или свой ключ. */
function pathOf(provider: ProviderView | undefined): ModelPath | null {
    if (!provider) return null;
    if (provider.preset === DUOWAVE) return 'duowave';
    if (provider.preset === 'openrouter') return 'openrouter';
    return provider.local ? 'local' : 'key';
}

const IconWarn = () => (
    <svg class="ico ico-sm" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M12 7v6M12 16.5v.5" />
    </svg>
);

/** Шаг «Кто отвечает» первых шагов: доска Answer (flow = station) или AnswerOnly (flow = only). */
export function AnswerStep() {
    const t = tr.onbConnect;
    const { choice, leave } = useOnboarding();
    const only = choice === 'station';
    const panel = usePanel();
    const live = useSpeakerLink();
    // DuoWave уже на колонке — пульт стал помощником: режим и мозг (вход, ключ) — настройки колонки, они переехали с
    // DuoWave и живут там (gateway/src/placement/routes.rs, SETTINGS_PATHS). Модель на этом компьютере (Ollama, LM
    // Studio) остаётся в его «Мозге»: колонка берёт её у помощника (gateway/src/home_server/serve.rs).
    const stationKey = panel.role.role === 'helper' ? panel.role.station?.key : undefined;
    /** Ждём хаб на колонке: он перезапускается после переноса. */
    const [hubWait, setHubWait] = useState(false);
    const modeGate = stationKey ? viaStation(stationKey, setHubWait) : direct;
    const modelGate = modeGate;
    const localGate = only && stationKey ? modelGate : direct;
    // DuoWave переезжает на колонку, а пульт ещё не помощник: шлюз этого компьютера скоро отдаст дом колонке, и вход,
    // код или режим, сделанные здесь, легли бы не туда. Шаг ждёт конца переезда — потом всё идёт хабу.
    const held = !stationKey && !!live?.to && (linkActive(live) || (live.phase === 'done' && live.moveError === undefined));
    const mayPick = can('station.mode');
    const mayModel = can('connectors.manage') && can('models.manage');

    const [mode, setMode] = useState(1);
    const [current, setCurrent] = useState<PanelMode | null>(null);
    /**
     * The hub stands in this mode by itself (its Turbo went: «Своё» → «Вместе»), and goes back by itself when the Turbo
     * returns. A person who picks the same mode here makes it theirs, or the hub leaves it later (06.12: «Алиса + ваш
     * ИИ» picked on a Turbo, the hub back in «Своё» at the Turbo's return).
     */
    const [auto, setAuto] = useState(false);
    const [view, setView] = useState<BrainView | null>(null);
    const [path, setPath] = useState<ModelPath>(ownSignInShown() ? 'duowave' : 'openrouter');
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null);
    const [keyOpen, setKeyOpen] = useState(false);
    const [key, setKey] = useState('');
    const [service, setService] = useState('');
    /** Адрес своего сервиса и поля, что просит провайдер (ID каталога у YandexGPT): как в окне «Добавить провайдера». */
    const [url, setUrl] = useState('');
    const [extra, setExtra] = useState<Record<string, string>>({});
    /** Модель своего сервиса — если он сам моделей не называет (Anthropic-совместимый адрес часто так). */
    const [model, setModel] = useState('');
    /** Вход идёт: его начало, провайдер и имя сервиса для строк («Откройте DuoWave…»). */
    const [signin, setSignin] = useState<{ start: SignInStart; provider: string; service: string } | null>(null);
    const [pasted, setPasted] = useState('');
    /** «Не вернулось само?» pressed: the field for a code or an address shows. */
    const [manual, setManual] = useState(false);
    /** «Есть код приглашения?» pressed: the invite field shows. */
    const [inviteOpen, setInviteOpen] = useState(false);
    /** Что вписано в поле кода приглашения. */
    const [inviteDraft, setInviteDraft] = useState('');
    const [restoring, setRestoring] = useState(false);
    const picked = useRef(false);

    // Что сейчас: режим колонки и выбранная модель. Режим «Как раньше» — сразу советуем «Вместе», как доска.
    useEffect(() => {
        let alive = true;
        const stop = new AbortController();
        const gate = stationKey ? viaStation(stationKey, (on) => alive && setHubWait(on), stop.signal) : direct;
        gate
            .mode()
            .then((view) => {
                if (!alive) return;
                setCurrent(view.mode);
                setAuto(view.by === 'auto');
                if (!picked.current && view.mode !== 'relay' && !(only && view.mode === 'own')) setMode(MODES.indexOf(view.mode));
            })
            .catch(() => undefined);
        gate
            .brain()
            .then((fresh) => {
                if (!alive) return;
                setView(fresh);
                const chosen = pathOf(fresh.providers.find((provider) => provider.id === fresh.choice.fast?.provider));
                if (chosen && (chosen !== 'local' || !only)) setPath(chosen);
                // Шлюз колонки старше DuoWave — первым остаётся OpenRouter.
                else if (!fresh.presets.some((preset) => preset.id === DUOWAVE)) setPath((now) => (now === DUOWAVE ? 'openrouter' : now));
            })
            .catch(() => undefined);
        return () => {
            alive = false;
            stop.abort();
        };
    }, [stationKey]);

    const chosenProvider = view?.providers.find((provider) => provider.id === view.choice.fast?.provider);
    const signed = !!chosenProvider && pathOf(chosenProvider) === path;
    /** Our own sign-in, hidden for now (onb/own-sign-in.ts): where it answers already it stays in the list. */
    const own = useOwnSignIn(!!view?.providers.some((provider) => pathOf(provider) === DUOWAVE));
    const presetOf = (id: string): ProviderPreset | undefined => view?.presets.find((preset) => preset.id === id);

    /** Провайдер готов: проверить, выбрать его модель быстрой и сказать, кто отвечает. */
    const settle = async (provider: ProviderView, wanted?: string) => {
        const check = await modelGate.checkProvider(provider.id, wanted || undefined);
        if (!check.ok) throw new Error(check.problem ?? tr.connect.problemOther);
        const model = check.model ?? (wanted || undefined) ?? advisedOf(provider, presetOf(provider.preset))?.fast ?? provider.models[0];
        if (!model) throw new Error(tr.connect.problemOther);
        // A named model answers everything; chosen by us, the hard questions go to the service's smart one.
        const smart = wanted ? null : picksFor(provider, presetOf(provider.preset), model).smart;
        setView(await modelGate.chooseBrain({ fast: { provider: provider.id, model }, ...(smart && smart.model !== model ? { smart } : {}) }));
        setNote({ text: t.modelWorks(model) });
    };

    const work = async (job: () => Promise<void>) => {
        setBusy(true);
        setNote(null);
        try {
            await job();
        } catch (e) {
            setNote({ text: problemOf(e), bad: true });
        } finally {
            setBusy(false);
        }
    };

    // Вход идёт на странице сервиса: раз в две секунды спрашиваем шлюз, как дела.
    useEffect(() => {
        if (!signin) return;
        let alive = true;
        const id = window.setInterval(async () => {
            try {
                const status = await modelGate.signInStatus(signin.start.id);
                if (!alive) return;
                if (status.state === 'done') {
                    window.clearInterval(id);
                    setSignin(null);
                    const provider = (await modelGate.brain()).providers.find((entry) => entry.id === signin.provider);
                    if (provider) void work(() => settle(provider));
                } else if (status.state === 'failed') {
                    setSignin(null);
                    setNote({ text: status.message, bad: true });
                }
            } catch {
                // Связь мигнула — спросим ещё раз.
            }
        }, 2000);
        return () => {
            alive = false;
            window.clearInterval(id);
        };
    }, [signin?.start.id]);

    /**
     * «Подключить DuoWave» или «Войти через OpenRouter»: окно открывается сразу по нажатию, адрес страницы приходит от
     * шлюза. Код приглашения, если он вписан, шлюз приложит к входу DuoWave сам.
     */
    const signIn = (which: SignInPath) => {
        // In the app the page opens in the system browser (ui/open-page.ts): a blank window there is refused.
        const page = pageOnPress();
        const service = presetOf(which)?.signIn?.with ?? (which === DUOWAVE ? t.optDuowave : t.optOpenRouter);
        void work(async () => {
            try {
                const provider = view?.providers.find((entry) => entry.preset === which) ?? (await modelGate.addProvider({ preset: which }));
                const start = await modelGate.signInProvider(provider.id);
                setPasted('');
                setManual(false);
                setSignin({ start, provider: provider.id, service });
                page.open(start.url);
            } catch (e) {
                page.close();
                throw e;
            }
        });
    };

    const finishSignIn = () =>
        signin &&
        void work(async () => {
            await modelGate.completeSignIn(signin.start.id, pasted.trim());
            const provider = (await modelGate.brain()).providers.find((entry) => entry.id === signin.provider);
            setSignin(null);
            if (provider) await settle(provider);
        });

    const keyPresets = (view?.presets ?? []).filter((preset) => preset.needsKey && !preset.local && !preset.signIn?.keyless && preset.id !== 'openrouter');
    const guessed = keyService(key);
    const keyTarget = service || (guessed && (guessed === 'openrouter' || keyPresets.some((preset) => preset.id === guessed)) ? guessed : '');

    // Что ещё просит выбранный провайдер (замечание 15 теста 19.11: «Свой, Anthropic-совместимый» без поля адреса
    // отвечал «Укажите адрес сервиса.»): те же поля описания провайдера, что в «Персонаж» → «Мозг» → «Добавить».
    const target = keyTarget ? presetOf(keyTarget) : undefined;
    const needsUrl = !!target?.editableUrl;
    const targetFields = target?.fields ?? [];
    const complete = (!needsUrl || !!url.trim()) && targetFields.every((field) => !!extra[field.id]?.trim());
    const asked = (): { baseUrl?: string; options?: Record<string, string> } => ({
        ...(needsUrl ? { baseUrl: url.trim() } : {}),
        ...(targetFields.length
            ? { options: Object.fromEntries(targetFields.map((field) => [field.id, (extra[field.id] ?? '').trim()])) }
            : {}),
    });

    const saveKey = () =>
        void work(async () => {
            if (!keyTarget) throw new Error(t.keyUnknown);
            // Свой адрес — свой сервис: тот же провайдер с другим адресом — новый, а не перезапись прежнего.
            const bare = (address: string | null): string => (address ?? '').trim().replace(/\/+$/, '');
            const existing = view?.providers.find(
                (provider) => provider.preset === keyTarget && (!needsUrl || bare(provider.baseUrl) === bare(url)),
            );
            const provider = existing
                ? await modelGate.updateProvider(existing.id, { key: key.trim(), ...asked() })
                : await modelGate.addProvider({ preset: keyTarget, key: key.trim(), ...asked() });
            await settle(provider, needsUrl ? model.trim() : undefined);
            setKey('');
            setUrl('');
            setExtra({});
            setModel('');
            setKeyOpen(false);
        });

    /** «Выбрать модель»: Ollama или LM Studio на этом компьютере — та, что ответит на проверку. */
    const pickLocal = () =>
        void work(async () => {
            const here = localGate === modelGate ? view : await localGate.brain();
            const locals = (here?.presets ?? []).filter((preset) => preset.local);
            for (const preset of locals) {
                const existing = here?.providers.find((provider) => provider.preset === preset.id);
                const provider = existing ?? (await localGate.addProvider({ preset: preset.id }));
                const check = await localGate.checkProvider(provider.id).catch(() => null);
                if (check?.ok && check.model) {
                    setView(await localGate.chooseBrain({ fast: { provider: provider.id, model: check.model } }));
                    setNote({ text: t.modelWorks(check.model) });
                    return;
                }
                // Не ответила — не оставляем пустую карточку в «Мозге».
                if (!existing) await localGate.removeProvider(provider.id).catch(() => undefined);
            }
            throw new Error(t.localNone);
        });

    /**
     * «Применить» у кода приглашения: шлюз запомнит код до удачного входа DuoWave; кнопка станет «Получить
     * подарок», строка под ней — «Код приглашения уже здесь…».
     */
    const saveInvite = () =>
        void work(async () => {
            setView(await modelGate.setInvite(inviteCode(inviteDraft) || null));
            setInviteDraft('');
        });

    const act = () => {
        if (path === 'duowave' || path === 'openrouter') signIn(path);
        else if (path === 'key') setKeyOpen((open) => !open);
        else pickLocal();
    };

    const restore = async () => {
        setRestoring(true);
        try {
            await restoreLink();
        } catch (e) {
            setNote({ text: problemOf(e), bad: true });
        } finally {
            setRestoring(false);
        }
    };

    /**
     * Выбран DuoWave, а вход не закончен: «Дальше» ждёт его, и строка под выбором говорит почему (решение владельца к
     * замечанию 8 проверки шага 11: не пускать, но объяснить). У других путей «Дальше» можно и без входа.
     */
    const duowaveWaits = mode !== 0 && path === 'duowave' && !signed && mayModel;
    const latest = useRef({ mode, current, auto, modeGate });
    latest.current = { mode, current, auto, modeGate };
    useStepNav(
        {
            label: mode === 0 ? t.finish : t.next,
            disabled: busy || held || duowaveWaits,
            onNext: async () => {
                const now = latest.current;
                const want = MODES[now.mode];
                // The same mode is sent too while the hub holds it by itself: the switch records it as the person's.
                if (mayPick && (want !== now.current || now.auto)) {
                    const switched = await now.modeGate.setMode(want);
                    setCurrent(switched.mode);
                    setAuto(switched.by === 'auto');
                }
                // «Как раньше» — первые шаги кончаются здесь: на стол, как доска (DeskStation).
                if (now.mode === 0) {
                    leave();
                    return false;
                }
            },
        },
        [mode, busy, current, auto, stationKey, held, duowaveWaits],
    );

    const alice = 'c-out';
    const ours = 'c-own';
    const modes = [
        {
            title: t.modeRelay,
            sub: t.modeRelaySub,
            ex: [
                { say: t.exWeather, who: t.whoAlice, cls: alice },
                { say: t.exWidget, who: t.whoCant, cls: 'c-sub' },
            ],
        },
        {
            title: t.modeGateway,
            best: true,
            sub: t.modeGatewaySub,
            ex: [
                { say: t.exJazz, who: t.whoMusic, cls: alice },
                { say: t.exWeatherWidget, who: t.whoYours, cls: ours },
            ],
        },
        {
            title: t.modeOwn,
            sub: t.modeOwnSub,
            ex: [
                { say: t.exHowAreYou, who: t.whoYours, cls: ours },
                { say: t.exAlarm, who: t.whoYours, cls: ours },
            ],
        },
    ];
    // DuoWave — пока шлюз колонки не сказал, что его не знает (он старше DuoWave).
    const hasDuowave = own && (!view || !!presetOf(DUOWAVE));
    const paths: Array<{ id: ModelPath; title: string; sub: string }> = [
        ...(hasDuowave ? [{ id: 'duowave' as const, title: t.optDuowave, sub: t.optDuowaveSub }] : []),
        { id: 'openrouter', title: t.optOpenRouter, sub: t.optOpenRouterSub },
        { id: 'key', title: t.optKey, sub: t.optKeySub },
        ...(only ? [] : [{ id: 'local' as const, title: t.optLocal, sub: t.optLocalSub }]),
    ];
    const invited = !!view?.invite;
    const actions: Record<ModelPath, string> = {
        duowave: invited ? t.actDuowaveGift : t.actDuowave,
        openrouter: t.actSignIn,
        key: t.actKey,
        local: t.actLocal,
    };
    const needModel = mode !== 0;

    return (
        <div class="onb-cx onb-cx-ans">
            <div class="onb-cx-head">
                <h1 class="h2">{tr.onbSteps.speaker.title}</h1>
                <p class="lead">{tr.onbSteps.speaker.lead}</p>
            </div>

            <div class="onb-cx-modes" role="radiogroup" aria-label={t.modelTitle}>
                {modes.map((entry, at) => {
                    const locked = only && at === 2;
                    return (
                        <button
                            key={entry.title}
                            type="button"
                            class={`opt onb-cx-mode${mode === at ? ' on' : ''}${locked ? ' off' : ''}`}
                            aria-pressed={mode === at}
                            aria-disabled={locked || !mayPick}
                            onClick={() => {
                                if (locked || !mayPick) return;
                                picked.current = true;
                                setMode(at);
                            }}
                        >
                            <span class="onb-cx-mode-top">
                                <span class="radio" />
                                <span class="opt-title">{entry.title}</span>
                                {entry.best && <span class="chip chip-lime">{t.best}</span>}
                                {locked && <span class="chip chip-lock">{t.needsPc}</span>}
                            </span>
                            <span class="opt-sub" style={{ margin: 0 }}>
                                {entry.sub}
                            </span>
                            <span class="onb-cx-ex">
                                {entry.ex.map((line) => (
                                    <span key={line.say}>
                                        <span class="q">{line.say}</span>
                                        <span class={line.cls}>{line.who}</span>
                                    </span>
                                ))}
                            </span>
                        </button>
                    );
                })}
            </div>

            {needModel && (
                <div class="card card-tight onb-cx-model">
                    <div class="onb-cx-model-row">
                        <span class="h3">{t.modelTitle}</span>
                        <div class="onb-cx-model-opts">
                            {paths.map((entry) => (
                                <button
                                    key={entry.id}
                                    type="button"
                                    class={`opt${path === entry.id ? ' on' : ''}`}
                                    aria-pressed={path === entry.id}
                                    disabled={busy}
                                    onClick={() => {
                                        setPath(entry.id);
                                        setNote(null);
                                        setSignin(null);
                                        setKeyOpen(false);
                                    }}
                                >
                                    <span class="radio" />
                                    <span class="opt-body">
                                        <span class="opt-title">{entry.title}</span>
                                        <span class="opt-sub">{entry.sub}</span>
                                    </span>
                                </button>
                            ))}
                        </div>
                        <button type="button" class="dw-btn dw-btn-lg dw-btn-dark" disabled={busy || held || !mayModel || !view} onClick={act}>
                            {busy && !keyOpen ? t.checkingModel : signed ? t.actDone : actions[path]}
                        </button>
                    </div>

                    {/* A sign-in is one press (decision 35): the page opened at the press, here the wait with a spinner
                        and «Открыть ещё раз»; the field for a code or an address only under «Не вернулось само?». */}
                    {signin && (
                        <div class="onb-wait">
                            <Said
                                mark="busy"
                                title={tr.onbBrain.step.waitTitle(signin.service)}
                                note={tr.onbBrain.step.waitNote}
                                end={
                                    <Button size="sm" href={signin.start.url} target="_blank">
                                        {tr.onbBrain.step.openAgain}
                                    </Button>
                                }
                            />
                            {!manual ? (
                                <button type="button" class="k-link k-link-button k-sub onb-wait-manual" onClick={() => setManual(true)}>
                                    {tr.onbBrain.step.manual}
                                </button>
                            ) : (
                                <form
                                    class="onb-inline-form onb-wait-manual"
                                    onSubmit={(e) => {
                                        e.preventDefault();
                                        if (pasted.trim() && !busy) finishSignIn();
                                    }}
                                >
                                    <Input
                                        autocomplete="off"
                                        aria-label={signin.start.mode === 'code' ? tr.ui.signInCodeFrom(signin.service) : tr.ui.signInAddressAfter}
                                        placeholder={
                                            signin.start.mode === 'code'
                                                ? tr.ui.signInCodeFrom(signin.service)
                                                : signin.start.mode === 'address'
                                                  ? tr.ui.signInAddressAfter
                                                  : tr.ui.signInPlaceholderHere
                                        }
                                        value={pasted}
                                        onInput={(e) => setPasted((e.target as HTMLInputElement).value)}
                                    />
                                    <Button type="submit" disabled={!pasted.trim() || busy}>
                                        {tr.ui.signInFinish}
                                    </Button>
                                </form>
                            )}
                        </div>
                    )}

                    {/* DuoWave: the row's button signs in at once; the invite code is folded, off the normal path. */}
                    {path === 'duowave' && !signed && !signin && invited && <p class="small onb-cx-p">{t.duowaveGiftNote}</p>}
                    {path === 'duowave' && !signed && !signin && !invited && (
                        <>
                            {!inviteOpen ? (
                                <button type="button" class="k-link k-link-button k-sub" onClick={() => setInviteOpen(true)}>
                                    {t.inviteAsk}
                                </button>
                            ) : (
                                <>
                                    <p class="small onb-cx-p">{t.inviteWhy}</p>
                                    <form
                                        class="onb-cx-form"
                                        onSubmit={(e) => {
                                            e.preventDefault();
                                            if (inviteDraft.trim() && !busy) saveInvite();
                                        }}
                                    >
                                        <input
                                            class="input"
                                            autocomplete="off"
                                            spellcheck={false}
                                            aria-label={t.inviteLabel}
                                            placeholder={t.invitePlaceholder}
                                            value={inviteDraft}
                                            onInput={(e) => setInviteDraft((e.target as HTMLInputElement).value)}
                                        />
                                        <button type="submit" class="dw-btn dw-btn-dark" disabled={!inviteDraft.trim() || busy || held || !mayModel}>
                                            {t.inviteSave}
                                        </button>
                                    </form>
                                </>
                            )}
                        </>
                    )}

                    {path === 'key' && keyOpen && (
                        <form
                            class="onb-cx-form"
                            onSubmit={(e) => {
                                e.preventDefault();
                                if (key.trim() && complete) saveKey();
                            }}
                        >
                            <input
                                class="input"
                                type="password"
                                autocomplete="off"
                                aria-label={t.keyLabel}
                                placeholder={t.keyPlaceholder}
                                value={key}
                                onInput={(e) => setKey((e.target as HTMLInputElement).value)}
                            />
                            {key.trim() && !guessed && (
                                <select class="input" aria-label={t.keyService} value={service} onChange={(e) => setService((e.target as HTMLSelectElement).value)}>
                                    <option value="">{t.keyService}</option>
                                    {keyPresets.map((preset) => (
                                        <option key={preset.id} value={preset.id}>
                                            {preset.title}
                                        </option>
                                    ))}
                                </select>
                            )}
                            {needsUrl && (
                                <input
                                    class="input"
                                    type="url"
                                    inputMode="url"
                                    autocomplete="off"
                                    aria-label={t.keyAddress}
                                    placeholder={target?.baseUrl || t.keyAddressPlaceholder}
                                    value={url}
                                    onInput={(e) => setUrl((e.target as HTMLInputElement).value)}
                                />
                            )}
                            {needsUrl && (
                                <input
                                    class="input"
                                    autocomplete="off"
                                    aria-label={t.keyModel}
                                    placeholder={t.keyModelPlaceholder}
                                    value={model}
                                    onInput={(e) => setModel((e.target as HTMLInputElement).value)}
                                />
                            )}
                            {targetFields.map((field) => (
                                <input
                                    key={field.id}
                                    class="input"
                                    autocomplete="off"
                                    aria-label={field.title}
                                    placeholder={field.placeholder ?? field.title}
                                    value={extra[field.id] ?? ''}
                                    onInput={(e) => setExtra((all) => ({ ...all, [field.id]: (e.target as HTMLInputElement).value }))}
                                />
                            ))}
                            <button type="submit" class="dw-btn dw-btn-light" disabled={!key.trim() || !keyTarget || !complete || busy || held}>
                                {busy ? t.checkingModel : t.save}
                            </button>
                        </form>
                    )}

                    {only && path === 'key' && (
                        <p class="small onb-cx-note">
                            <span class="mark mark-warn onb-cx-mark-sm">
                                <IconWarn />
                            </span>
                            {t.keyWarn}
                        </p>
                    )}
                    {note && (
                        <p class={`small onb-cx-p${note.bad ? ' onb-cx-bad' : ''}`} role={note.bad ? 'alert' : 'status'}>
                            {note.text}
                        </p>
                    )}
                    {duowaveWaits ? (
                        <p class="small onb-cx-p" role="status">
                            {signin?.start.mode === 'code' ? t.duowaveNextAfterCode : t.duowaveNextAfter}
                        </p>
                    ) : (
                        <p class="small onb-cx-p">{path === 'local' ? t.noteLocal : t.noteDefault}</p>
                    )}
                </div>
            )}
            {!needModel && <p class="small onb-cx-p">{t.noModel}</p>}

            {/* «Ждать не нужно»: колонка ещё в пути — строка; пришла — «на связи»; не пришла за 3 минуты — что делать. */}
            {live && linkActive(live) && (
                <p class="small onb-cx-status" role="status">
                    <span class="dot dot-busy" aria-hidden="true" />
                    {live.phase === 'moving' ? t.linkMoving : live.phase === 'restoring' ? t.restoring : t.rebooting}
                </p>
            )}
            {hubWait && !(live && linkActive(live)) && (
                <p class="small onb-cx-status" role="status">
                    <span class="dot dot-busy" aria-hidden="true" />
                    {t.hubWait}
                </p>
            )}
            {live?.phase === 'done' && !hubWait && (
                <p class="small onb-cx-status" role="status">
                    <span class="dot dot-ok" aria-hidden="true" />
                    {t.linkOnline(live.name)}
                    {live.moveError !== undefined ? ` · ${t.moveFailed(live.moveError)}` : ''}
                </p>
            )}
            {live?.phase === 'restored' && (
                <p class="small onb-cx-status" role="status">
                    <span class="dot" aria-hidden="true" />
                    {t.restored}
                </p>
            )}
            {(live?.phase === 'timeout' || live?.phase === 'waiting') && (
                <div style={{ maxWidth: '560px' }}>
                    <NoArrival busy={restoring} onRestore={() => void restore()} />
                </div>
            )}
        </div>
    );
}
