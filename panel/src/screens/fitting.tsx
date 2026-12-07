// «Примерка» (docs/plans/voice-creation.md, «Пульт: плитка, комета, «Примерка», посадка»; макет docs/design/voice-creation,
// шаги «Примерка», «Личное», «Ваше «да»», «На столе»). Окно собирает готовые части в одно место: та же плитка на кусочке
// стола (стенд) с примером данных — её место на столе ждёт пунктиром; фразы для колонки — нажать или сказать, ответ из
// примера; «Что ему нужно» — обычное можно сказать, личное только руками (пока поле открыто, микрофон выключен); «Что
// ему можно» — права, янтарь — то, что уходит из дома. Внизу — «Переделать…», «В черновики», «Только фразы» и тёмная
// «На стол» (лайм — только у микрофона); пустой обязательный ключ — вместо неё «Вставить ключ». Первую установку и новые права одобряют рукой:
// янтарная плашка «Станет: …» и «Одобрить и поставить · Enter» (голос можно подделать). Без новых прав «На стол» ставит
// сразу. Поставили — плитка садится на своё место настоящим листом с меткой «новый», и только теперь в ней ваши данные.
// A card with its own look stands twice, «Просто, в теме» and «Нарядно», and one tap picks; a window gets one look and
// «Другой вид», asked of the workshop's agent (docs/plans/widgets-apps.md, «Two looks in «Примерка»»).

import type { ComponentChildren, VNode } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { DraftTrying, DraftView, InstallPlan, InstallReport, PhraseReport, api, can, problemOf, workshopChat } from '../api';
import { KCheck, KLock, KMicOff, KPlay } from '../kit/icons';
import { Button, Chip, ChipButton, Chips, IconButton, Input, Kbd, Note, PageHead, Section, Segments, StatusDot } from '../kit/parts';
import { usePanel } from '../shell/context';
import { registerPlugin, unregisterPlugin } from '../shell/registry';
import type { SlotContribution } from '../shell/slot';
import { currentTheme, setTheme, useTheme } from '../shell/theme';
import { draftTheme, takeDraftTheme } from '../shell/theme-apply';
import { deskActions, deskOfDraft, shownDesk, useWidgets } from '../shell/widgets';
import { ask } from '../ui/confirm';
import { PermissionLines } from '../ui/rights-lines';
import { SettingInput } from '../ui/settings-fields';
import { announceLanded, askToMake, failed, missingKey, needsYes } from '../voice/creation';
import { onWorkshopChange, useAgentPlace } from '../voice/drafts';
import { useMicHold, useVoiceAction } from '../voice/phrases';
import { hideStrip, stripNow } from '../voice/strip';
import { placeOnCanvas } from './desk-canvas';
import { DraftWidgetPreview, madeByVoice, mayRunDraft, trustOwnDraft, trustedCode, windowFileOf } from './draft-preview';
import { type CardData, plainCard } from '../cards/card';
import { DraftCardBox, useDraftCard } from '../cards/draft-card';
import { lookOf } from '../cards/look';
import { faceWord } from './draft-tile';
import { formatList, tr } from '../i18n';
import { byMode } from '../words';
import '../kit/areas/apps.css';

/** Ширина плитки на столе: так она встанет. */
const WIDTHS = { narrow: 240, normal: 300, wide: 420 } as const;
type Width = keyof typeof WIDTHS;
const widthWords = (): Record<Width, string> => ({ narrow: tr.fitting.widthNarrow, normal: tr.fitting.widthNormal, wide: tr.fitting.widthWide });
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
    return <Fitting key={id} id={id} yes={'yes' in panel.link.query} redo={'redo' in panel.link.query} />;
}

