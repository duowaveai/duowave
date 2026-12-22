// «Примерка» (docs/plans/voice-creation.md, «Пульт: плитка, комета, «Примерка», посадка»; макет docs/design/voice-creation,
// шаги «Примерка», «Личное», «Ваше «да»», «На столе»). Окно собирает готовые части в одно место: та же плитка на кусочке
// стола (стенд) с примером данных — её место на столе ждёт пунктиром; фразы для колонки — нажать или сказать, ответ из
// примера; «Что ему нужно» — обычное можно сказать, личное только руками (пока поле открыто, микрофон выключен); «Что
// ему можно» — права, янтарь — то, что уходит из дома. Внизу — «Переделать…», «В черновики», «Только фразы» и тёмная
// «На стол» (лайм — только у микрофона); пустой обязательный ключ — вместо неё «Вставить ключ». Первую установку и новые права одобряют рукой:
// янтарная плашка «Станет: …» и «Одобрить и поставить · Enter» (голос можно подделать). Без новых прав «На стол» ставит
// сразу. Поставили — плитка садится на своё место настоящим листом с меткой «новый», и только теперь в ней ваши данные.
// A card stands as the desk will draw it, its look only a sky or a picture (docs/plans/desk-widgets.md, decisions 7 and
// 8: the pick of two looks went away); a window gets one look and «Другой вид», asked of the workshop's agent.
// A widget stands in the sizes it takes (question 8 Б, «Примерка»): a card in all of them at once, a self-drawn tile one
// at a time with the sizes as buttons. The size it lands in is marked, the app's own else wide; a click marks another,
// and «Поставить на стол» lands it in the marked one.

import type { ComponentChildren, VNode } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { DraftTrying, DraftView, InstallPlan, InstallReport, PhraseReport, api, can, problemOf, workshopChat } from '../api';
import { KLock, KMicOff, KPlay } from '../kit/icons';
import { Button, Chip, Chips, IconButton, Input, Kbd, Note, PageHead, Section, Segments, StatusDot } from '../kit/parts';
import { usePanel } from '../shell/context';
import { registerPlugin, unregisterPlugin } from '../shell/registry';
import type { SlotContribution } from '../shell/slot';
import { currentTheme, setTheme, useTheme } from '../shell/theme';
import { draftTheme, takeDraftTheme } from '../shell/theme-apply';
import { deskActions, deskOfDraft, useWidgets, type DeskWidget, type WidgetSize } from '../shell/widgets';
import { ask } from '../ui/confirm';
import { PermissionLines } from '../ui/rights-lines';
import { SettingInput } from '../ui/settings-fields';
import { announceLanded, askToMake, failed, missingKey, needsYes } from '../voice/creation';
import { onWorkshopChange, useAgentPlace } from '../voice/drafts';
import { useMicHold, useVoiceAction } from '../voice/phrases';
import { hideStrip, stripNow } from '../voice/strip';
import { putOnScreen, useScreenWidgets } from '../float/floats';
import { DraftWidgetPreview, madeByVoice, mayRunDraft, trustOwnDraft, trustedCode, windowFileOf } from './draft-preview';
import { plainCard } from '../cards/card';
import { CardSizeContext } from '../cards/parts';
import { boxOf } from './desk-cells';
import { SizePicture, sizeWord, WidgetFrame, WidgetSkeleton } from '../ui/widget';
import { DraftCardBox, useDraftCard } from '../cards/draft-card';
import { faceWord } from './draft-tile';
import { formatList, tr } from '../i18n';
import { byMode } from '../words';
import '../kit/areas/apps.css';
import '../kit/areas/fitting.css';

/** A card takes all four sizes; a tile what its manifest says, else these. */
const CARD_SIZES: WidgetSize[] = ['small', 'wide', 'tall', 'large'];
const TILE_SIZES: WidgetSize[] = ['small', 'wide', 'large'];
/** Тема на примерке — своя запись в реестре пульта, как у мастерской. */
const THEME_TRY = 'fitting.theme';

/** Фраза манифеста, как её пробуют: «добавь дело {task}» → «добавь дело пример». */
const sample = (template: string): string => template.replace(/\{[^}]+\}/g, 'пример').trim();
/** Фраза для людей: «добавь дело …». */
const shown = (template: string): string => template.replace(/\{[^}]+\}/g, '…').trim();

