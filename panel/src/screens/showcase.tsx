// Витрина стола (docs/plans/start-desk.md; холст «Стартовый стол — лаконично», доски «Б · 1–3» и «Без колонки · 1–2»):
// под сценой три карточки — «скажи — и сделается». Сначала честно: нет ИИ — шаг 1 «Сделайте Алису умнее» (выбор ИИ той
// же логикой, что у первых шагов, screens/brain-connect.ts); ИИ есть, а колонка в «Как раньше» — «Включить «Вместе»».
// Змейка играет кнопкой и до того: ей ИИ не нужен. ИИ подключили здесь — «Вместе» включается сразу (владелец, 16.11), и
// витрина та же: три плитки, на первой — «✓ DuoWave подключён» и, если режим включился сам, маленькое «Отменить».
// Отдельной карточки «Теперь Алиса умнее» нет (замечание 20 после 0.18.2, владелец: «один вид… эта панелька как будто
// дублирует»); пройденные плитки — с галочками. Фразу можно сказать или нажать —
// нажатие уходит в разговор, как сказанная (answerTo). Попробовали всё — витрина уходит сама. Встал на стол первый свой
// виджет — сделанный или змейка «Оставить на столе» — витрина тоже уходит (решение владельца 18.11, проверка начисто:
// своё на столе — витрина своё дело сделала, и стол не тесный): так же, как «Скрыть витрину», — как виджет, один раз;
// вернуть — из «+ Новый виджет». Что попробовали — в памяти пульта у каждого человека (ключ `showcase`).

import { useEffect, useRef, useState } from 'preact/hooks';