function Fitting({ id, yes, redo }: { id: string; yes: boolean; redo: boolean }) {
    const panel = usePanel();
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
    const [width, setWidth] = useState<Width>('normal');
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
    // A card with its own look stands twice: the look picked here (before the manifest is read again), and whether
    // the stand shows two looks now.
    const [lookPick, setLookPick] = useState<LookPick | null>(null);
    const [looks, setLooks] = useState(false);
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
     * Посадка: на стол на место плитки, метка «новый»; полоса — что колонка теперь знает. Made in a project's chat: on
     * that project's desk, at the tile only when that desk is the one on screen.
     */
    const land = (report: InstallReport) => {
        if (!draft || !plan) return;
        const desk = deskOfDraft(draft, role);
        if (draft.meta.kind === 'widget') {
            // Ключ той плитки, которую стол рисует (п. 47): примерка её знает — её; нет — плитка пакета на столе; ещё нет
            // и её — `main`, и стол переведёт запись на настоящую плитку, когда она появится (shell/widgets.ts repairedLayout).
            const key = widget
                ? `package.${id}.${widget.id}`
                : (deskWidgets.find((entry) => entry.key.startsWith(`package.${id}.`))?.key ?? `package.${id}.main`);
            const spot = shownDesk() === desk ? placeOnCanvas(document.querySelector('.draft-tile, .draft-slot')) : null;
            deskActions(desk).land(key, spot ? { ...spot, w: WIDTHS[width] } : undefined);
        }
        announceLanded(title, plan.phrases.map(shown), {
            remove: () => void api.removePackage(id).catch(() => undefined),
            redo: () => panel.go('skills', 'workshop', id),
            again: () => panel.openAdd(),
        });
        void report;
        if (draft.project && desk !== role) panel.go('apps', 'desk', draft.project);
        else panel.go('home');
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
    }, [consent, busy, values, width, widget]);

    const tryPhrase = (template: string) =>
        act(`phrase:${template}`, async () => {
            const report = await api.tryDraftPhrase(id, sample(template), { example: true, settings: plainValues });
            setTried((before) => ({ ...before, [template]: report }));
        });
    const park = () => act('park', () => api.parkDraft(id).then(() => panel.go('home')));
    const again = (words: string) =>
        act('redo', async () => {
            await askToMake(words.trim() || tr.fitting.redoDefault, cloud, id);
            setRedoOpen(false);
            setRedoWords('');
            panel.go('home');
        });
    const dropDraft = () =>
        void ask({ title: tr.fitting.dropTitle, text: tr.fitting.dropText(title), ok: tr.fitting.dropOk, danger: true }).then(
            (sure) => {
                if (sure) void act('drop', () => api.deleteDraft(id).then(() => panel.go('home')));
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
    /**
     * One tap picks a card's look (docs/plans/widgets-apps.md, «Two looks in «Примерка»»): the gateway marks the
     * draft's cards `plain` or not and keeps the pick for the home's taste. The same pick twice is asked once.
     */
    const pickLook = (pick: LookPick) => {
        if (pick === lookPick || busy !== null) return;
        const before = lookPick;
        setLookPick(pick);
        void act('look', async () => {
            try {
                setDraft(await api.pickDraftLook(id, pick));
                setVersion((n) => n + 1);
            } catch (e) {
                setLookPick(before);
                throw e;
            }
        });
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
    useVoiceAction(ready && !keyMissing ? tr.fitting.voice.toDesk : [], toDesk);
    useVoiceAction(ready ? tr.fitting.voice.park : [], () => void park());
    useVoiceAction(ready ? tr.fitting.voice.redo : [], (rest) => (rest ? void again(rest) : setRedoOpen(true)));
    useVoiceAction(ready && !keyMissing ? tr.fitting.voice.onlyPhrases : [], () => (plan && needsYes(plan) ? setConsent(true) : void install(false, true)));
    useVoiceAction(ready ? tr.fitting.voice.tryIt : [], () => plan?.phrases[0] && void tryPhrase(plan.phrases[0]));
    useVoiceAction(ready ? tr.fitting.voice.narrow : [], () => setWidth('narrow'), false);
    useVoiceAction(ready ? tr.fitting.voice.normal : [], () => setWidth('normal'), false);
    useVoiceAction(ready ? tr.fitting.voice.wide : [], () => setWidth('wide'), false);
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
        <div class="k-apps-fit-tile" style={{ width: asWindow ? '100%' : `${face === 'widget' ? WIDTHS[width] : 340}px` }}>
            {body}
        </div>
    );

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
                <Button size="sm" onClick={() => panel.go('skills', 'workshop', id)}>
                    {tr.fitting.openCode}
                </Button>
            </div>
            <div class="k-apps-fit">
                <div class="k-apps-fit-col">
                    <PageHead title={title} lead={draft.meta.note ?? `${word[0].toUpperCase()}${word.slice(1)}: ${draft.meta.asked}`} />
                    <div class="k-apps-stand">
                        <div class="k-apps-stand-top">
                            {face === 'widget' && (
                                <Segments<Width>
                                    role="group"
                                    size="sm"
                                    label={tr.fitting.widthLabel}
                                    value={width}
                                    onChange={setWidth}
                                    items={(Object.keys(WIDTHS) as Width[]).map((entry) => ({ id: entry, label: widthWords()[entry] }))}
                                />
                            )}
                            <span class="k-small k-apps-stand-say">
                                {asWindow ? tr.fitting.standWindow : looks ? tr.fitting.standLooks : face === 'widget' ? tr.fitting.standWidget : tr.fitting.standSample}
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
                            tile(
                                <DraftWidgetPreview
                                    id={id}
                                    nonce={draft.meta.updated + version}
                                    code={code}
                                    trying={{ example: true, settings: plainValues }}
                                    onWidget={setWidget}
                                    window={asWindow}
                                    onWindow={setHasWindow}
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
                                nonce={draft.meta.updated + version}
                                trying={{ example: true, settings: plainValues }}
                                onWidget={setWidget}
                                fallback={<p class="k-small">{(draft.meta.kind === 'theme' ? tr.fitting.noWidgetTheme : tr.fitting.noWidgetThing)(byMode(tr.fitting.onlyPhrasesSpeaker, tr.fitting.onlyPhrasesVoice))}</p>}
                                tile={tile}
                                picked={lookPick}
                                onPick={pickLook}
                                onLooks={setLooks}
                                disabled={busy !== null}
                                voice={ready}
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
                </div>
            </div>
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
                                        <b>{tr.fitting.orLikeSay(plain[0].title.toLowerCase())}</b>, <b>{tr.fitting.orLikeWider}</b>.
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
                                <Button kind="dark" busy={busy === 'install'} disabled={busy !== null} onClick={toDesk}>
                                    {busy === 'install' ? tr.fitting.installing : face === 'widget' ? tr.fitting.toDesk : tr.fitting.enable}
                                </Button>
                            </>
                        )}
                    </>
                )}
            </footer>
            <div class="k-apps-fit-more">
                <Button size="sm" kind="ghost" onClick={() => panel.go('skills', 'workshop', id)}>
                    {byMode(tr.fitting.tryOnSpeaker, tr.fitting.tryOnVoice)}
                </Button>
                <Button size="sm" kind="ghost" onClick={dropDraft}>
                    {tr.fitting.dropDraft}
                </Button>
            </div>
            {trouble && <Note tone="danger">{trouble}</Note>}
        </div>
    );
}