/** Что станет — словами плашки «Станет: …». */
function willBe(draft: DraftView, plan: InstallPlan): string {
    const parts: string[] = [];
    if (draft.meta.kind === 'widget') parts.push(tr.fitting.willWidget);
    else if (draft.meta.kind === 'theme') parts.push(tr.fitting.willTheme);
    else parts.push(draft.meta.kind === 'game' ? byMode(tr.fitting.willGameSpeaker, tr.fitting.willGameVoice) : byMode(tr.fitting.willSkillSpeaker, tr.fitting.willSkillVoice));
    if (plan.phrases.length) parts.push(byMode(tr.fitting.phrasesSpeaker, tr.fitting.phrasesVoice)(plan.phrases.length));
    const hosts = plan.hostsAdded.length ? plan.hostsAdded : [];
    const goes = hosts.length ? tr.fitting.willGoOnline(hosts.join(', ')) : '';
    const first = plan.first ? '' : plan.from ? tr.fitting.willVersion(plan.from, plan.to) : '';
    return `${formatList(parts)}.${goes}${first}`;
}

export function FittingSection() {
    const panel = usePanel();
    const id = panel.link.section === 'fitting' ? panel.link.tab : undefined;
    if (!can('plugins.manage')) return <Note>{tr.fitting.needManage}</Note>;
    if (!id) return <Note>{tr.fitting.nothingToTry}</Note>;
    return <Fitting key={id} id={id} yes={'yes' in panel.link.query} redo={'redo' in panel.link.query} screen={'screen' in panel.link.query} />;
}