import { PanelMode, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { usePanel } from '../shell/context';
import { recalled, remember, useRecalled } from '../shell/memory';
import { appPageOf } from '../shell/sections';
import { useSlot } from '../shell/slot';
import { deskActions, useDeskLayout } from '../shell/widgets';
import { Select } from '../kit/parts';
import { useWidgetEmpty, useWidgetSize } from '../ui/widget';
import { onComputer } from '../voice-input';
import { useDeskDrafts } from '../voice/drafts';
import { answerTo } from '../voice/speak';
import { Path, SignInPath, useBrainConnect } from './brain-connect';
import { useCallWord } from './call-word';
import { setupLines, wakeNow } from './setup-notes';
import { useSetupTruth } from './setup-truth';
import { installProgress, onInstallProgress } from '../magicplace/install-state';
import '../ui/showcase.css';

type Card = 'talk' | 'play' | 'make';

/** Память витрины у человека: что попробовал, что решил со змейкой, кого подключили здесь, что вернуть «Отменить». */
interface Memo {
    tried?: Card[];
    snake?: 'kept' | 'dropped';
    /**
     * Режим колонки до «Вместе», который включила витрина: его возвращает «Отменить» на первой плитке — пока не
     * попробовали ни одной.
     */
    undo?: PanelMode;
    /** ИИ подключили на витрине — первая плитка говорит «✓ … подключён». */
    title?: string;
    /** Витрина ушла сама, когда на стол встал первый свой виджет: второй раз не уходит (её вернули из «+»). */
    left?: boolean;
}

const KEY = 'showcase';
/** Змейка — встроенное приложение; её плитку «Оставить на столе» ставит на стол. */
const SNAKE = 'p-6d9f10977863'; // packages/neon-snake
const SNAKE_TILE = `package.${SNAKE}.tile`;
const SHOWCASE = 'core.showcase';

const save = (patch: Partial<Memo>): void => remember(KEY, { ...(recalled<Memo>(KEY) ?? {}), ...patch });

/** Клетки змейки на доске карточки: столбец и строка сетки в 12 точек. */
const SNAKE_CELLS: Array<[number, number]> = [[3, 5], [4, 5], [5, 5], [6, 5], [7, 5], [7, 4], [7, 3], [8, 3], [9, 3]];
const FOOD: [number, number] = [15, 3];

const Wave = () => (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
        <path d="M4 10v4M8 7v10M12 4v16M16 7v10M20 10v4" />
    </svg>
);
const Lock = () => (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <rect x="5" y="11" width="14" height="10" rx="2" />
        <path d="M8 11V8a4 4 0 0 1 8 0v3" />
    </svg>
);

function SnakeArt() {
    return (
        <div class="sc-art sc-snake" aria-hidden="true">
            {SNAKE_CELLS.map(([x, y]) => (
                <i key={`${x}.${y}`} style={{ left: `${1 + x * 12}px`, top: `${1 + y * 12}px` }} />
            ))}
            <i class="is-food" style={{ left: `${1 + FOOD[0] * 12}px`, top: `${1 + FOOD[1] * 12}px` }} />
        </div>
    );
}

export function ShowcaseWidget() {
    const t = tr.showcase;
    const panel = usePanel();
    const computer = onComputer();
    const memo = useRecalled<Memo>(KEY) ?? {};
    const brain = useBrainConnect();
    /** Режим колонки: undefined — читаю, null — не узнал. На компьютере без колонки режима нет. */
    const [mode, setMode] = useState<PanelMode | null | undefined>(undefined);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const [name, setName] = useState<string | null>(null);
    /** Голос выбранного персонажа ещё ставится (модель качается): пока отвечает голос Алисы (п. 55). */
    const [voiceComing, setVoiceComing] = useState(false);
    const word = useCallWord();
    const truth = useSetupTruth();
    const [installing, setInstalling] = useState(installProgress);
    useEffect(() => onInstallProgress(() => setInstalling(installProgress())), []);
    const [at, setAt] = useState(0);
    const row = useRef<HTMLDivElement>(null);
    /** In a cell of the desk one card shows at a time, whole; outside a cell the three stand side by side. */
    const boxed = useWidgetSize() !== null;
    /** Что вписано в поле кода приглашения у DuoWave (замечание 19 после 0.18.2). */
    const [inviteDraft, setInviteDraft] = useState('');
    // Приложения пульта приходят позже стола: перерисоваться, когда змейка появится или уйдёт.
    useSlot('desk.widgets');
    const snake = appPageOf(SNAKE)?.id ?? null;
    const { tile: draft, landed } = useDeskDrafts();
    const [layout, actions] = useDeskLayout(panel.role.role);
    /**
     * Свой виджет на столе: сделанный (сел из «Примерки» или черновик уже на столе) или поставленный из приложения.
     * Змейка, оставленная здесь же кнопкой «Оставить на столе», — не свой: витрина ждёт третьей карточки (владелец,
     * 19.12: «оставил игру, витрина закрылась до третьего пункта»).
     */
    const own = landed || layout.added.some((key) => key.startsWith('package.') && key !== SNAKE_TILE);
    const mayChoose = can('models.manage');

    useEffect(() => {
        if (computer) return;
        let alive = true;
        void api
            .mode()
            .then((view) => alive && setMode(view.mode))
            .catch(() => alive && setMode(null));
        return () => {
            alive = false;
        };
    }, [computer, panel.version]);

    useEffect(() => {
        let alive = true;
        void api
            .characters()
            .then((view) => {
                if (!alive) return;
                const id = view.active?.id;
                const active = id ? view.characters.find((entry) => entry.id === id) : undefined;
                setName(active?.title ?? null);
                setVoiceComing(!!active && !active.builtin && active.voice.state === 'installing');
            })
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [panel.version, installing?.done, installing?.finished]);

    const tried = new Set<Card>(memo.tried ?? []);
    /** Плитку попробовали: галочка; «Отменить» у первой уходит — режим уже в деле. */
    const mark = (card: Card): void => {
        const before = recalled<Memo>(KEY) ?? {};
        save({ tried: [...new Set([...(before.tried ?? []), card])], undo: undefined });
    };
    // Черновик на столе — «Сделайте своё» уже попробовали, сказали ли фразу голосом или нажали.
    useEffect(() => {
        if (draft && !tried.has('make')) mark('make');
    }, [!!draft]);

    const providerTitle = (): string | undefined => {
        const view = brain.view;
        const id = view?.choice.fast?.provider;
        return view?.providers.find((provider) => provider.id === id)?.title;
    };

    /** ИИ только что подключили здесь: колонка в «Как раньше» — сразу «Вместе»; первая плитка скажет, что подключено. */
    const connected = async (): Promise<void> => {
        const patch: Partial<Memo> = { title: providerTitle() };
        if (!computer) {
            try {
                const view = await api.mode();
                if (view.mode === 'relay') {
                    setMode((await api.setMode('gateway')).mode);
                    patch.undo = 'relay';
                } else setMode(view.mode);
            } catch (e) {
                setProblem(problemOf(e));
            }
        }
        save(patch);
    };
    const was = useRef<boolean | null>(null);
    useEffect(() => {
        if (!brain.view) return;
        if (was.current === false && brain.answering) void connected();
        was.current = brain.answering;
    }, [brain.view, brain.answering]);

    const run = async (job: () => Promise<void>): Promise<void> => {
        setBusy(true);
        setProblem(null);
        try {
            await job();
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const together = () =>
        void run(async () => {
            setMode((await api.setMode('gateway')).mode);
            save({ undo: 'relay', title: providerTitle() });
        });
    const undo = () =>
        void run(async () => {
            if (!memo.undo) return;
            setMode((await api.setMode(memo.undo)).mode);
            save({ undo: undefined });
        });

    /** Фраза — в разговор, как сказанная; на компьютере без колонки ответ звучит его голосом. */
    const say = (text: string, card: Card): void => {
        answerTo({ text, via: 'text' }, undefined, computer);
        mark(card);
    };
    const play = (): void => {
        if (snake) panel.go(snake);
        mark('play');
    };
    const keep = (): void => {
        deskActions(panel.role.role).add(SNAKE_TILE);
        save({ snake: 'kept' });
    };
    const hide = (): void => deskActions(panel.role.role).hide(SHOWCASE);
    // Первый свой виджет на столе — витрина уходит, один раз.
    useEffect(() => {
        if (!own || recalled<Memo>(KEY)?.left) return;
        save({ left: true });
        actions.hide(SHOWCASE);
    }, [own]);

    const cards: Card[] = snake ? ['talk', 'play', 'make'] : ['talk', 'make'];
    const finished = cards.every((card) => tried.has(card)) && (!snake || !!memo.snake);
    const hasBrain = brain.answering;
    const relay = !computer && mode === 'relay';
    const phase = !hasBrain ? 'brain' : relay ? 'switch' : 'try';
    const empty = !brain.view || (!computer && mode === undefined) || finished;
    useWidgetEmpty(empty);
    if (empty) return null;

    const locked = phase === 'brain' || phase === 'switch';
    // Слово, которое на деле зовёт (п. 54): стоит приложение-слово, оно встало и его слышно — его; нет — прежнее (п. 17).
    const heard = word && !computer && wakeNow(truth, tr.onbTry.wake.station) === word ? word : null;
    const talkMe = heard ? t.talkWith(heard) : computer ? t.talkMeComputer : t.talkMe;
    const makeMe = heard ? t.makeWith(heard) : computer ? t.makeMeComputer : t.makeMe;
    const playMe = heard ? t.playWith(heard) : computer ? t.playMeComputer : t.playMe;
    // Что ещё не готово: ставится, слово не слышно, персонаж молчит без мышления, голос — с Турбо (п. 17).
    const notReady = computer ? [] : setupLines(truth, tr.onbTry.wake.station, hasBrain);
    const notes = notReady.length > 0 && (
        <div class="sc-not-ready" role="status">
            {notReady.map((line) => (
                <span key={line} class="sc-note">
                    {line}
                </span>
            ))}
        </div>
    );
    /** Имя того, кто ответит, без пометки «(демо)». */
    const who = name ? name.replace(/\s*\([^)]*\)\s*$/, '').trim() || name : null;
    const voiceNote = (voiceComing || (installing && !installing.finished && installing.kind === 'character')) && who;
    const failed = problem && (
        <p class="sc-problem" role="alert">
            {problem}
        </p>
    );

    const done = cards.filter((card) => tried.has(card)).length;
    /** Кого подключили на витрине — как его зовут сейчас (провайдера могли переименовать или сменить). */
    const connectedTitle = memo.title ? (providerTitle() ?? memo.title) : null;
    const head =
        boxed && !done ? t.headTry : phase === 'brain' ? (computer ? t.headComputer : t.headStation) : phase === 'switch' ? t.headSwitch : done ? t.headDone(done, cards.length) : t.headTry;

    const pathTitle: Record<Path, [string, string]> = {
        duowave: [t.pathDw, t.pathDwNote],
        // «Проще всего» — у DuoWave, у OpenRouter — «много моделей».
        openrouter: [t.pathOr, t.pathOrNoteMany],
        chatgpt: [t.pathGpt, t.pathGptNote],
        key: [t.pathKey, t.pathKeyNote],
        local: [t.pathLocal, t.pathLocalNote],
    };
    const checking = brain.checking?.path === brain.path ? brain.checking : null;
    const said = brain.problem?.path === brain.path ? brain.problem.text : null;
    const signInRow = (which: SignInPath, label: string, note: string) => (
        <>
            <div class="sc-acts">
                <button
                    type="button"
                    class="sc-btn"
                    aria-disabled={!brain.view || brain.signIn.starting ? 'true' : undefined}
                    onClick={() => brain.beginSignIn(which)}
                >
                    {brain.signIn.starting && brain.signIn.target === which ? t.opening : label}
                </button>
                <span class="sc-note">{note}</span>
            </div>
            {brain.signIn.target === which && brain.signIn.steps && <div class="sc-steps">{brain.signIn.steps}</div>}
        </>
    );
    const brainActions = !mayChoose ? (
        <span class="sc-note">{t.adminOnly}</span>
    ) : checking ? (
        <span class="sc-note" role="status">
            {t.checking(checking.title)}
        </span>
    ) : brain.path === 'duowave' ? (
        brain.invite ? (
            // Код приглашения у шлюза — «Получить подарок».
            signInRow('duowave', t.giftDw, t.payDw)
        ) : (
            // Сначала код — до входа (подарок только при самом первом входе на сайте), как на шаге «Кто думает»
            // (onb/brain.tsx); кода нет — «Подключить без кода» сразу открывает сайт.
            <>
                <span class="sc-note">
                    <b class="sc-note-strong">{tr.onbBrain.dwInviteAsk}</b> {tr.onbBrain.dwInviteWhy}
                </span>
                <form
                    class="sc-acts"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (inviteDraft.trim() && !brain.inviteBusy) void brain.saveInvite(inviteDraft).then((saved) => saved && setInviteDraft(''));
                    }}
                >
                    <input
                        class="sc-key"
                        autocomplete="off"
                        spellcheck={false}
                        aria-label={tr.onbBrain.dwInviteLabel}
                        placeholder={`${tr.onbBrain.dwInviteLabel}: ${tr.onbBrain.dwInvitePlaceholder}`}
                        value={inviteDraft}
                        onInput={(e) => setInviteDraft((e.target as HTMLInputElement).value)}
                    />
                    <button type="submit" class="sc-btn" aria-disabled={!inviteDraft.trim() || brain.inviteBusy ? 'true' : undefined}>
                        {tr.onbBrain.dwInviteSave}
                    </button>
                </form>
                <div class="sc-acts">
                    <button
                        type="button"
                        class="sc-soft sc-soft-line"
                        aria-disabled={!brain.view || brain.signIn.starting ? 'true' : undefined}
                        onClick={() => brain.beginSignIn('duowave')}
                    >
                        {brain.signIn.starting && brain.signIn.target === 'duowave' ? t.opening : tr.onbBrain.dwNoCode}
                    </button>
                    <span class="sc-note">{t.payDw}</span>
                </div>
                {brain.signIn.target === 'duowave' && brain.signIn.steps && <div class="sc-steps">{brain.signIn.steps}</div>}
            </>
        )
    ) : brain.path === 'openrouter' ? (
        signInRow('openrouter', t.signInOr, t.payOr)
    ) : brain.path === 'chatgpt' ? (
        signInRow('chatgpt', t.signInGpt, t.payGpt)
    ) : brain.path === 'key' ? (
        <form
            class="sc-acts"
            onSubmit={(e) => {
                e.preventDefault();
                if (brain.keyReady) void brain.saveKey();
            }}
        >
            <input
                class="sc-key"
                type="password"
                autocomplete="off"
                aria-label={t.keyLabel}
                placeholder={t.keyPlaceholder}
                value={brain.key}
                onInput={(e) => brain.setKey((e.target as HTMLInputElement).value)}
            />
            {brain.keyFields.map((field) => (
                <input
                    key={field.id}
                    class="sc-key"
                    autocomplete="off"
                    aria-label={field.title}
                    placeholder={field.placeholder ?? field.title}
                    value={brain.fields[field.id] ?? ''}
                    onInput={(e) => brain.setFields((all) => ({ ...all, [field.id]: (e.target as HTMLInputElement).value }))}
                />
            ))}
            {/* Сервис по ключу не узнан — его адрес и, если нужно, модель: провайдер добавится прямо отсюда. */}
            {brain.keyUnknown && (
                <>
                    <input
                        class="sc-key"
                        type="url"
                        inputMode="url"
                        autocomplete="off"
                        aria-label={tr.onbBrain.keyUrlLabel}
                        placeholder={tr.onbBrain.keyUrlPlaceholder}
                        value={brain.keyUrl}
                        onInput={(e) => brain.setKeyUrl((e.target as HTMLInputElement).value)}
                    />
                    <input
                        class="sc-key"
                        autocomplete="off"
                        aria-label={tr.onbBrain.keyModelLabel}
                        placeholder={tr.onbBrain.keyModelPlaceholder}
                        value={brain.keyModel}
                        onInput={(e) => brain.setKeyModel((e.target as HTMLInputElement).value)}
                    />
                </>
            )}
            <button type="submit" class="sc-btn" aria-disabled={!brain.keyReady ? 'true' : undefined}>
                {t.keyCheck}
            </button>
            <span class="sc-note sc-note-full">
                {brain.keyPreset ? t.keyKnown(brain.keyPreset.title) : brain.keyUnknown ? tr.onbBrain.keyUnknownNote : t.keyNote}
            </span>
        </form>
    ) : brain.local === 'none' ? (
        <div class="sc-acts">
            <button type="button" class="sc-btn" onClick={() => void brain.findLocal(true)}>
                {tr.onbBrain.localAgain}
            </button>
            <span class="sc-note">{t.localNone}</span>
        </div>
    ) : (
        <span class="sc-note" role="status">
            {t.localSearching}
        </span>
    );

    const first =
        phase === 'brain' ? (
            <section class="sc-card is-wide" aria-label={computer ? t.stepComputer : t.stepStation}>
                <span class="sc-card-h is-strong">{computer ? t.stepComputer : t.stepStation}</span>
                {boxed ? (
                    <Select
                        class="sc-pick"
                        aria-label={t.pathsLabel}
                        value={brain.path}
                        disabled={!mayChoose}
                        onChange={(e) => brain.choosePath((e.currentTarget as HTMLSelectElement).value as Path)}
                    >
                        {brain.paths.map((path) => (
                            <option key={path} value={path}>
                                {pathTitle[path].join(' · ')}
                            </option>
                        ))}
                    </Select>
                ) : (
                    <div class="sc-art is-list" role="radiogroup" aria-label={t.pathsLabel}>
                        {brain.paths.map((path) => (
                            <label key={path} class={`sc-opt${brain.path === path ? ' is-on' : ''}`}>
                                <input type="radio" name="sc-brain" checked={brain.path === path} disabled={!mayChoose} onChange={() => brain.choosePath(path)} />
                                <span class="sc-opt-title">{pathTitle[path][0]}</span>
                                <span class="sc-opt-note">{pathTitle[path][1]}</span>
                            </label>
                        ))}
                    </div>
                )}
                {brainActions}
                {said && (
                    <p class="sc-problem" role="alert">
                        {said}
                    </p>
                )}
            </section>
        ) : phase === 'switch' ? (
            <section class="sc-card is-wide" aria-label={t.switchTitle}>
                <span class="sc-card-h is-strong">{t.switchTitle}</span>
                <div class="sc-art is-list">
                    <div class="sc-cmp">
                        <span>{t.cmpHow}</span>
                        <span class="sc-who">{t.cmpHowWho(name ?? t.yourAi)}</span>
                    </div>
                    <div class="sc-cmp">
                        <span>{t.cmpWidget}</span>
                        <span class="sc-who">{t.cmpWidgetWho}</span>
                    </div>
                    <div class="sc-cmp">
                        <span>{t.cmpJazz}</span>
                        <span class="sc-who">{t.cmpJazzWho}</span>
                    </div>
                </div>
                <div class="sc-acts">
                    <button type="button" class="sc-btn" aria-disabled={busy || !can('settings.edit') ? 'true' : undefined} onClick={() => !busy && together()}>
                        {busy ? t.switching : t.switchOn}
                    </button>
                </div>
            </section>
        ) : (
            <section class="sc-card" aria-label={t.talk}>
                <span class="sc-card-h">
                    {t.talk}
                    {tried.has('talk') && <span class="sc-chip sc-chip-end">✓</span>}
                </span>
                <div class="sc-art sc-bubbles">
                    <span class="sc-bub is-me">{talkMe}</span>
                    <span class="sc-bub is-ai">
                        <b>{name ?? 'DuoWave'}:</b> {t.talkReply}
                    </span>
                </div>
                <button type="button" class="sc-say" title={t.pressNote} onClick={() => say(t.talkSay, 'talk')}>
                    <Wave />«{talkMe}»
                </button>
                {who && <span class="sc-who">{t.answers(who)}</span>}
                {voiceNote && <span class="sc-who">{t.voiceComing(who)}</span>}
                {/* Подключили ИИ здесь — что подключено; режим «Вместе» включился сам — маленькое «Отменить». */}
                {(connectedTitle || memo.undo) && (
                    <div class="sc-done">
                        {connectedTitle && <span class="sc-chip">{t.smarterConnected(connectedTitle)}</span>}
                        {memo.undo && <span class="sc-chip">{t.smarterTogether}</span>}
                        {memo.undo && (
                            <button type="button" class="sc-soft sc-soft-sm" aria-disabled={busy ? 'true' : undefined} onClick={() => !busy && undo()}>
                                {t.undo}
                            </button>
                        )}
                    </div>
                )}
            </section>
        );

    const playCard = snake && (
        <section class="sc-card" aria-label={t.play}>
            <span class="sc-card-h">
                {t.play}
                {tried.has('play') && <span class="sc-chip sc-chip-end">{memo.snake === 'kept' ? t.kept : t.played}</span>}
            </span>
            <SnakeArt />
            {!tried.has('play') ? (
                <div class="sc-acts">
                    <button type="button" class="sc-btn" onClick={play}>
                        {t.playBtn}
                    </button>
                    {locked && <span class="sc-note">{computer ? t.playNoteComputer : t.playNoteStation}</span>}
                </div>
            ) : !memo.snake ? (
                <div class="sc-acts">
                    <button type="button" class="sc-btn" onClick={keep}>
                        {t.keep}
                    </button>
                    <button type="button" class="sc-soft" onClick={() => save({ snake: 'dropped' })}>
                        {t.drop}
                    </button>
                </div>
            ) : null}
            {/* Змейка сделана голосом — и своя игра так же (замечание 4 теста 19.11). Фраза — в разговор, как сказанная;
                карточку «сыграли» она не отмечает: это просьба сделать новую, а не игра в змейку. */}
            {!locked && (
                <button
                    type="button"
                    class="sc-say"
                    title={t.pressNote}
                    onClick={() => answerTo({ text: t.playSay, via: 'text' }, undefined, computer)}
                >
                    <Wave />«{playMe}»
                </button>
            )}
            <span class="sc-who">{t.playMade}</span>
        </section>
    );

    const makeCard = (
        <section class="sc-card" aria-label={t.make}>
            <span class="sc-card-h">
                {t.make}
                {tried.has('make') && <span class="sc-chip sc-chip-end">{t.made}</span>}
            </span>
            <div class={`sc-art sc-make${locked ? ' is-dim' : ''}`}>
                {draft && !locked && <span class="sc-chip is-busy">{t.makeBusy}</span>}
                <span class="sc-bar" style={{ width: '46%' }} />
                <span class="sc-bar is-big" style={{ width: '70%' }} />
                <span class="sc-bar" style={{ width: '58%' }} />
            </div>
            {locked ? (
                <span class="sc-chip is-lock">
                    <Lock />
                    {phase === 'switch' ? t.makeLockedSwitch : t.makeLocked}
                </span>
            ) : (
                <button type="button" class="sc-say" title={t.pressNote} onClick={() => say(t.makeSay, 'make')}>
                    <Wave />«{makeMe}»
                </button>
            )}
        </section>
    );

    const firstName = phase === 'try' ? t.talk : phase === 'switch' ? t.switchTitle : computer ? t.stepComputer : t.stepStation;
    const names = playCard ? [firstName, t.play, t.make] : [firstName, t.make];
    /** The distance from one card to the next, their gap with it. */
    const stepOf = (list: HTMLElement): number => {
        const [one, two] = Array.from(list.children) as HTMLElement[];
        return one && two ? two.offsetLeft - one.offsetLeft : 0;
    };
    const show = (index: number): void => {
        const list = row.current;
        if (!list) return;
        const calm = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
        list.scrollTo({ left: index * stepOf(list), behavior: calm ? 'auto' : 'smooth' });
    };
    return (
        <section class={`sc${boxed ? ' is-boxed' : ''}`} aria-label={t.label}>
            <div class="sc-head">
                <span class="sc-label">{head}</span>
                <button type="button" class="sc-hide" aria-label={t.hide} onClick={hide}>
                    {boxed ? t.hideShort : t.hide}
                </button>
            </div>
            {notes}
            <div
                class="sc-row"
                ref={row}
                onScroll={(e) => {
                    const list = e.currentTarget as HTMLDivElement;
                    const step = stepOf(list);
                    if (step) setAt(Math.min(names.length - 1, Math.round(list.scrollLeft / step)));
                }}
            >
                {first}
                {playCard}
                {makeCard}
            </div>
            <div class="sc-dots">
                {names.map((title, index) => (
                    <button key={title} type="button" class={index === at ? 'is-on' : undefined} aria-label={title} aria-current={index === at ? 'true' : undefined} title={title} onClick={() => show(index)} />
                ))}
            </div>
            {failed}
        </section>
    );
}