type LookPick = 'plain' | 'dressy';

/**
 * The draft's card on the stand (cards/draft-card.tsx). A card with its own `look` stands twice (docs/plans/
 * widgets-apps.md, «Two looks in «Примерка»»): «Просто, в теме» without the look and «Нарядно» as it was made, the same
 * data and taps in both. A tap on a look's chip picks it. Before any pick the card stands as its manifest says: dressy,
 * or plain when its spec has `plain`. `picked`: the pick just made, before the manifest is read again.
 */
function FittingCard({
    id,
    nonce,
    trying,
    onWidget,
    fallback,
    tile,
    picked,
    onPick,
    onLooks,
    disabled,
    voice,
}: {
    id: string;
    nonce: number;
    trying: DraftTrying;
    onWidget: (contribution: SlotContribution) => void;
    fallback: ComponentChildren;
    tile: (body: ComponentChildren) => VNode;
    picked: LookPick | null;
    onPick: (pick: LookPick) => void;
    onLooks: (two: boolean) => void;
    disabled: boolean;
    voice: boolean;
}) {
    const { spec, card, error, busy, tap } = useDraftCard(id, nonce, trying, onWidget);
    // Two looks only when the card's look paints something: an empty or broken one would stand twice the same.
    const two = !!spec && !!card && lookOf(card.look) !== null;
    useEffect(() => {
        onLooks(two);
        return () => onLooks(false);
    }, [two]);
    useVoiceAction(two && voice ? tr.fitting.voice.plain : [], () => onPick('plain'));
    useVoiceAction(two && voice ? tr.fitting.voice.dressy : [], () => onPick('dressy'));
    if (spec === undefined) return tile(<p class="k-small">{tr.cards.loadingCard}</p>);
    if (spec === null) return tile(fallback);
    if (!two || !card) return tile(<DraftCardBox id={id} card={card && spec.plain ? plainCard(card) : card} error={error} busy={busy} tap={tap} />);
    const now: LookPick = picked ?? (spec.plain ? 'plain' : 'dressy');
    const looks: Array<{ pick: LookPick; label: string; card: CardData }> = [
        { pick: 'plain', label: tr.fitting.lookPlain, card: plainCard(card) },
        { pick: 'dressy', label: tr.fitting.lookDressy, card },
    ];
    return (
        <div class="k-apps-looks" role="group" aria-label={tr.fitting.looksLabel}>
            {looks.map((look) => (
                <div key={look.pick} class={`k-apps-look${now === look.pick ? ' is-picked' : ''}`}>
                    <ChipButton selected={now === look.pick} icon={now === look.pick ? <KCheck size={14} /> : undefined} disabled={disabled} onClick={() => onPick(look.pick)}>
                        {look.label}
                    </ChipButton>
                    {tile(<DraftCardBox id={id} card={look.card} error={error} busy={busy} tap={tap} />)}
                </div>
            ))}
        </div>
    );
}

/** «три» → 3: числа словами, что говорят о настройках. */
function wordNumber(text: string): number | null {
    const words: Record<string, number> = { один: 1, одну: 1, два: 2, две: 2, три: 3, четыре: 4, пять: 5, шесть: 6, семь: 7, восемь: 8, девять: 9, десять: 10 };
    const found = text.split(/\s+/).find((word) => word in words);
    return found ? words[found] : null;
}