function Fitting({ id, yes, redo, screen }: { id: string; yes: boolean; redo: boolean; screen: boolean }) {
    const panel = usePanel();
    const onScreen = useScreenWidgets();
    /** «На рабочий стол»: put on the desk, then on the computer's desktop too (the strip's «на рабочий стол» came here). */
    const alsoScreen = useRef(screen);
    const role = panel.role.role;
    const deskWidgets = useWidgets(role, panel.health);
    const cloud = useAgentPlace();
    const { theme } = useTheme();
    const [draft, setDraft] = useState<DraftView | null>(null);
    const [plan, setPlan] = useState<InstallPlan | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [values, setValues] = useState<Record<string, unknown>>({});
    const [privateOpen, setPrivateOpen] = useState(false);
    const [consent, setConsent] = useState(false);
    const [busy, setBusy] = useState<string | null>(null);
    const [trouble, setTrouble] = useState<string | null>(null);
    /** The size it lands in, picked here; none, the app's own (`marked`). */
    const [mark, setMark] = useState<WidgetSize | null>(null);
    // У приложения есть окно (раздел): «Развернуть» показывает его на том же примере (docs/plans/midi.md).
    const [hasWindow, setHasWindow] = useState(false);
    const [asWindow, setAsWindow] = useState(false);
    const [code, setCode] = useState<string | null>(null);
    const [widget, setWidget] = useState<SlotContribution | null>(null);
    const [tried, setTried] = useState<Record<string, PhraseReport | string>>({});
    const [redoOpen, setRedoOpen] = useState(redo);
    const [redoWords, setRedoWords] = useState('');
    const [themeBefore, setThemeBefore] = useState<string | null>(null);
    /** Примеренная тема: её временный id и тема до неё — для уборки, когда окно закрывают. */
    const trial = useRef<{ id: string; before: string } | null>(null);
    const [version, setVersion] = useState(0);
    const keyField = useRef<HTMLDivElement>(null);
    const askedYes = useRef(false);
    // Личное — только руками: пока поле ключа открыто, пульт не слушает.
    useMicHold(privateOpen);

    // Черновик и что изменит установка; перечитать, когда агент его поменял.
    useEffect(() => onWorkshopChange((draftId, change) => draftId === id && change !== 'agent' && setVersion((n) => n + 1)), [id]);
    useEffect(() => {
        let alive = true;
        api.workshopDraft(id)
            .then((view) => {
                if (!alive) return;
                setDraft(view);
                setValues((before) => {
                    const next = { ...before };
                    for (const need of view.needs) if (!(need.key in next)) next[need.key] = need.secret ? '' : (need.default ?? null);
                    return next;
                });
            })
            .catch((e) => alive && setProblem(problemOf(e)));
        api.installPlan(id)
            .then((answer) => alive && setPlan(answer))
            .catch((e) => alive && setProblem(problemOf(e)));
        return () => {
            alive = false;
        };
    }, [id, version]);
    // Код виджета работает в своём окошке, без прав пульта (docs/plans/bus.md, «Окошки»): показ без вопроса — и
    // у черновика, попрошенного у колонки.
    // A window of either kind: panel.js, else window.html.
    const windowFile = draft ? windowFileOf(draft.files) : null;
    useEffect(() => {
        if (!draft || !windowFile) return;
        void trustedCode(id, windowFile)
            .then((known) => known ?? trustOwnDraft(id, windowFile))
            .then(setCode);
    }, [draft?.meta.updated, version, windowFile]);
    // Тема на примерке уходит вместе с окном: закрыли, не поставив, — прежняя тема на месте (а не тема по умолчанию:
    // выбор оставался на временной, которой больше нет). Поставили — выбор уже на настоящей (shell/theme-apply.ts).
    // «Готово…» на полосе своё сказало: окно открыто.
    useEffect(() => {
        if (stripNow()?.kind === 'ready') hideStrip();
        return () => {
            const tried = trial.current;
            if (tried && currentTheme().id === tried.id) setTheme(tried.before);
            unregisterPlugin(THEME_TRY);
        };
    }, []);

    const plain = draft?.needs.filter((need) => !need.secret) ?? [];
    const secret = draft?.needs.filter((need) => need.secret) ?? [];
    /** Обычное — в пример (песочница); личное туда не идёт никогда. */
    const plainValues = Object.fromEntries(plain.map((need) => [need.key, values[need.key]]).filter(([, value]) => value !== null && value !== ''));
    const keyMissing = draft ? missingKey(draft, values) : false;
    const title = draft?.title?.trim() || id;
    const word = draft ? faceWord(draft) : tr.fitting.thing;
    // The sizes the made widget takes, and the one it lands in: picked here, else the app's own, else wide.
    const sizes: WidgetSize[] = widget?.sizes?.length ? widget.sizes : widget?.id.startsWith('card.') ? CARD_SIZES : TILE_SIZES;
    const marked: WidgetSize =
        mark && sizes.includes(mark) ? mark : widget?.size && sizes.includes(widget.size) ? widget.size : sizes.includes('wide') ? 'wide' : sizes[0];

    const act = async (name: string, run: () => Promise<unknown>) => {
        setBusy(name);
        setTrouble(null);
        try {
            await run();
        } catch (e) {
            setTrouble(failed(e));
        } finally {
            setBusy(null);
        }
    };

    /**
     * Посадка: на стол, метка «новый»; полоса — что колонка теперь знает. Made in a project's chat: on that project's
     * desk. The grid gives it the cells its dashed tile stood in (screens/desk-grid.tsx, `landingSpot`).
     */
    const land = (report: InstallReport) => {
        if (!draft || !plan) return;
        const desk = deskOfDraft(draft, role);
        let screenKey: string | null = null;
        if (draft.meta.kind === 'widget') {
            // Ключ той плитки, которую стол рисует (п. 47): примерка её знает — её; нет — плитка пакета на столе; ещё нет
            // и её — `main`, и стол переведёт запись на настоящую плитку, когда она появится (shell/widgets.ts repairedLayout).
            const found = widget ? `package.${id}.${widget.id}` : deskWidgets.find((entry) => entry.key.startsWith(`package.${id}.`))?.key;
            const key = found ?? `package.${id}.main`;
            deskActions(desk).land(key, marked);
            // The desktop's window needs the widget's real key, not `main`, which only holds a place on the desk.
            if (found && desktopToo) screenKey = found;
        }
        const onScreenKey = screenKey;
        announceLanded(
            title,
            plan.phrases.map(shown),
            {
                remove: () => void api.removePackage(id).catch(() => undefined),
                redo: () => panel.go('skills', 'workshop', id),
                again: () => panel.openAdd(),
            },
            onScreenKey ? { put: () => putOnScreen(onScreenKey, title, marked), chosen: alsoScreen.current } : undefined,
        );
        void report;
        // To the desk where the tile landed (owner 19.12: «Дом» is the hub's page now, not the desk).
        if (draft.project && desk !== role) panel.go('apps', 'desk', draft.project);
        else panel.go('desk');
    };

    /** Поставить: настройки — с установкой, до первого запуска; новые права — только с `approve` (нажатие). */
    const install = (approve: boolean, enable = true) =>
        act('install', async () => {
            const settings = Object.fromEntries(Object.entries(values).filter(([, value]) => value !== null && value !== ''));
            const report = await api.installDraft(id, approve, settings);
            if (!report.installed) {
                if (report.needsApproval) setConsent(true);
                else throw new Error(report.message);
                return;
            }
            if (!enable && report.package?.enabled) await api.disablePackage(id).catch(() => undefined);
            // Тему поставили — она и на пульте, примеряли её или нет: «Включить» у темы значит «пусть будет она».
            if (draft?.meta.kind === 'theme' && enable && (await takeDraftTheme(id))) {
                trial.current = null;
                setThemeBefore(null);
            }
            land(report);
        });

    /**
     * «На рабочий стол» — the computer's desktop too: a widget of the home's own desk (a project's desk has no desktop
     * windows), where the DuoWave app can put it there (Mac, Windows, Linux).
     */
    const desktopToo = onScreen.available && draft?.meta.kind === 'widget' && !draft.project;
    const toScreen = () => {
        alsoScreen.current = true;
        toDesk();
    };
    const onlyDesk = () => {
        alsoScreen.current = false;
        toDesk();
    };

    /** «На стол»: нет ключа — к полю ключа; нужно «да» — плашка «Станет…»; иначе — сразу. */
    const toDesk = () => {
        if (!draft || !plan) return;
        if (keyMissing) {
            // После окна: оно при открытии берёт фокус себе.
            window.setTimeout(() => keyField.current?.querySelector('input')?.focus(), 60);
            return;
        }
        if (needsYes(plan)) setConsent(true);
        else void install(false);
    };
    // Открыли «На стол» с плитки, полосы или колонки: окно сразу у «да» (или у ключа).
    useEffect(() => {
        if (!yes || askedYes.current || !draft || !plan) return;
        askedYes.current = true;
        toDesk();
    }, [yes, !!draft, !!plan]);
    // «Одобрить и поставить · Enter»: только нажатием.
    useEffect(() => {
        if (!consent) return;
        const onKey = (event: KeyboardEvent) => {
            if (event.key !== 'Enter' || event.isComposing || busy) return;
            const target = event.target as HTMLElement | null;
            if (target?.closest('textarea, input:not([type="checkbox"])')) return;
            event.preventDefault();
            void install(true);
        };
        window.addEventListener('keydown', onKey);
        return () => window.removeEventListener('keydown', onKey);
    }, [consent, busy, values, marked, widget]);

    const tryPhrase = (template: string) =>
        act(`phrase:${template}`, async () => {
            const report = await api.tryDraftPhrase(id, sample(template), { example: true, settings: plainValues });
            setTried((before) => ({ ...before, [template]: report }));
        });
    const park = () => act('park', () => api.parkDraft(id).then(() => panel.go('desk')));
    const again = (words: string) =>
        act('redo', async () => {
            await askToMake(words.trim() || tr.fitting.redoDefault, cloud, id);
            setRedoOpen(false);
            setRedoWords('');
            panel.go('desk');
        });
    const dropDraft = () =>
        void ask({ title: tr.fitting.dropTitle, text: tr.fitting.dropText(title), ok: tr.fitting.dropOk, danger: true }).then(
            (sure) => {
                if (sure) void act('drop', () => api.deleteDraft(id).then(() => panel.go('desk')));
            },
        );
    const tryTheme = () =>
        act('theme', async () => {
            const found = await draftTheme(id);
            if (!found) throw new Error(tr.fitting.noThemeInManifest);
            const before = themeBefore ?? theme.id;
            registerPlugin({ id: THEME_TRY, themes: [{ ...found, id: `fitting-${found.id}`, title: tr.fitting.themeTryTitle(found.title) }] });
            setTheme(`fitting-${found.id}`);
            setThemeBefore(before);
            trial.current = { id: `fitting-${found.id}`, before };
        });
    const untryTheme = () => {
        if (!themeBefore) return;
        // Прежняя — до снятия временной: иначе между ними мигнёт тема по умолчанию.
        setTheme(themeBefore);
        unregisterPlugin(THEME_TRY);
        setThemeBefore(null);
        trial.current = null;
    };
    /** «Другой вид» of a window: the agent makes its look again and keeps its data and what it does. */
    const otherLook = () =>
        act('other-look', async () => {
            let refused = '';
            try {
                await workshopChat(id, tr.fitting.otherLookAsk, false, (event) => {
                    if (event.type === 'error') refused = event.message;
                });
            } finally {
                setVersion((n) => n + 1);
            }
            if (refused) throw new Error(refused);
        });

    // Что на кнопках — то и говорите. «Одобрить и поставить» и поле ключа голосу недоступны.
    const ready = !!draft && !!plan && !consent;
    useVoiceAction(ready && !keyMissing ? tr.fitting.voice.toDesk : [], onlyDesk);
    useVoiceAction(ready && !keyMissing && desktopToo ? tr.fitting.voice.toScreen : [], toScreen);
    useVoiceAction(ready ? tr.fitting.voice.park : [], () => void park());
    useVoiceAction(ready ? tr.fitting.voice.redo : [], (rest) => (rest ? void again(rest) : setRedoOpen(true)));
    useVoiceAction(ready && !keyMissing ? tr.fitting.voice.onlyPhrases : [], () => (plan && needsYes(plan) ? setConsent(true) : void install(false, true)));
    useVoiceAction(ready ? tr.fitting.voice.tryIt : [], () => plan?.phrases[0] && void tryPhrase(plan.phrases[0]));
    // «маленький», «широкий», «высокий», «большой»: the size it lands in, when it takes it.
    const sized = ready && draft?.meta.kind === 'widget';
    useVoiceAction(sized && sizes.includes('small') ? tr.fitting.voice.sizeSmall : [], () => setMark('small'), false);
    useVoiceAction(sized && sizes.includes('wide') ? tr.fitting.voice.sizeWide : [], () => setMark('wide'), false);
    useVoiceAction(sized && sizes.includes('tall') ? tr.fitting.voice.sizeTall : [], () => setMark('tall'), false);
    useVoiceAction(sized && sizes.includes('large') ? tr.fitting.voice.sizeLarge : [], () => setMark('large'), false);
    useVoiceAction(consent ? tr.fitting.voice.cancel : [], () => setConsent(false));
    const windowed = !!draft && draft.meta.kind !== 'theme' && windowFile !== null;
    useVoiceAction(ready && windowed ? tr.fitting.voice.otherLook : [], () => void otherLook());
    // Обычные настройки голосом: «проект — Дом», «показывай три», — по названию настройки (основа его первого слова).
    const stems = plain.map((need) => {
        const first = need.title.toLowerCase().split(/\s+/)[0] ?? '';
        return { need, stem: first.slice(0, Math.max(4, first.length - 3)) };
    });
    useVoiceAction(ready ? stems.map((entry) => `~${entry.stem}`) : [], (rest, phrase) => {
        const need = stems.find((entry) => phrase.startsWith(entry.stem))?.need;
        if (!need || !rest) return;
        const value =
            need.type === 'number'
                ? Number(rest.replace(/[^\d]/g, '')) || wordNumber(rest)
                : need.options
                  ? need.options.find((option) => option.toLowerCase().startsWith(rest))
                  : rest;
        if (value !== undefined && value !== null && value !== '') setValues((before) => ({ ...before, [need.key]: value }));
    });

    if (problem && !draft) return <Note tone="danger">{problem}</Note>;
    if (!draft || !plan) return <p class="k-sub">{tr.fitting.openingDraft}</p>;

    const face = draft.meta.kind;
    const asked = draft.meta.by === 'voice' ? byMode(tr.fitting.askedSpeaker, tr.fitting.askedVoice) : null;
    const seconds = draft.meta.stage === 'ready' ? null : draft.meta.stage;
    const tile = (body: ComponentChildren) => (
        <div class="k-apps-fit-tile" style={{ width: asWindow ? '100%' : '340px' }}>
            {body}
        </div>
    );
    // A tile in the marked size's box, as the desk's grid will hold it; expanded, as a window.
    const boxed = (body: ComponentChildren) => (asWindow ? tile(body) : <SizeBox size={marked}>{body}</SizeBox>);
    // A card stands in all its sizes; a tile one at a time, its sizes as buttons.
    const isCard = !code && !windowFile;

    return (
        <div class="k-apps-fitting">
            <div class="k-apps-fit-chips">
                <Chips>
                    <Chip>
                        <StatusDot tone="run" />
                        {tr.fitting.madeByAgent}
                        {asked ? ` · ${asked}` : ''}
                    </Chip>
                    <Chip>{tr.fitting.draftNothingInstalled}</Chip>
                    {seconds && <Chip>{seconds === 'working' ? tr.fitting.agentStillWorking : seconds}</Chip>}
                </Chips>
                {/* The quiet ways out stand at the top with «Открыть код» (owner 19.12), not under the bar of actions. */}
                <div class="k-apps-fit-more">
                    <Button size="sm" kind="ghost" onClick={dropDraft}>
                        {tr.fitting.dropDraft}
                    </Button>
                    <Button size="sm" kind="ghost" onClick={() => panel.go('skills', 'workshop', id)}>
                        {byMode(tr.fitting.tryOnSpeaker, tr.fitting.tryOnVoice)}
                    </Button>
                    <Button size="sm" onClick={() => panel.go('skills', 'workshop', id)}>
                        {tr.fitting.openCode}
                    </Button>
                </div>
            </div>
            <div class="k-apps-fit">
                <div class="k-apps-fit-col">
                    <PageHead title={title} lead={draft.meta.note ?? `${word[0].toUpperCase()}${word.slice(1)}: ${draft.meta.asked}`} />
                    <div class="k-apps-stand">
                        <div class="k-apps-stand-top">
                            {face === 'widget' && !isCard && !asWindow && sizes.length > 1 && (
                                <Segments<WidgetSize>
                                    role="group"
                                    size="sm"
                                    label={tr.fitting.sizeLabel}
                                    value={marked}
                                    onChange={setMark}
                                    items={sizes.map((size) => ({ id: size, label: sizeWord(size) }))}
                                />
                            )}
                            <span class="k-small k-apps-stand-say">
                                {asWindow
                                    ? tr.fitting.standWindow
                                    : face === 'widget'
                                      ? isCard
                                          ? tr.fitting.standSizes
                                          : tr.fitting.standWidget
                                      : tr.fitting.standSample}
                            </span>
                            {windowed && (
                                <Button size="sm" busy={busy === 'other-look'} disabled={busy !== null} onClick={() => void otherLook()}>
                                    {busy === 'other-look' ? tr.fitting.otherLookBusy : tr.fitting.otherLook}
                                </Button>
                            )}
                            {hasWindow && (
                                <Button size="sm" aria-pressed={asWindow} onClick={() => setAsWindow(!asWindow)}>
                                    {asWindow ? tr.fitting.collapse : tr.fitting.expand}
                                </Button>
                            )}
                        </div>
                        {face === 'theme' ? (
                            tile(
                                <div class="k-apps-stack">
                                    <p class="k-small">{tr.fitting.themeVisible}</p>
                                    {themeBefore ? (
                                        <Button size="sm" onClick={untryTheme}>
                                            {tr.fitting.untryTheme}
                                        </Button>
                                    ) : (
                                        <Button size="sm" disabled={busy !== null} onClick={() => void tryTheme()}>
                                            {tr.fitting.tryTheme}
                                        </Button>
                                    )}
                                </div>,
                            )
                        ) : code ? (
                            boxed(
                                <DraftWidgetPreview
                                    id={id}
                                    nonce={draft.meta.updated + version}
                                    code={code}
                                    trying={{ example: true, settings: plainValues }}
                                    onWidget={setWidget}
                                    window={asWindow}
                                    onWindow={setHasWindow}
                                    size={asWindow ? undefined : marked}
                                />,
                            )
                        ) : windowFile ? (
                            tile(
                                <div class="k-apps-stack">
                                    <p class="k-small">{asked ? byMode(tr.fitting.askedSpeakerCode, tr.fitting.askedVoiceCode) : tr.fitting.loading}</p>
                                    {asked && (
                                        <Button size="sm" onClick={() => void mayRunDraft(id, windowFile).then(setCode)}>
                                            {tr.fitting.show}
                                        </Button>
                                    )}
                                </div>,
                            )
                        ) : (
                            <FittingCard
                                id={id}
                                title={title}
                                nonce={draft.meta.updated + version}
                                trying={{ example: true, settings: plainValues }}
                                onWidget={setWidget}
                                fallback={<p class="k-small">{(draft.meta.kind === 'theme' ? tr.fitting.noWidgetTheme : tr.fitting.noWidgetThing)(byMode(tr.fitting.onlyPhrasesSpeaker, tr.fitting.onlyPhrasesVoice))}</p>}
                                tile={tile}
                                mark={marked}
                                onMark={setMark}
                            />
                        )}
                        <span class="k-small k-apps-stand-note">{tr.fitting.sampleNote}</span>
                    </div>
                    {plan.phrases.length > 0 && (
                        <Section title={tr.fitting.hears} aside={tr.fitting.hearsHint} group>
                            {plan.phrases.map((template) => {
                                const answer = tried[template];
                                const said = typeof answer === 'string' ? answer : (answer?.speech ?? answer?.error ?? (answer?.matched ? tr.fitting.answeredNoSpeech : answer ? tr.fitting.unknownPhrase : null));
                                return (
                                    <div key={template} class="k-row is-compact">
                                        <IconButton icon={KPlay} size={14} label={tr.fitting.tryPhrase(shown(template))} disabled={busy !== null} onClick={() => void tryPhrase(template)} />
                                        <span class="k-row-main">
                                            <span class="k-row-t">«{shown(template)}»</span>
                                            {said && <span class="k-row-s">«{said}»</span>}
                                        </span>
                                    </div>
                                );
                            })}
                        </Section>
                    )}
                </div>
                <div class="k-apps-fit-col">
                    <Section title={tr.fitting.needs}>
                        <div class="k-apps-block">
                            {draft.needs.length === 0 && <p class="k-small">{tr.fitting.needsNothing}</p>}
                            {plain.length > 0 && (
                                <>
                                    <p class="k-small">
                                        <b>{tr.fitting.groupPlainBold}</b>
                                        {tr.fitting.groupPlainRest}
                                    </p>
                                    {plain.map((need) => (
                                        <label key={need.key} class="k-field">
                                            <span class="k-field-label">{need.title}</span>
                                            <SettingInput field={need} value={values[need.key]} busy={busy !== null} onChange={(value) => setValues((before) => ({ ...before, [need.key]: value }))} />
                                        </label>
                                    ))}
                                </>
                            )}
                            {secret.length > 0 && (
                                <>
                                    {plain.length > 0 && <hr class="k-divider" />}
                                    <p class="k-small k-apps-lock">
                                        <KLock size={13} />
                                        <span>
                                            <b>{tr.fitting.groupPrivateBold}</b>
                                            {tr.fitting.groupPrivateRest}
                                        </span>
                                    </p>
                                    <div
                                        ref={keyField}
                                        class={`k-apps-keys${privateOpen ? ' is-open' : ''}`}
                                        // Enter в поле ключа — «Готово»: поле закрывается, микрофон снова можно.
                                        onKeyDown={(event) => event.key === 'Enter' && (event.target as HTMLElement).blur()}
                                    >
                                        {secret.map((need) => (
                                            <label key={need.key} class="k-field">
                                                <span class="k-field-label">
                                                    {need.title}
                                                    {need.required ? '' : tr.fitting.optionalSuffix}
                                                </span>
                                                <SettingInput field={{ ...need, secret: true }} value={values[need.key]} busy={busy !== null} onChange={(value) => setValues((before) => ({ ...before, [need.key]: value }))} onPrivate={setPrivateOpen} />
                                            </label>
                                        ))}
                                    </div>
                                    <ul class="k-apps-private">
                                        {privateOpen && (
                                            <li class="is-mic">
                                                <KMicOff size={13} />
                                                {tr.fitting.micOffWhileKey}
                                            </li>
                                        )}
                                        <li>
                                            <StatusDot tone="ok" />
                                            {tr.fitting.staysInGateway}
                                        </li>
                                        <li>
                                            <StatusDot tone="ok" />
                                            {tr.fitting.agentCantSee}
                                        </li>
                                    </ul>
                                </>
                            )}
                        </div>
                    </Section>
                    <Section title={tr.fitting.allowed} aside={tr.fitting.youApprove}>
                        <div class="k-apps-block">
                            <PermissionLines plan={plan} needs={draft.needs} />
                        </div>
                    </Section>
                    {/* The decision at the end of the right column (owner 19.12): it never floats over the phrases. */}
                    {redoOpen && !consent && (
                        <form
                            class="k-apps-inline-form"
                            onSubmit={(event) => {
                                event.preventDefault();
                                void again(redoWords);
                            }}
                        >
                            <Input value={redoWords} placeholder={tr.fitting.redoPlaceholder} aria-label={tr.fitting.redoLabel} onInput={(event) => setRedoWords((event.target as HTMLInputElement).value)} />
                            <Button type="submit" busy={busy === 'redo'} disabled={busy !== null}>
                                {busy === 'redo' ? tr.fitting.handingToAgent : tr.fitting.redo}
                            </Button>
                        </form>
                    )}
                    <footer class="k-apps-foot">
                        {consent ? (
                            <div class="k-apps-will" role="group" aria-label={tr.fitting.approvalLabel}>
                                <p>
                                    <b>{tr.fitting.willBeLabel}</b> {willBe(draft, plan)}
                                    {tr.fitting.approveByHand}
                                </p>
                                <Button disabled={busy !== null} onClick={() => setConsent(false)}>
                                    {tr.fitting.cancel}
                                </Button>
                                <Button kind="dark" busy={busy === 'install'} disabled={busy !== null} autoFocus onClick={() => void install(true)}>
                                    {busy === 'install' ? tr.fitting.installing : tr.fitting.approveAndInstall}
                                    <Kbd>Enter</Kbd>
                                </Button>
                            </div>
                        ) : privateOpen ? (
                            <div class="k-apps-foot-say">
                                <KMicOff size={18} />
                                <p>
                                    <b>{tr.fitting.micOffBold}</b>
                                    {tr.fitting.keyByHand}
                                </p>
                                <Button
                                    kind="dark"
                                    // Нажатие не уводит фокус раньше времени: кнопка сама закрывает поле.
                                    onMouseDown={(event) => event.preventDefault()}
                                    onClick={() => (document.activeElement as HTMLElement | null)?.blur()}
                                >
                                    {tr.fitting.done}
                                </Button>
                            </div>
                        ) : (
                            <>
                                <div class="k-apps-foot-say">
                                    <p>
                                        {tr.fitting.sayButtons}{' '}
                                        {keyMissing ? (
                                            <>
                                                {tr.fitting.keyNotAloud}
                                                <b>{tr.fitting.keyByHandBold}</b>.
                                            </>
                                        ) : plain.length > 0 ? (
                                            <>
                                                {tr.fitting.orLike}
                                                <b>{tr.fitting.orLikeSay(plain[0].title.toLowerCase())}</b>
                                                {face === 'widget' && (
                                                    <>
                                                        , <b>{tr.fitting.orLikeSize}</b>
                                                    </>
                                                )}
                                                .
                                            </>
                                        ) : null}
                                    </p>
                                </div>
                                <Button disabled={busy !== null} onClick={() => setRedoOpen(!redoOpen)}>
                                    {tr.fitting.redoEllipsis}
                                </Button>
                                <Button disabled={busy !== null} onClick={() => void park()}>
                                    {tr.fitting.toDrafts}
                                </Button>
                                {keyMissing ? (
                                    <Button kind="dark" onClick={toDesk}>
                                        {tr.fitting.pasteKey}
                                    </Button>
                                ) : (
                                    <>
                                        {face === 'widget' && plan.phrases.length > 0 && (
                                            <Button disabled={busy !== null} onClick={() => (needsYes(plan) ? setConsent(true) : void install(false, true))}>
                                                {tr.fitting.onlyPhrases}
                                            </Button>
                                        )}
                                        {desktopToo && (
                                            <Button disabled={busy !== null} onClick={toScreen}>
                                                {tr.fitting.toScreen}
                                            </Button>
                                        )}
                                        <Button kind="dark" busy={busy === 'install'} disabled={busy !== null} onClick={onlyDesk}>
                                            {busy === 'install' ? tr.fitting.installing : face === 'widget' ? tr.fitting.toDesk : tr.fitting.enable}
                                        </Button>
                                    </>
                                )}
                            </>
                        )}
                    </footer>
                </div>
            </div>
            {trouble && <Note tone="danger">{trouble}</Note>}
        </div>
    );
}

/**
 * The draft's card on the stand (cards/draft-card.tsx) in all four sizes, as each will stand on the desk: its look only
 * when it means something there, a sky or a picture (docs/plans/desk-widgets.md, decision 7). One look: the pick of two
 * went away (decision 8). A card with `plain` in its spec stands without its look. The marked size is the one it lands
 * in; a click on another marks it (its buttons still work, on the example).
 */
function FittingCard({
    id,
    title,
    nonce,
    trying,
    onWidget,
    fallback,
    tile,
    mark,
    onMark,
}: {
    id: string;
    title: string;
    nonce: number;
    trying: DraftTrying;
    onWidget: (contribution: SlotContribution) => void;
    fallback: ComponentChildren;
    tile: (body: ComponentChildren) => VNode;
    mark: WidgetSize;
    onMark: (size: WidgetSize) => void;
}) {
    const { spec, card, error, busy, tap } = useDraftCard(id, nonce, trying, onWidget);
    if (spec === null) return tile(fallback);
    const shown = card && spec?.plain ? plainCard(card) : card;
    const sample: DeskWidget = {
        id: `card.${spec?.id ?? 'main'}`,
        key: `preview.${id}`,
        plugin: `package.${id}`,
        title: spec?.title ?? title,
        size: mark,
        sizes: CARD_SIZES,
        initial: true,
        Component: () => null,
    };
    return (
        <div class="k-apps-sizes" role="radiogroup" aria-label={tr.fitting.sizeLabel}>
            {CARD_SIZES.map((size) => (
                <div key={size} class={`k-apps-size${size === mark ? ' is-marked' : ''}`}>
                    {/* A click anywhere on it marks it; its own buttons still do what they do. */}
                    <div onClickCapture={() => onMark(size)}>
                        <SizeBox size={size}>
                            <WidgetFrame widget={sample} size={size} placed>
                                <CardSizeContext.Provider value={size}>
                                    {spec === undefined ? <WidgetSkeleton /> : <DraftCardBox id={id} card={shown} error={error} busy={busy} tap={tap} desk />}
                                </CardSizeContext.Provider>
                            </WidgetFrame>
                        </SizeBox>
                    </div>
                    <button type="button" class="k-apps-size-name" role="radio" aria-checked={size === mark} onClick={() => onMark(size)}>
                        <SizePicture size={size} />
                        {sizeWord(size)}
                        {size === mark && <span class="k-apps-size-lands">{tr.fitting.landsInSize}</span>}
                    </button>
                </div>
            ))}
        </div>
    );
}

/** A size's box, as the desk's grid gives it: 168 or 352 points a side. */
function SizeBox({ size, children }: { size: WidgetSize; children: ComponentChildren }) {
    const box = boxOf(size);
    return (
        <div class="desk-cell k-apps-size-box" style={{ width: `${box.w}px`, height: `${box.h}px` }}>
            {children}
        </div>
    );
}

/** «три» → 3: числа словами, что говорят о настройках. */
function wordNumber(text: string): number | null {
    const words: Record<string, number> = { один: 1, одну: 1, два: 2, две: 2, три: 3, четыре: 4, пять: 5, шесть: 6, семь: 7, восемь: 8, девять: 9, десять: 10 };
    const found = text.split(/\s+/).find((word) => word in words);
    return found ? words[found] : null;
}
