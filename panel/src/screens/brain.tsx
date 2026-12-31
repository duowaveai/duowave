// «Мышление» (docs/plans/settings-simple.md): who thinks over the answers. In sight: who answers and who decides fast, both
// in one window; the AI accounts, the services with their keys and sign-ins, a model found on this computer, «Добавить»; the
// spend. In «Дополнительно»: the backup, how long Claude thinks, «Чутьё», where it runs now, a question to the model and
// what it knows now. Every account and every choice opens its window. Keys never come to the panel, only their tail.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import {
    type AccountPage,
    BrainPick,
    BrainView,
    DeciderKind,
    DeciderView,
    LlmEffort,
    LocalBrainView,
    OnLimit,
    ProviderCheck,
    ProviderPreset,
    ProviderQuota,
    type ProviderSubscription,
    ProviderView,
    type SubscriptionPocket,
    api,
    can,
    problemOf,
} from '../api';
import { BRANDS, type BrandId } from '../brand-icons';
import { placeIcon, placeTitle, useHelpers } from '../helpers';
import { useHomeDevices, useOwnHealth, useThisDevice } from '../home-devices';
import { formatDate, formatList, formatNumber, locale, tr } from '../i18n';
import { modelName } from './model-name';
import { type ComboGroup, type ComboOption, ModelCombo } from './model-combo';
import { inviteCode } from '../invite-code';
import { KBulb, KChat, KCheck, KClock, KDevices, KInfo, KKey, KPlus, KShield, type KIcon } from '../kit/icons';
import { More } from '../kit/more';
import { Button, Chip, ChipButton, Chips, DangerRow, Field, Input, Note, Progress, Row, RowGroup, Section, SkeletonRows, State, StatusDot, Tile, type Tone } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { useWhereChoice } from './where-choice';
import { clock } from '../time';
import { BrandMark } from '../ui/brand';
import { ask } from '../ui/confirm';
import { DuoWaveMark } from '../ui/duowave';
import { inPhoneApp } from '../phone-app';
import { openAccountPage } from '../ui/account-page';
import { SaveBar, Sheet } from '../ui/sheet';
import { useSignIn } from '../ui/sign-in';
import { byMode } from '../words';
import { AskSheet } from './ask';
import { backupIdle, backupOf, backupPlace, backupShown, blankBackups, parsePick, pickValue } from './brain-backup';
import { accessLine, accessWarning, advisedOf } from './brain-connect';
import '../kit/areas/set-main.css';
import '../ui/brain-model.css';

/** What a window or the page says after an action: done, worth a look, failed. */
interface Said {
    notice?: string;
    warning?: string;
    error?: string;
}

function SaidNote({ said }: { said?: Said }) {
    if (said?.error) return <Note tone="danger">{said.error}</Note>;
    if (said?.warning) return <Note tone="warn">{said.warning}</Note>;
    if (said?.notice) return <Note>{said.notice}</Note>;
    return null;
}

// The board draws it and the kit has not: who answers (a spark).
const lineIcon =
    (d: string): KIcon =>
    ({ size = 18, class: cls }) => (
        <svg aria-hidden="true" class={cls} width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            <path d={d} />
        </svg>
    );
const KSpark = lineIcon('M12 4l1.8 5.2L19 11l-5.2 1.8L12 18l-1.8-5.2L5 11l5.2-1.8L12 4z');
/** A fork in the road: the decision model says which way a phrase goes. */
const KFork = lineIcon('M12 21v-7M12 14L6 8V3M12 14l6-6V3');

/** How deep Claude thinks: three plain steps of the five effort levels. */
const efforts = (): Array<{ id: LlmEffort; name: string; sub: string }> => [
    { id: 'low', name: tr.brain.effortLowName, sub: tr.brain.effortLowSub },
    { id: 'medium', name: tr.brain.effortMediumName, sub: tr.brain.effortMediumSub },
    { id: 'high', name: tr.brain.effortHighName, sub: tr.brain.effortHighSub },
];

/** The service's mark: its brand, DuoWave's own mark, the first letter of its name, else a key. */
export function ProviderMark({ brand, title, big }: { brand?: string; title?: string; big?: boolean }) {
    if (brand === 'duowave') return <DuoWaveMark size={big ? 30 : 22} />;
    if (brand && brand in BRANDS) return <BrandMark id={brand as BrandId} size={big ? 22 : 16} />;
    const letter = title?.trim().charAt(0).toUpperCase();
    if (letter) return <span class="k-set-main-letter">{letter}</span>;
    return <KKey size={big ? 20 : 16} />;
}

/** The round tile of an account's row (board `SetModel`): the service's mark on white with a thin ring. */
export function ProviderIcon({ brand, title, big }: { brand?: string; title?: string; big?: boolean }) {
    return (
        <Tile round size={big ? 'lg' : undefined}>
            <ProviderMark brand={brand} title={title} big={big} />
        </Tile>
    );
}

/** The last check in words. */
export function checkWords(check: ProviderCheck | null): { text: string; ok: boolean | null } {
    const t = tr.brain;
    if (!check) return { text: t.notChecked, ok: null };
    if (!check.ok) return { text: check.problem ?? t.notWorking, ok: false };
    const seconds = check.firstWordMs !== undefined ? formatNumber(check.firstWordMs / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) : '';
    return { text: t.checkOk(seconds, !!check.tools), ok: true };
}

/** The last check as a row: «Работает» and under it how fast and whether it uses tools; failed — the reason under it. */
function checkRow(check: ProviderCheck | null): { title: string; sub?: string } {
    const t = tr.brain;
    if (!check) return { title: t.notChecked };
    if (!check.ok) return { title: t.notWorking, sub: check.problem };
    const seconds = check.firstWordMs !== undefined ? formatNumber(check.firstWordMs / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 }) : '';
    return { title: t.works, sub: t.checkSub(seconds, !!check.tools) };
}

/** A provider's models to choose from: what it named, else the checked one and its preset's advice. */
function modelsOf(provider: ProviderView, presets: ProviderPreset[]): string[] {
    const preset = presets.find((entry) => entry.id === provider.preset);
    const fromPreset = preset?.suggested ? [preset.suggested.fast, preset.suggested.smart, ...(preset.suggested.more ?? [])] : [];
    const listed = provider.models.length ? provider.models : fromPreset;
    return [...new Set([...listed, ...(provider.check?.model ? [provider.check.model] : [])].filter(Boolean))];
}

/**
 * The line under a model in a list (owner 19.12, variant Б): fast or smart as its service advises, where it thinks
 * (at home it is free and needs no internet), and its id as the service names it.
 */
function modelHint(provider: ProviderView, model: string, presets: ProviderPreset[]): string {
    const t = tr.brain;
    const preset = presets.find((entry) => entry.id === provider.preset);
    const suggested = advisedOf(provider, preset);
    const cheaper = preset?.suggested?.more?.[0];
    const home = provider.local || provider.helper?.kind === 'home';
    const parts = [
        ...(suggested?.fast === model ? [t.hintFast] : suggested?.smart === model ? [t.hintSmart] : provider.preset === 'claude' && cheaper === model ? [t.hintCheaper] : []),
        home ? t.hintHome : t.hintCloud,
        ...(modelName(model) !== model ? [model] : []),
    ];
    const line = parts.join(' · ');
    return line.charAt(0).toLocaleUpperCase() + line.slice(1);
}

/** An address in the home network or on this Mac: the questions do not leave the home (as isLocalUrl of the gateway). */
function isHomeAddress(url: string): boolean {
    try {
        const host = new URL(url).hostname.replace(/^\[|\]$/g, '');
        if (host === 'localhost' || host === '::1' || /\.(local|lan|home\.arpa)$/.test(host)) return true;
        const [a, b] = host.split('.').map(Number);
        return a === 127 || a === 10 || (a === 192 && b === 168) || (a === 172 && b >= 16 && b <= 31);
    } catch {
        return false;
    }
}

const isUp = (helper: NonNullable<ProviderView['helper']>) => helper.state === 'up' || helper.state === 'self';

/** Everything the row and the window of one account say about it. */
interface Facts {
    words: { text: string; ok: boolean | null };
    /** The fast or the smart model is one of its. */
    answering: boolean;
    backup: boolean;
    models: string[];
    preset?: ProviderPreset;
    via?: ProviderPreset['signIn'];
    /** Signed in (an account) or has a key. */
    signedIn: boolean;
    /** DuoWave never signed in: the invite code may be typed first. */
    dwFresh: boolean;
    /** DuoWave's invite code waits for the sign-in: the sign-in brings the gift. */
    gift: boolean;
    /** A helper's model: the gateway keeps its row, its address and key are on the device's page. */
    managed: boolean;
    /** Its account waits for a sign-in. */
    needsSignIn: boolean;
    /** The one thing to look at: a limit, the access, a sign-in, no key, a failed check. */
    problem?: Said & { word: string; tone: Tone };
}

function factsOf(provider: ProviderView, view: BrainView): Facts {
    const t = tr.brain;
    const { choice, presets } = view;
    const words = checkWords(provider.check);
    const preset = presets.find((entry) => entry.id === provider.preset);
    const via = preset?.signIn;
    const account = provider.account;
    const access = provider.access;
    const signedIn = account ? account.signedIn : provider.key.set;
    const dwFresh = provider.preset === 'duowave' && !signedIn && !access;
    const managed = !!provider.helper && !provider.helper.builtin && provider.preset === 'helper';
    const backup = choice.backup?.provider === provider.id;
    // While its limit holds the questions go to the backup, if there is one beside it.
    const otherBackup = !!choice.backup && choice.backup.provider !== provider.id;
    const accessNote = access && accessWarning(access);
    const service = via?.with ?? provider.title;
    const problem: Facts['problem'] = provider.limit
        ? { warning: otherBackup ? `${provider.limit.words} ${t.limitBackup}` : provider.limit.words, word: t.stateLimit, tone: 'warn' }
        : accessNote
          ? { warning: accessNote, word: access?.active ? t.stateLimit : t.stateBroken, tone: 'warn' }
          : account && !account.signedIn
            ? { warning: `${t.notSignedIn(service)}.`, word: t.stateSignIn, tone: 'warn' }
            : account?.problem === 'limit'
              ? { warning: t.planLimit(service), word: t.stateLimit, tone: 'warn' }
              : !managed && provider.needsKey && !provider.key.set
                ? { warning: via ? t.noKeyVia(via.with) : t.noKeyPlain, word: t.keyNone.toLowerCase(), tone: 'warn' }
                : words.ok === false
                  ? { error: words.text, word: t.stateBroken, tone: 'danger' }
                  : undefined;
    return {
        words,
        answering: [choice.fast, choice.smart].some((pick) => pick?.provider === provider.id),
        backup,
        models: modelsOf(provider, presets),
        preset,
        via,
        signedIn,
        dwFresh,
        gift: dwFresh && !!view.invite,
        managed,
        needsSignIn: !!account && !account.signedIn,
        problem,
    };
}

/** The line under an account's name (board `SetModel`): what it is now, «Используется» first when it answers. */
function rowSub(provider: ProviderView, facts: Facts): string {
    const t = tr.brain;
    const helper = provider.helper;
    if (facts.managed && helper) return t.helperModel(helper.kind === 'home' ? t.helperHome : helper.kind === 'own' ? t.helperOwn : t.helperCloud, isUp(helper));
    if (facts.needsSignIn) return facts.via?.keyless ? t.planSub : t.notSignedIn(facts.via?.with ?? provider.title);
    if (provider.limit) return provider.limit.words;
    if (facts.problem?.error) return facts.problem.error;
    const what = provider.access
        ? accessLine(provider.access)
        : provider.account
          ? t.signedInWord
          : provider.local && !provider.key.set
            ? t.worksHomeWord
            : provider.key.set
              ? t.keySavedWord
              : provider.needsKey
                ? t.noKeySub
                : facts.words.text;
    const decision = (provider.decisionModels ?? []).length;
    if (facts.problem) return what;
    if (facts.models.length > 0) return `${what} · ${t.modelsCount(facts.models.length)}`;
    return decision > 0 ? `${what} · ${t.decisionCount(decision)}` : what;
}

/** What the row «Модель решений» says: who decides the short questions about a phrase now. */
function deciderRowWords(decider: DeciderView | null): string {
    const t = tr.brain;
    if (!decider?.model) return t.deciderRowNone;
    if (decider.checking) return t.deciderChecking;
    if (!decider.kinds.some((kind) => kind.check)) return t.deciderNotChecked;
    const on = decider.kinds.filter((kind) => kind.mode === 'on').length;
    return on === 0 ? t.deciderRowFailed : on === decider.kinds.length ? t.deciderRowAll : t.deciderRowSome;
}

/** One kind of question in the decision model's window: it decides, it did not pass its check, it is being checked. */
function deciderKindWords(kind: DeciderKind, checking: boolean): string {
    const t = tr.brain;
    const check = kind.check;
    if (!check) return checking ? t.deciderChecking : t.deciderNotChecked;
    if (check.total === 0) return t.deciderNoPhrases;
    return kind.mode === 'on' ? t.deciderOn(check.right, check.total) : t.deciderFailed(check.right, check.total);
}

/** One choice of a list: a model, the backup, a step of thinking. The chosen one has the dark mark. */
export function OptionRow({ checked, title, sub, disabled, onPick }: { checked: boolean; title: ComponentChildren; sub?: ComponentChildren; disabled?: boolean; onPick: () => void }) {
    return (
        <button type="button" role="radio" aria-checked={checked} class="k-set-main-option" disabled={disabled} onClick={() => !checked && onPick()}>
            <span class="k-set-main-option-main">
                <span class="k-set-main-option-t">{title}</span>
                {sub && <span class="k-set-main-option-s">{sub}</span>}
            </span>
            <span class="k-set-main-option-tick" aria-hidden="true">
                {checked && (
                    <span class="k-set-main-mark">
                        <KCheck size={14} />
                    </span>
                )}
            </span>
        </button>
    );
}

/** Rows of choices in one white frame, read as one radio group. */
export function Options({ label, children }: { label: string; children: ComponentChildren }) {
    return (
        <div class="k-group" role="radiogroup" aria-label={label}>
            {children}
        </div>
    );
}

interface Opt {
    value: string;
    title: string;
    sub?: string;
}

/**
 * The items of a model's list: «Не выбрана» (or the model of the launch settings) for the fast one, «Как быстрая» for
 * the smart one; for the backup the items without a model from blankBackups and the launch settings' model. Then every
 * provider's models; a chosen model missing from its provider's list comes first.
 */
function optionsOf(view: BrainView, profile: 'fast' | 'smart' | 'backup'): { blank: Opt[]; groups: Array<{ id: string; title: string; options: Opt[] }> } {
    const t = tr.brain;
    const { providers, presets, choice, env } = view;
    const backup = choice.backup ?? null;
    const chosen = profile === 'fast' ? choice.fast : profile === 'smart' ? choice.smart : backup;
    const blank: Opt[] =
        profile === 'backup'
            ? [
                  ...blankBackups(choice).map((entry) => ({
                      value: entry.value,
                      title: t[entry.word],
                      sub: entry.model ? t.optGatewayChose(modelName(entry.model)) : undefined,
                  })),
                  ...(env.usable
                      ? [{ value: pickValue({ provider: 'env', model: backup?.provider === 'env' ? backup.model : env.models.fast }), title: t.optEnv(env.title, modelName(env.models.fast)) }]
                      : []),
              ]
            : [
                  // «Выбирать самому» (stage 10, item 5): the gateway picks a model of an account that works; an older
                  // gateway does not say `autoFast` and has no such item.
                  ...((profile === 'fast' ? choice.autoFast : choice.autoSmart) !== undefined
                      ? [{ value: 'auto', title: t.optAuto, sub: chosen ? t.optAutoNow(modelName(chosen.model)) : t.optAutoSub }]
                      : []),
                  { value: '', title: profile === 'smart' ? t.optLikeFast : env.usable ? t.optEnv(env.title, modelName(env.models.fast)) : t.optNotChosen },
              ];
    const groups = providers
        .map((provider) => {
            const models = modelsOf(provider, presets);
            const extra = chosen?.provider === provider.id && !models.includes(chosen.model) ? [chosen.model] : [];
            return {
                id: provider.id,
                title: provider.title,
                options: [...extra, ...models].map((model) => ({ value: pickValue({ provider: provider.id, model }), title: modelName(model), sub: modelHint(provider, model, presets) })),
            };
        })
        .filter((group) => group.options.length > 0);
    return { blank, groups };
}

/**
 * A model's drop-down list (screens/model-combo.tsx): the items without a model but «Выбирает DuoWave» (the window's
 * switch says that), then every account's models in one line each, marked «дома» or «советуем» where so.
 */
function comboOf(view: BrainView, profile: 'fast' | 'smart' | 'backup'): { blank: ComboOption[]; groups: ComboGroup[] } {
    const { blank, groups } = optionsOf(view, profile);
    const suggested = (provider: ProviderView) => advisedOf(provider, view.presets.find((entry) => entry.id === provider.preset));
    return {
        blank: blank
            .filter((option) => option.value !== 'auto')
            .map((option) => ({
                value: option.value,
                title: option.title,
                // The backup's «Выбирает DuoWave» says which model it took.
                note: profile === 'smart' && option.value === '' ? tr.brain.combo.oneForAll : profile === 'backup' ? option.sub : undefined,
            })),
        groups: groups.map((group) => {
            const provider = view.providers.find((entry) => entry.id === group.id);
            const advice = provider && profile !== 'backup' && suggested(provider)?.[profile];
            const home = !!provider && (provider.local || provider.helper?.kind === 'home');
            return {
                id: group.id,
                title: group.title,
                options: group.options.map((option) => ({
                    value: option.value,
                    title: option.title,
                    home,
                    advised: !!advice && option.value === pickValue({ provider: group.id, model: advice }),
                })),
            };
        }),
    };
}

/** What the row of a chosen model says: its name; nothing chosen — what answers instead. */
function pickWords(view: BrainView, profile: 'fast' | 'smart'): string {
    const t = tr.brain;
    const pick = profile === 'fast' ? view.choice.fast : view.choice.smart;
    const auto = profile === 'fast' ? view.choice.autoFast : view.choice.autoSmart;
    if (auto) return pick ? t.autoNow(modelName(pick.model)) : t.duowaveChooses;
    if (pick) return modelName(pick.model);
    if (profile === 'smart') return t.likeFast;
    return view.env.usable ? modelName(view.env.models.fast) : t.notChosen;
}

/**
 * «Модель» as one row (owner 19.12, variant Б): the models that answer now, one or two; under it, who chose them. The
 * fast and the smart one apart: «Две модели» in its window, or the fine settings' rows.
 */
function oneWords(view: BrainView): { value: string; sub?: string; picked: string } {
    const t = tr.brain;
    const { fast, smart, autoFast, autoSmart } = view.choice;
    const auto = !!autoFast && (!!autoSmart || !smart);
    const names = [...new Set([fast, smart ?? fast].filter((pick): pick is BrainPick => !!pick).map((pick) => modelName(pick.model)))];
    const value = names.length ? names.join(t.and) : pickWords(view, 'fast');
    // What the list shows checked: «Сама выбирает», one model for all, nothing chosen; two models apart, none of them.
    const picked = auto ? 'auto' : !fast ? '' : !smart || pickValue(smart) === pickValue(fast) ? pickValue(fast) : 'split';
    return { value, sub: auto ? t.oneAutoSub : picked === 'split' ? t.oneSplitSub : undefined, picked };
}

/** What the row of the backup says: its model, «выбирает DuoWave» while the gateway may set one, «не нужна». */
export function backupWords(choice: BrainView['choice']): string {
    const t = tr.brain;
    if (choice.backup) return modelName(choice.backup.model);
    if (choice.backupBy === 'declined') return t.notNeeded;
    return choice.autoBackup ? t.duowaveChooses : t.notChosen;
}

/**
 * «Где работает» (board `SetModel`, later-note item 4): who thinks now, as the gateway's «Где сейчас» says, and the
 * device it runs on. The row leads to that device's page; choosing a device for the model is stage 10.
 */
function useWhereThinks(): { title: string; sub: string; value?: string; tone?: Tone; device?: string } | null {
    const t = tr.brain;
    const panel = usePanel();
    const helpers = useHelpers();
    const devices = useHomeDevices();
    const health = useOwnHealth() ?? panel.health;
    const self = useThisDevice(devices.view, health);
    const row = helpers.view?.now.find((entry) => entry.ability === 'model');
    if (!row || !helpers.view) return null;
    const list = devices.view;
    const named = (id: string | undefined, fallback?: string): string | undefined => {
        const device = list?.devices.find((entry) => entry.id === id);
        if (!device) return fallback;
        return device.id === self?.id ? t.thisComputer : device.name;
    };
    const hub = list?.devices.find((entry) => entry.itself) ?? list?.devices.find((entry) => entry.id === list.centre);
    switch (row.by) {
        case 'here':
            return { title: t.whereHomeTitle, sub: t.whereHomeSub, value: named(hub?.id, row.name ?? helpers.view.gateway?.name ?? t.thisComputer), device: hub?.id };
        case 'helper': {
            const helper = helpers.view.helpers.find((entry) => entry.id === row.helper);
            if (helper && helper.kind !== 'home' && !helper.builtin) return { title: t.whereCloudTitle, sub: t.whereCloudSub, value: row.name ?? helper.name };
            const id = helper?.builtin ? hub?.id : list?.devices.find((entry) => entry.id === `turbo:${row.helper}`)?.id;
            return { title: t.whereHomeTitle, sub: t.whereHomeSub, value: named(id, row.name ?? helper?.name), device: id };
        }
        case 'cloud':
            return { title: t.whereCloudTitle, sub: t.whereCloudSub, value: row.name || t.inCloud };
        case 'yandex':
            return { title: t.whereYandexTitle, sub: t.whereYandexSub, value: t.alice };
        default:
            return { title: t.whereNoneTitle, sub: t.whereNoneSub, tone: 'danger' };
    }
}

/** The steps of a sign-in that the person follows: the page of the service, a code to paste. */
function Steps({ children }: { children: ComponentChildren }) {
    return <div class="k-set-main-steps">{children}</div>;
}

/** «Мышление» without its title. `spend` — the row of the spend, a section the page gives. */
export function BrainTab({ spend }: { spend?: ComponentChildren } = {}) {
    const panel = usePanel();
    const t = tr.brain;
    const w = tr.setPages;
    const [view, setView] = useState<BrainView | null>(null);
    const [loadError, setLoadError] = useState<string | null>(null);
    const [notes, setNotes] = useState<Record<string, Said>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    /** What the person picked in a list, while its answer is on its way (`apply`). */
    const [picked, setPicked] = useState<Record<string, string | undefined>>({});
    /** The one window open now (one at a time): an account, a choice, «Добавить», a question, what the AI knows. */
    const [open, setOpen] = useState<{ kind: 'provider'; id: string } | { kind: 'one' | 'backup' | 'effort' | 'add' | 'ask' | 'now' } | null>(null);
    /** The decision model of «Чутьё» (docs/plans/sense-decision-models.md, stage А8): the model, its checks by question. */
    const [decider, setDecider] = useState<DeciderView | null>(null);
    /** A decision model's name as typed in an account's window, until it is added. */
    const [decisionDraft, setDecisionDraft] = useState<Record<string, string>>({});
    /** «Две модели» picked in «Модель» before the two are chosen: its rows show at once. */
    const [keyDraft, setKeyDraft] = useState<string | null>(null);
    const [typed, setTyped] = useState<Record<string, string>>({});
    /** «Ждать первого слова» as typed in an account's window, until it is saved. */
    const [waitDraft, setWaitDraft] = useState<Record<string, string>>({});
    /**
     * DuoWave's invite code on its account before the first sign-in (the owner after 0.18.2: «на все настройки должны
     * вернуть это»; the code goes before the sign-in, the gift comes only at the very first sign-in on the site).
     */
    const [inviteDraft, setInviteDraft] = useState('');
    /** Model servers answering on this computer (Ollama, LM Studio) that are not an account yet: «Подключить». */
    const [found, setFound] = useState<LocalBrainView[]>([]);
    const mayManage = can('connectors.manage');
    const mayChoose = can('models.manage');
    const where = useWhereThinks();
    // «Где работает» as a choice (stage 10, item 6): with more than this computer to think, a window to pick the device.
    const thinksWhere = useWhereChoice('model');

    // A gateway before the decision models has no such route: the row then says «Нет» and offers nothing.
    const loadDecider = () =>
        api
            .decider()
            .then(setDecider)
            .catch(() => undefined);
    const load = () =>
        api
            .brain()
            .then((fresh) => {
                setView(fresh);
                setLoadError(null);
                void loadDecider();
            })
            .catch((e) => setLoadError(problemOf(e)));

    // Every 15 s and on the gateway's news (panel.version): the backup the gateway sets itself right after a choice
    // (`brain.changed`, block «Дом», default 6) and a helper's model coming or going (`helpers.*`) show at once.
    usePoll({ every: 15_000, version: panel.version, read: () => load() });
    // While the decision model's checks run (about half a minute), its window follows them.
    const checking = !!decider?.checking;
    useEffect(() => {
        if (!checking) return;
        const timer = setInterval(() => void loadDecider(), 2_000);
        return () => clearInterval(timer);
    }, [checking]);

    // The gateway only asks Ollama and LM Studio at their usual addresses, it adds nothing (GET /api/v1/brain/local).
    useEffect(() => {
        if (!mayManage) return;
        let alive = true;
        void api
            .localBrains()
            .then((answer) => alive && setFound(answer.found))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);

    const say = (id: string, note: Said) => setNotes((all) => ({ ...all, [id]: note }));
    const mark = (id: string, on: boolean) => setBusy((all) => ({ ...all, [id]: on }));
    // A window closed takes its words with it: opened again, it says what is so now, not what happened before.
    const close = () => {
        setOpen(null);
        setKeyDraft(null);
        setNotes((all) => ({ accounts: all.accounts }));
    };
    /**
     * A choice to the gateway. `value` — what the person picked in the list: it stays shown while the answer is on its
     * way, instead of the old choice coming back until then.
     */
    const apply = async (profile: 'fast' | 'smart' | 'backup', choice: Parameters<typeof api.chooseBrain>[0], value?: string) => {
        mark(profile, true);
        if (value !== undefined) setPicked((all) => ({ ...all, [profile]: value }));
        say('choice', {});
        try {
            setView(await api.chooseBrain(choice));
            say('choice', { notice: t.applied });
        } catch (e) {
            say('choice', { error: problemOf(e) });
        } finally {
            mark(profile, false);
            setPicked((all) => ({ ...all, [profile]: undefined }));
        }
    };
    const choose = (profile: 'fast' | 'smart' | 'backup', pick: BrainPick | null, value?: string) => apply(profile, { [profile]: pick }, value);
    /** What the list shows: the person's pick while its answer is on its way, otherwise the choice as read. */
    const shown = (profile: 'fast' | 'smart' | 'backup', read: string) => (busy[profile] && picked[profile] !== undefined ? (picked[profile] as string) : read);

    const setEffort = async (effort: LlmEffort) => {
        mark('effort', true);
        say('choice', {});
        try {
            setView(await api.chooseBrain({ effort }));
            say('choice', { notice: t.applied });
        } catch (e) {
            say('choice', { error: problemOf(e) });
        } finally {
            mark('effort', false);
        }
    };

    /** The decision model chosen, or «Нет»: the gateway checks a new one at once, question by question. */
    const chooseDecider = async (pick: BrainPick | null) => {
        mark('decider', true);
        say('decider', {});
        try {
            setDecider(await api.setDecider(pick));
        } catch (e) {
            say('decider', { error: problemOf(e) });
        } finally {
            mark('decider', false);
        }
    };
    const checkDecider = async () => {
        mark('deciderCheck', true);
        say('decider', {});
        try {
            setDecider(await api.checkDecider());
        } catch (e) {
            say('decider', { error: problemOf(e) });
        } finally {
            mark('deciderCheck', false);
        }
    };
    /** An account's decision models named by hand: the whole list goes to the gateway. */
    const nameDecisions = async (provider: ProviderView, models: string[], done: string) => {
        mark(`decision:${provider.id}`, true);
        say(`decision:${provider.id}`, {});
        try {
            await api.setDecisionModels(provider.id, models);
            setDecisionDraft(({ [provider.id]: _, ...rest }) => rest);
            say(`decision:${provider.id}`, { notice: done });
            await load();
        } catch (e) {
            say(`decision:${provider.id}`, { error: problemOf(e) });
        } finally {
            mark(`decision:${provider.id}`, false);
        }
    };

    const check = async (id: string, done?: string) => {
        mark(id, true);
        say(id, done ? { notice: done } : {});
        try {
            const result = await api.checkProvider(id);
            const words = checkWords(result);
            say(id, words.ok ? { notice: t.checkedNote(done ?? '', words.text) } : { error: words.text });
            await load();
        } catch (e) {
            say(id, { error: problemOf(e) });
        } finally {
            mark(id, false);
        }
    };

    /** «Войти через …»: the key comes with the sign-in, then the account checks itself. */
    const signIn = useSignIn((id, title, note) => {
        // The key came, but there is no access yet (DuoWave): nothing to check — say what is next and read again.
        if (note) {
            say(id, { warning: note });
            void load();
        } else void check(id, t.signedIn(title));
    });
    const startSignIn = (provider: ProviderView, service: string) => {
        signIn.start(provider.id, service, () => api.signInProvider(provider.id));
        setOpen({ kind: 'provider', id: provider.id });
    };

    const saveKey = async (provider: ProviderView, key: string) => {
        mark(provider.id, true);
        try {
            await api.updateProvider(provider.id, { key });
            setKeyDraft(null);
            say(provider.id, { notice: key ? t.keySavedNote : t.keyRemovedNote });
            await load();
        } catch (e) {
            say(provider.id, { error: problemOf(e) });
        } finally {
            mark(provider.id, false);
        }
    };

    /** «Ждать первого слова»: the account's own wait; empty, its default. Its other fields go as they are. */
    const saveWait = async (provider: ProviderView) => {
        const seconds = (waitDraft[provider.id] ?? '').trim();
        mark(provider.id, true);
        say(provider.id, {});
        try {
            await api.updateProvider(provider.id, { options: { ...provider.options, firstWordS: seconds } });
            setWaitDraft(({ [provider.id]: _, ...rest }) => rest);
            say(provider.id, { notice: t.waitSavedNote });
            await load();
        } catch (e) {
            say(provider.id, { error: problemOf(e) });
        } finally {
            mark(provider.id, false);
        }
    };

    /** «Применить» at the invite code: the gateway keeps the code and adds it to DuoWave's sign-in. */
    const saveInvite = async (provider: ProviderView) => {
        if (!inviteDraft.trim()) return;
        mark(provider.id, true);
        say(provider.id, {});
        try {
            setView(await api.setInvite(inviteCode(inviteDraft) || null));
            setInviteDraft('');
        } catch (e) {
            say(provider.id, { error: problemOf(e) });
        } finally {
            mark(provider.id, false);
        }
    };

    const remove = async (provider: ProviderView) => {
        if (!(await ask({ title: t.removeTitle(provider.title), text: provider.keyStays ? t.removeKeyStays : t.removeText, ok: t.removeOk, danger: true }))) return;
        mark(provider.id, true);
        try {
            await api.removeProvider(provider.id);
            close();
            await load();
        } catch (e) {
            say(provider.id, { error: problemOf(e) });
        } finally {
            mark(provider.id, false);
        }
    };

    /** «Подключить» at a model server found on this computer: an account at its address, checked at once. */
    const connect = async (server: LocalBrainView) => {
        mark(`local:${server.preset}`, true);
        say('accounts', {});
        try {
            const provider = await api.addProvider({ preset: server.preset, baseUrl: server.baseUrl });
            await api.checkProvider(provider.id).catch(() => undefined);
            await load();
            setFound((all) => all.filter((entry) => entry.preset !== server.preset));
            say('accounts', { notice: t.connected(server.title) });
        } catch (e) {
            say('accounts', { error: problemOf(e) });
        } finally {
            mark(`local:${server.preset}`, false);
        }
    };

    if (!view)
        return (
            <Section title={t.accounts}>
                {loadError ? <Note tone="danger">{loadError}</Note> : <SkeletonRows rows={3} icon label={t.reading} />}
            </Section>
        );

    const { providers, presets, choice, status, env } = view;
    const envAnswers = status.source !== 'panel';
    const anthropic = providers.some((provider) => provider.kind === 'anthropic' && [choice.fast, choice.smart].some((pick) => pick?.provider === provider.id));
    const facts = new Map(providers.map((provider) => [provider.id, factsOf(provider, view)]));
    const waiting = found.filter((server) => !providers.some((provider) => provider.preset === server.preset));
    // «Добавить»: the ready services not added yet, three of them by name.
    const more = [...presets].sort((a, b) => a.order - b.order).filter((preset) => !providers.some((provider) => provider.preset === preset.id) && !preset.id.startsWith('custom'));
    const addSub = more.length ? t.addSubMore(more.slice(0, 3).map((preset) => preset.title).join(', ')) : t.addSubOwn;
    const effortName = efforts().find((entry) => entry.id === choice.effort)?.name ?? choice.effort;
    const canAsk = can('mcp.use') && (status.source === 'panel' || env.usable);
    const canKnow = can('station.view');

    const accountRow = (provider: ProviderView) => {
        const f = facts.get(provider.id) as Facts;
        const helper = provider.helper;
        const MarkIcon = helper && f.managed ? placeIcon(helper) : null;
        const icon = MarkIcon ? (
            <Tile round>
                <MarkIcon size={16} />
            </Tile>
        ) : (
            <ProviderIcon brand={provider.brand} title={provider.title} />
        );
        // An account that waits for a sign-in shows «Войти» right in its row (board `SetModel`); the sign-in opens its
        // window with the steps. DuoWave never signed in opens the window first: its invite code goes before.
        if (mayManage && (f.needsSignIn || f.dwFresh) && f.via) {
            const via = f.via;
            return (
                <Row
                    key={provider.id}
                    icon={icon}
                    title={provider.title}
                    sub={rowSub(provider, f)}
                    end={
                        <Button
                            busy={signIn.starting && signIn.target === provider.id}
                            onClick={() => (f.dwFresh ? setOpen({ kind: 'provider', id: provider.id }) : startSignIn(provider, via.with))}
                        >
                            {t.signIn}
                        </Button>
                    }
                />
            );
        }
        return (
            <Row
                key={provider.id}
                icon={icon}
                title={provider.title}
                sub={rowSub(provider, f)}
                value={
                    f.problem ? (
                        <State tone={f.problem.tone}>{f.problem.word}</State>
                    ) : helper && f.managed && !isUp(helper) ? (
                        <State tone="off">{tr.helpers.brainHelperOffline}</State>
                    ) : f.backup ? (
                        t.stateBackup
                    ) : f.answering ? (
                        t.stateMain
                    ) : undefined
                }
                onClick={() => setOpen({ kind: 'provider', id: provider.id })}
            />
        );
    };

    const providerWindow = (provider: ProviderView) => {
        const f = facts.get(provider.id) as Facts;
        const { via, preset } = f;
        const helper = provider.helper;
        const MarkIcon = helper && f.managed ? placeIcon(helper) : null;
        const account = provider.account;
        const editing = keyDraft !== null;
        const dirty = editing && !!keyDraft?.trim();
        // A helper's model asleep is the first thing to say: its last check may have passed before it slept.
        const state: { tone: Tone; word: string } = f.problem
            ? { tone: f.problem.tone, word: f.problem.word }
            : helper && !isUp(helper)
              ? { tone: 'off', word: tr.helpers.brainHelperOffline }
              : f.answering
              ? { tone: 'ok', word: t.stateInUse }
              : f.words.ok
                ? { tone: 'ok', word: t.stateWorks }
                : { tone: 'off', word: t.stateNotChecked };
        const signInLabel = f.gift ? t.inviteGift : f.dwFresh ? t.inviteNoCodeShort : f.signedIn ? t.signInAgain : t.signIn;
        // What the sign-in gives: DuoWave its access, an account (ChatGPT) itself, a service with keys (OpenRouter) a key.
        const signInLine = provider.access
            ? accessLine(provider.access)
            : account?.signedIn
              ? t.signedInAs(via?.with ?? provider.title, account.who ?? '')
              : account
                ? via?.keyless
                    ? t.planSub
                    : t.notSignedIn(via?.with ?? provider.title)
                : t.signInWith(via?.with ?? provider.title);
        const signInSub = via?.keyless && f.answering ? t.planAnswers(via.with) : !account && !provider.access ? t.signInKeySub : undefined;
        return (
            <Sheet
                title={provider.title}
                about={provider.cloud ? t.aboutCloud : t.aboutHome}
                icon={MarkIcon ? <MarkIcon size={20} /> : <ProviderMark brand={provider.brand} title={provider.title} big />}
                meta={
                    <>
                        <State tone={state.tone}>{state.word}</State>
                        {f.backup && <Chip>{t.stateBackup}</Chip>}
                        {helper && !helper.builtin && <Chip>{placeTitle(helper.kind)}</Chip>}
                    </>
                }
                onClose={close}
                footer={
                    editing && (dirty || busy[provider.id]) ? (
                        <SaveBar
                            dirty={dirty}
                            busy={!!busy[provider.id]}
                            what={t.newKey}
                            saveLabel={t.keySave}
                            onRevert={() => setKeyDraft(null)}
                            onSave={() => void saveKey(provider, (keyDraft ?? '').trim())}
                        />
                    ) : undefined
                }
            >
                {/* A failed check is told by its own row below: the note on top is for the rest. */}
                <SaidNote said={notes[provider.id] ?? (f.problem?.error ? undefined : f.problem)} />
                <Section title={t.checkSection} group>
                    <Row
                        title={checkRow(provider.check).title}
                        sub={f.managed ? t.managedSub : checkRow(provider.check).sub}
                        end={
                            mayManage && (
                                <>
                                    {f.managed && (
                                        <Button onClick={() => panel.go('settings', 'devices', helper ? `turbo:${helper.id}` : undefined)}>{t.openDevice}</Button>
                                    )}
                                    <Button busy={busy[provider.id] && !editing} disabled={busy[provider.id]} onClick={() => void check(provider.id)}>
                                        {t.check}
                                    </Button>
                                </>
                            )
                        }
                    />
                </Section>
                {via && !f.managed && (
                    <Section title={t.signInSection}>
                        <RowGroup>
                            <Row
                                title={signInLine}
                                sub={signInSub}
                                end={
                                    mayManage && (
                                        <Button
                                            kind={f.signedIn ? 'plain' : 'dark'}
                                            busy={signIn.starting && signIn.target === provider.id}
                                            disabled={busy[provider.id]}
                                            onClick={() => signIn.start(provider.id, via.with, () => api.signInProvider(provider.id))}
                                        >
                                            {signInLabel}
                                        </Button>
                                    )
                                }
                            />
                            {signIn.target === provider.id && signIn.steps && <Steps>{signIn.steps}</Steps>}
                        </RowGroup>
                        {mayManage && f.gift && <Note>{t.inviteHere}</Note>}
                        {/* Never signed in and no code yet: «Есть код приглашения?» with its field first. */}
                        {mayManage && f.dwFresh && !f.gift && (
                            <form
                                class="k-set-main-inline"
                                onSubmit={(event) => {
                                    event.preventDefault();
                                    void saveInvite(provider);
                                }}
                            >
                                <Field label={t.inviteAsk}>
                                    {(id) => (
                                        <Input
                                            id={id}
                                            autocomplete="off"
                                            spellcheck={false}
                                            placeholder={`${t.inviteLabel}: s_…`}
                                            value={inviteDraft}
                                            onInput={(event) => setInviteDraft((event.target as HTMLInputElement).value)}
                                        />
                                    )}
                                </Field>
                                <Button type="submit" disabled={!inviteDraft.trim() || busy[provider.id]}>
                                    {t.inviteSave}
                                </Button>
                            </form>
                        )}
                        {mayManage && f.dwFresh && !f.gift && <p class="k-small">{t.inviteWhy}</p>}
                    </Section>
                )}
                {!via?.keyless && !f.managed && (
                    <Section title={t.keySection}>
                        <RowGroup>
                            <Row
                                title={provider.key.set ? t.keySaved : provider.needsKey ? t.keyNone : t.keyless}
                                sub={provider.key.set ? t.keyHint(provider.key.hint ?? '') : provider.needsKey ? t.keyNoneSub : undefined}
                                end={
                                    mayManage && !editing && (
                                        <Button disabled={busy[provider.id]} onClick={() => setKeyDraft('')}>
                                            {provider.key.set ? t.keyReplace : t.keyAdd}
                                        </Button>
                                    )
                                }
                            />
                        </RowGroup>
                        {editing && (
                            <form
                                class="k-set-main-inline"
                                onSubmit={(event) => {
                                    event.preventDefault();
                                    if (keyDraft?.trim()) void saveKey(provider, keyDraft.trim());
                                }}
                            >
                                <Field label={t.newKeyLabel(provider.title)}>
                                    {(id) => (
                                        <Input
                                            id={id}
                                            type="password"
                                            autocomplete="off"
                                            autoFocus
                                            mono
                                            placeholder={t.newKey}
                                            value={keyDraft ?? ''}
                                            onInput={(event) => setKeyDraft((event.target as HTMLInputElement).value)}
                                        />
                                    )}
                                </Field>
                                {provider.key.set && (
                                    <Button disabled={busy[provider.id]} onClick={() => void saveKey(provider, '')}>
                                        {t.keyRemove}
                                    </Button>
                                )}
                            </form>
                        )}
                    </Section>
                )}
                {provider.subscription ? (
                    <SubscriptionRows
                        subscription={provider.subscription}
                        onView={setView}
                        onBackup={() => setOpen({ kind: 'backup' })}
                        // The window's own note above already says the provider's limit: the same words are not said twice.
                        held={[...new Set((provider.useLimits ?? []).map((limit) => limit.words).filter((words) => words !== provider.limit?.words))]}
                    />
                ) : (
                    provider.quota && <QuotaRows quota={provider.quota} />
                )}
                {mayManage && !f.managed && (
                    <Section title={t.waitSection}>
                        <form
                            class="k-set-main-inline"
                            onSubmit={(event) => {
                                event.preventDefault();
                                void saveWait(provider);
                            }}
                        >
                            <Field label={t.waitLabel}>
                                {(id) => (
                                    <Input
                                        id={id}
                                        inputMode="numeric"
                                        autocomplete="off"
                                        placeholder={String(provider.firstWordDefaultS)}
                                        value={waitDraft[provider.id] ?? provider.options.firstWordS ?? ''}
                                        onInput={(event) => setWaitDraft((all) => ({ ...all, [provider.id]: (event.target as HTMLInputElement).value }))}
                                    />
                                )}
                            </Field>
                            <Button type="submit" disabled={waitDraft[provider.id] === undefined || busy[provider.id]}>
                                {t.waitSave}
                            </Button>
                        </form>
                        <p class="k-small">{t.waitSub(provider.firstWordDefaultS)}</p>
                    </Section>
                )}
                {mayChoose && f.models.length === 0 && !preset?.decides?.only && (
                    <Section title={t.modelSection}>
                        <form
                            class="k-set-main-inline"
                            onSubmit={(event) => {
                                event.preventDefault();
                                const model = (typed[provider.id] ?? '').trim();
                                if (model) void choose('fast', { provider: provider.id, model });
                            }}
                        >
                            <Field label={t.modelLabel}>
                                {(id) => (
                                    <Input
                                        id={id}
                                        mono
                                        placeholder={t.modelPlaceholder}
                                        value={typed[provider.id] ?? ''}
                                        onInput={(event) => setTyped((all) => ({ ...all, [provider.id]: (event.target as HTMLInputElement).value }))}
                                    />
                                )}
                            </Field>
                            <Button type="submit" disabled={!(typed[provider.id] ?? '').trim() || busy.fast}>
                                {t.makeFast}
                            </Button>
                        </form>
                        <p class="k-small">{t.modelTypedSub}</p>
                        <SaidNote said={notes.choice} />
                    </Section>
                )}
                {/* Its decision models (docs/plans/sense-decision-models.md, stage А1): what the service named itself, and
                    the ones a person named — a model server tells a decision model from no other. */}
                {preset?.decides && !f.managed && (
                    <Section title={t.decisionSection}>
                        {(provider.decisionModels ?? []).length > 0 && (
                            <RowGroup>
                                {(provider.decisionModels ?? []).map((model) => {
                                    const byHand = (provider.decisionAdded ?? []).includes(model);
                                    return (
                                        <Row
                                            key={model}
                                            compact
                                            title={<span class="k-mono">{model}</span>}
                                            sub={byHand ? t.decisionByHand : t.decisionListed}
                                            end={
                                                mayManage && byHand ? (
                                                    <Button
                                                        size="sm"
                                                        disabled={busy[`decision:${provider.id}`]}
                                                        onClick={() =>
                                                            void nameDecisions(
                                                                provider,
                                                                (provider.decisionAdded ?? []).filter((one) => one !== model),
                                                                t.decisionRemoved(model),
                                                            )
                                                        }
                                                    >
                                                        {t.decisionRemove}
                                                    </Button>
                                                ) : undefined
                                            }
                                        />
                                    );
                                })}
                            </RowGroup>
                        )}
                        {mayManage && (
                            <form
                                class="k-set-main-inline"
                                onSubmit={(event) => {
                                    event.preventDefault();
                                    const model = (decisionDraft[provider.id] ?? '').trim();
                                    if (model) void nameDecisions(provider, [...new Set([...(provider.decisionAdded ?? []), model])], t.decisionAdded(model));
                                }}
                            >
                                <Field label={t.decisionLabel}>
                                    {(id) => (
                                        <Input
                                            id={id}
                                            mono
                                            autocomplete="off"
                                            placeholder={t.decisionPlaceholder}
                                            value={decisionDraft[provider.id] ?? ''}
                                            onInput={(event) => setDecisionDraft((all) => ({ ...all, [provider.id]: (event.target as HTMLInputElement).value }))}
                                        />
                                    )}
                                </Field>
                                <Button type="submit" disabled={!(decisionDraft[provider.id] ?? '').trim() || busy[`decision:${provider.id}`]}>
                                    {t.decisionAdd}
                                </Button>
                            </form>
                        )}
                        <p class="k-small">{t.decisionSub}</p>
                        <SaidNote said={notes[`decision:${provider.id}`]} />
                    </Section>
                )}
                {preset?.usageUrl && !provider.subscription?.links.includes('usage') && !(provider.brand === 'duowave' && view.subscriptionOn && inPhoneApp()) && (
                    <div class="k-set-main-links">
                        <Button kind="outline" href={preset.usageUrl} target="_blank">
                            {provider.brand === 'duowave' ? t.cabinet : t.limits}
                        </Button>
                    </div>
                )}
                {mayManage && !f.managed && (
                    <Section title={t.dangerSection} group>
                        <DangerRow disabled={busy[provider.id]} onClick={() => void remove(provider)}>
                            {t.removeRow(provider.title)}
                        </DangerRow>
                    </Section>
                )}
            </Sheet>
        );
    };

    // «Кто думает»: one window for both questions. Who answers: DuoWave chooses, or one model always; who decides fast: a
    // decision model or the fast one. The fast and the smart model apart, and what the decision model decides, are in its fold.
    const one = oneWords(view);
    const auto = one.picked === 'auto';
    const split = one.picked === 'split';
    const fastList = comboOf(view, 'fast');
    const smartList = comboOf(view, 'smart');
    const autoModel = auto && choice.fast ? modelName(choice.fast.model) : null;
    const canAuto = choice.autoFast !== undefined;
    // «Модель решений» (docs/plans/sense-decision-models.md, stage А8): those of the connected accounts.
    const deciding = providers.filter((provider) => (provider.decisionModels ?? []).length > 0);
    const decidesBy = decider?.model ?? null;
    const oneWindow = (
        <Sheet title={w.whoThinks} about={w.whoThinksWindow} icon={<KSpark size={20} />} onClose={close}>
            <Section title={t.whoAnswers}>
                <Options label={t.whoAnswers}>
                    {canAuto && (
                        <OptionRow
                            checked={auto}
                            title={t.optAuto}
                            sub={autoModel ? `${t.optAutoNow(autoModel)}. ${w.autoSub}` : w.autoSub}
                            disabled={!mayChoose || !!busy.fast}
                            onPick={() => void apply('fast', { fast: 'auto', smart: 'auto' }, 'auto')}
                        />
                    )}
                    <OptionRow
                        checked={!auto && !split && !!choice.fast}
                        title={w.oneAlways}
                        sub={w.oneAlwaysSub}
                        disabled={!mayChoose || !!busy.fast || (!choice.fast && fastList.groups.length === 0)}
                        onPick={() => {
                            const first = choice.fast ?? parsePick(fastList.groups[0]?.options[0]?.value ?? '');
                            if (first) void apply('fast', { fast: first, smart: null });
                        }}
                    />
                    {split && <OptionRow checked title={w.twoModels} sub={`${t.fast}: ${pickWords(view, 'fast')}. ${t.smart}: ${pickWords(view, 'smart')}.`} onPick={() => undefined} />}
                </Options>
                {!auto && !split && (
                    <ModelCombo
                        label={w.oneAlways}
                        value={shown('fast', choice.fast ? pickValue(choice.fast) : '')}
                        blank={fastList.blank}
                        groups={fastList.groups}
                        disabled={!mayChoose || !!busy.fast}
                        onPick={(value) => void choose('fast', parsePick(value), value)}
                    />
                )}
            </Section>
            <Section title={w.whoDecides}>
                <p class="k-sub">{w.whoDecidesAbout}</p>
                <Options label={w.whoDecides}>
                    {deciding.flatMap((provider) =>
                        (provider.decisionModels ?? []).map((model) => (
                            <OptionRow
                                key={`${provider.id}:${model}`}
                                checked={decidesBy?.provider === provider.id && decidesBy.model === model}
                                title={model}
                                sub={`${provider.title} · ${provider.cloud ? t.deciderCloud : t.deciderHome}`}
                                disabled={!mayChoose || busy.decider}
                                onPick={() => void chooseDecider({ provider: provider.id, model })}
                            />
                        )),
                    )}
                    <OptionRow checked={!decidesBy} title={t.fastTitle} sub={w.fastDecidesSub} disabled={!mayChoose || busy.decider} onPick={() => void chooseDecider(null)} />
                </Options>
                {decidesBy && <p class="k-small">{deciderRowWords(decider)}</p>}
                {deciding.length === 0 && <Note>{t.deciderEmpty}</Note>}
                <SaidNote said={notes.decider} />
            </Section>
            <SaidNote said={notes.choice} />
            <More id="who-thinks" inside={w.moreWho} open={split}>
                <Section title={w.apart}>
                    <div class={`k-group bm-picks${auto ? ' is-dim' : ''}`}>
                        <div class="bm-pick">
                            <span class="bm-pick-t">
                                <b>{t.fast}</b>
                                <span>{t.fastAbout}</span>
                            </span>
                            <ModelCombo
                                label={t.fastTitle}
                                value={shown('fast', choice.fast ? pickValue(choice.fast) : '')}
                                blank={fastList.blank}
                                groups={fastList.groups}
                                disabled={!mayChoose || auto || !!busy.fast}
                                onPick={(value) => void choose('fast', parsePick(value), value)}
                            />
                        </div>
                        <div class="bm-pick">
                            <span class="bm-pick-t">
                                <b>{t.smart}</b>
                                <span>{!choice.fast && !auto ? t.smartNeedsFast : t.smartAbout}</span>
                            </span>
                            <ModelCombo
                                label={t.smartTitle}
                                value={shown('smart', choice.smart ? pickValue(choice.smart) : '')}
                                blank={smartList.blank}
                                groups={smartList.groups}
                                disabled={!mayChoose || auto || !!busy.smart || !choice.fast}
                                onPick={(value) => void choose('smart', parsePick(value), value)}
                            />
                        </div>
                    </div>
                    {auto && (
                        <div class="k-set-main-links">
                            <Button disabled={!mayChoose || !!busy.fast} onClick={() => void apply('fast', { fast: choice.fast ?? null, smart: choice.smart ?? null })}>
                                {w.chooseMyself}
                            </Button>
                        </div>
                    )}
                </Section>
                {decider?.model && (
                    <Section title={t.deciderChecks}>
                        <RowGroup>
                            {decider.kinds.map((kind) => (
                                <Row
                                    key={kind.kind}
                                    compact
                                    title={t.deciderKinds[kind.kind] ?? kind.kind}
                                    sub={deciderKindWords(kind, decider.checking)}
                                    value={kind.mode === 'on' ? <StatusDot tone="ok" /> : undefined}
                                />
                            ))}
                        </RowGroup>
                        <p class="k-small">{t.deciderChecksSub}</p>
                        {mayChoose && (
                            <div class="k-set-main-links">
                                <Button busy={busy.deciderCheck || decider.checking} disabled={busy.deciderCheck || decider.checking} onClick={() => void checkDecider()}>
                                    {t.deciderCheckAgain}
                                </Button>
                            </div>
                        )}
                    </Section>
                )}
            </More>
        </Sheet>
    );

    const effortWindow = (
        <Sheet title={t.depth} about={t.depthAbout} onClose={close}>
            <Options label={t.depth}>
                {efforts().map((effort) => (
                    <OptionRow
                        key={effort.id}
                        checked={choice.effort === effort.id}
                        title={effort.name}
                        sub={effort.sub}
                        disabled={!mayChoose || busy.effort}
                        onPick={() => void setEffort(effort.id)}
                    />
                ))}
            </Options>
            <SaidNote said={notes.choice} />
        </Sheet>
    );

    const openProvider = open?.kind === 'provider' ? providers.find((provider) => provider.id === open.id) : undefined;

    return (
        <>
            <Section label={t.which} group>
                <Row
                    icon={<Tile><KSpark size={16} /></Tile>}
                    title={w.whoThinks}
                    sub={w.whoThinksSub}
                    value={<span class="k-set-main-clip">{auto ? t.optAuto : one.value}</span>}
                    onClick={mayChoose || can('connectors.view') ? () => setOpen({ kind: 'one' }) : undefined}
                />
                <Row
                    icon={<Tile><KFork size={16} /></Tile>}
                    title={w.whoDecides}
                    sub={w.whoDecidesSub}
                    value={<span class="k-set-main-clip">{decidesBy ? decidesBy.model : t.fastTitle}</span>}
                    onClick={mayChoose || can('connectors.view') ? () => setOpen({ kind: 'one' }) : undefined}
                />
            </Section>
            {!mayChoose && <Note>{t.adminChooses}</Note>}

            <Section title={t.accounts}>
                {/* Nothing answers at all: the note in the warning colour and a lime button on «Добавить» (owner 20.12). */}
                {providers.length === 0 && <Note tone={env.usable ? undefined : 'warn'}>{env.usable ? t.noProvidersEnv : t.noProviders}</Note>}
                <RowGroup>
                    {providers.map(accountRow)}
                    {waiting.map((server) => (
                        <Row
                            key={`local:${server.preset}`}
                            icon={<ProviderIcon brand={server.preset} title={server.title} />}
                            title={server.title}
                            sub={
                                <span class="k-set-main-found">
                                    <Chip tone="ok">
                                        <StatusDot tone="ok" />
                                        {t.localFound}
                                    </Chip>
                                </span>
                            }
                            end={
                                mayManage && (
                                    <Button busy={busy[`local:${server.preset}`]} onClick={() => void connect(server)}>
                                        {t.connect}
                                    </Button>
                                )
                            }
                        />
                    ))}
                    {/* The launch settings' model (.env): what answers while nothing is chosen here. */}
                    {env.usable && (
                        <Row
                            icon={<ProviderIcon />}
                            title={t.envTitle}
                            sub={t.envSub(env.title, env.models.fast, env.models.smart)}
                            value={choice.backup?.provider === 'env' ? t.envBackup : envAnswers ? t.envAnswers : undefined}
                        />
                    )}
                    {mayManage && (
                        <Row
                            icon={
                                <Tile>
                                    <KPlus size={16} />
                                </Tile>
                            }
                            title={t.add}
                            sub={addSub}
                            chevron={false}
                            end={
                                providers.length === 0 && !env.usable ? (
                                    <Button size="sm" kind="accent" onClick={() => setOpen({ kind: 'add' })}>
                                        {t.addFirst}
                                    </Button>
                                ) : undefined
                            }
                            onClick={providers.length === 0 && !env.usable ? undefined : () => setOpen({ kind: 'add' })}
                        />
                    )}
                </RowGroup>
                <SaidNote said={notes.accounts} />
            </Section>

            {/* «Расход» (docs/plans/router-and-works.md, stage 6б): what the models cost, next to where they are chosen. */}
            {spend}

            <More id="thinking" inside={w.moreThinking}>
                <Section title={w.modelsTitle} group>
                    <Row
                        icon={<Tile><KShield size={16} /></Tile>}
                        title={t.backupTitle}
                        sub={t.backupSub}
                        value={<span class="k-set-main-clip">{backupWords(choice)}</span>}
                        onClick={mayChoose || can('connectors.view') ? () => setOpen({ kind: 'backup' }) : undefined}
                    />
                    {/* Only Claude thinks before its first word: the step shows while a Claude model answers. */}
                    {anthropic && (
                        <Row
                            icon={<Tile><KClock size={16} /></Tile>}
                            title={t.depth}
                            sub={t.depthSub}
                            value={effortName}
                            onClick={mayChoose ? () => setOpen({ kind: 'effort' }) : undefined}
                        />
                    )}
                    {can('journal.view') && (
                        <Row icon={<Tile><KBulb size={16} /></Tile>} title={tr.hub.senseRow} sub={tr.one.pages.sense.lead} onClick={() => panel.go('settings', 'sense')} />
                    )}
                </Section>
                {(where || canAsk || canKnow) && (
                    <Section title={w.whereAndHow} group>
                        {where && (
                            <Row
                                icon={<Tile><KDevices size={16} /></Tile>}
                                title={w.whereThinks}
                                sub={`${where.title}. ${where.sub}`}
                                value={where.tone ? <State tone={where.tone}>{tr.brain.notChosen}</State> : where.value && <span class="k-set-main-clip">{where.value}</span>}
                                onClick={thinksWhere.offered ? thinksWhere.open : where.device ? () => panel.go('settings', 'devices', where.device) : undefined}
                            />
                        )}
                        {canAsk && <Row icon={<Tile><KChat size={16} /></Tile>} title={t.askTitle} sub={t.askSub} onClick={() => setOpen({ kind: 'ask' })} />}
                        {canKnow && <Row icon={<Tile><KInfo size={16} /></Tile>} title={t.nowTitle} sub={t.nowSub} onClick={() => setOpen({ kind: 'now' })} />}
                    </Section>
                )}
            </More>
            {thinksWhere.window}

            {openProvider && providerWindow(openProvider)}
            {open?.kind === 'one' && oneWindow}
            {open?.kind === 'effort' && effortWindow}
            {open?.kind === 'backup' && (
                <Sheet title={t.backupTitle} about={t.backupAbout} onClose={close}>
                    <BackupPicker view={view} onView={setView} />
                </Sheet>
            )}
            {open?.kind === 'ask' && <AskSheet onClose={close} />}
            {open?.kind === 'now' && <NowKnownSheet onClose={close} />}
            {open?.kind === 'add' && (
                <AddProvider
                    presets={presets}
                    firstOne={!choice.fast}
                    invite={!!view.invite}
                    onClose={close}
                    onDone={(fresh) => {
                        if (fresh) setView(fresh);
                        else void load();
                    }}
                />
            )}
        </>
    );
}

/** A day of the month by the panel's language: «23 января». */
const dayOf = (iso: string | undefined): string => (iso ? formatDate(iso, { day: 'numeric', month: 'long' }) : '');

/** A budget's name: the hub's own words for the four it knows, the cloud's title for any other. */
function pocketName(pocket: SubscriptionPocket): string {
    const t = tr.brain;
    switch (pocket.id) {
        case 'plan':
            return t.pocketPlan;
        case 'agent':
            return t.pocketAgent;
        case 'machine':
            return t.pocketMachine;
        case 'topup':
            return t.pocketTopup;
        default:
            return pocket.title ?? pocket.id;
    }
}

/**
 * A budget's line and the share its bar shows. A budget with no period of its own (the trial week) is counted by its
 * day alone. Bought tokens never refill: what is left of them burns on a date.
 */
function pocketLine(pocket: SubscriptionPocket): { text: string; value: number } {
    const t = tr.brain;
    const day = pocket.day ? t.quotaDay(pocket.day.percent, pocket.day.resetsAt ? clock(pocket.day.resetsAt) : '') : '';
    if (pocket.day && !pocket.resetsAt && !pocket.expiresAt) return { text: day, value: pocket.day.percent };
    const whole = pocket.expiresAt ? t.pocketBurns(pocket.percent, dayOf(pocket.expiresAt)) : t.pocketSpent(pocket.percent, dayOf(pocket.resetsAt));
    return { text: day ? `${whole}. ${day}` : whole, value: pocket.percent };
}

/** The plan's line under its name: what it holds and its date. */
function planLine(plan: ProviderSubscription['plan'], services: ProviderSubscription['services']): string {
    const t = tr.brain;
    const words = { thinking: t.planThinking, hearing: t.planHearing, voice: t.planVoice, machine: t.planMachine };
    const holds = services.length > 0 ? t.planHolds(formatList(services.map((service) => words[service]))) : '';
    const date = dayOf(plan.endsAt);
    const when =
        plan.state === 'ended'
            ? t.planOver(date)
            : plan.state === 'grace'
              ? t.planGrace(date)
              : plan.state === 'active' && date
                ? plan.renews
                    ? t.planRenews(date)
                    : t.planUntil(date)
                : '';
    if (plan.state === 'none') return holds || t.planNoneSub;
    return [holds, when].filter(Boolean).join('. ');
}

/** The cabinet's pages in the order of their buttons: the last one is the cabinet itself, where the spending is shown. */
const PAGES: AccountPage[] = ['plans', 'topup', 'manage', 'usage'];

/**
 * The account at DuoWave (docs/plans/cloud-subscription.md, stage 1): the plan by its name, every budget as a share
 * with its date (from 80% amber, spent red: a person sees a share, never the number), and the pages of the cabinet
 * the account offers. A page is asked from the hub at the press: it adds the way back here and the panel's language,
 * and then asks the account often, so a new plan or bought tokens show here by themselves.
 */
function SubscriptionRows({
    subscription,
    held,
    onView,
    onBackup,
}: {
    subscription: ProviderSubscription;
    held: string[];
    onView: (view: BrainView) => void;
    /** Where a key of the person's own is chosen: the backup's window. */
    onBackup: () => void;
}) {
    const t = tr.brain;
    const panel = usePanel();
    const { plan, pockets } = subscription;
    // The plan's hearing and voice are chosen where every hearing and voice is (stage 2): the way there.
    const speech = subscription.services.some((service) => service === 'hearing' || service === 'voice');
    const [opening, setOpening] = useState<AccountPage | null>(null);
    /** A page the browser did not let open at the press: its button is a link to it. */
    const [link, setLink] = useState<{ name: AccountPage; url: string } | null>(null);
    const [error, setError] = useState<string | null>(null);
    const labels: Record<AccountPage, string> = { plans: plan.state === 'ended' ? t.pageRenew : t.pagePlans, topup: t.pageTopup, manage: t.pageManage, usage: t.cabinet };
    const spent = pockets.some((pocket) => pocket.level === 'out' || pocket.level === 'last');
    // The one button that answers what is wrong now: no plan — the plans, a budget near its end — more tokens.
    const main: AccountPage | null = plan.state === 'none' || plan.state === 'ended' ? 'plans' : spent ? 'topup' : null;
    // The tasks: the one use a person answers for at a budget's end (stage 3). Held, they wait or go to their own key;
    // the answer may be changed while DuoWave holds them.
    const tasks = subscription.uses.find((one) => one.use === 'agent');
    const asking = subscription.uses.find((one) => one.asks);
    const [sure, setSure] = useState(false);
    const [choosing, setChoosing] = useState<'own' | 'wait' | null>(null);
    const choose = (choice: 'own' | 'wait') => {
        setError(null);
        setChoosing(choice);
        api.accountChoose('agent', choice)
            .then((view) => {
                setSure(false);
                onView(view);
            })
            .catch((e) => setError(problemOf(e)))
            .finally(() => setChoosing(null));
    };
    const tasksHeld = can('models.manage') && !!tasks && (!!tasks.asks || tasks.state === 'own' || tasks.state === 'waiting');
    const open = (name: AccountPage) => {
        setError(null);
        setLink(null);
        setOpening(name);
        openAccountPage(name, asking?.use)
            .then((url) => url && setLink({ name, url }))
            .catch((e) => setError(problemOf(e)))
            .finally(() => setOpening(null));
    };
    // In a phone's app no page where one pays: the stores allow such a link in some countries only (stage 5).
    const pages = inPhoneApp() ? [] : PAGES.filter((name) => subscription.links.includes(name));
    const title = plan.state === 'none' ? t.planNone : plan.tier === 'trial' ? t.accessTrial : (plan.title ?? plan.tier ?? t.planNone);
    return (
        <Section title={t.planSection}>
            {[...new Set([...held, ...subscription.uses.flatMap((one) => (one.asks && one.state !== 'absent' && one.words ? [one.words] : []))])].map((words) => (
                <Note key={words} tone="warn">
                    {words}
                </Note>
            ))}
            <RowGroup>
                <Row title={title} sub={planLine(plan, subscription.services)} />
                {speech && <Row compact title={t.planSpeech} sub={t.planSpeechSub} onClick={() => panel.go('settings', 'talk')} />}
                {pockets.map((pocket) => {
                    const line = pocketLine(pocket);
                    const tone = pocket.level === 'out' ? ' is-danger' : pocket.level === 'fine' ? '' : ' is-warn';
                    return (
                        <Row
                            key={pocket.id}
                            title={
                                <span class={`k-set-main-quota${tone}`}>
                                    <span>{pocketName(pocket)}</span>
                                    <Progress value={line.value} label={`${pocketName(pocket)}. ${line.text}`} />
                                </span>
                            }
                            sub={line.text}
                        />
                    );
                })}
            </RowGroup>
            {pages.length > 0 && (
                <div class="k-set-main-links">
                    {pages.map((name) =>
                        link?.name === name ? (
                            <Button key={name} kind="dark" href={link.url} target="_blank">
                                {t.pageOpen(labels[name])}
                            </Button>
                        ) : (
                            // One dark button per place: a page waiting to be opened by hand takes it from the main one.
                            <Button key={name} kind={main === name && !link ? 'dark' : 'outline'} busy={opening === name} disabled={opening !== null} onClick={() => open(name)}>
                                {labels[name]}
                            </Button>
                        ),
                    )}
                </div>
            )}
            {tasksHeld && (
                <>
                    {tasks.state === 'own' ? (
                        <Note>{t.ownKeyNow(subscription.own?.title ?? '')}</Note>
                    ) : tasks.state === 'waiting' ? (
                        <Note>{t.waitingNow}</Note>
                    ) : (
                        // A plan that never held the tasks is no trouble: said quietly.
                        tasks.state === 'absent' && tasks.words && <Note>{tasks.words}</Note>
                    )}
                    {/* Whose key pays is said before the switch, never after it. */}
                    {sure && subscription.own ? (
                        <>
                            <Note>{t.ownKeyAsk(subscription.own.title)}</Note>
                            <div class="k-set-main-links">
                                <Button kind="dark" busy={choosing === 'own'} disabled={choosing !== null} onClick={() => choose('own')}>
                                    {t.ownKeyYes}
                                </Button>
                                <Button disabled={choosing !== null} onClick={() => setSure(false)}>
                                    {t.ownKeyCancel}
                                </Button>
                            </div>
                        </>
                    ) : (
                        <div class="k-set-main-links">
                            {tasks.state !== 'own' && (
                                <Button disabled={choosing !== null} onClick={() => (subscription.own ? setSure(true) : onBackup())}>
                                    {t.ownKeyUse}
                                </Button>
                            )}
                            {tasks.state !== 'waiting' && tasks.state !== 'absent' && (
                                <Button busy={choosing === 'wait'} disabled={choosing !== null} onClick={() => choose('wait')}>
                                    {t.waitBudget}
                                </Button>
                            )}
                        </div>
                    )}
                </>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Section>
    );
}

/**
 * DuoWave's spend on its account (contract quota-headers.md): the share of the day and of the week, the time here, on
 * this computer. From 80% amber, at 100% red. The gateway's numbers are its own tokens, not the model's: not shown.
 */
function QuotaRows({ quota }: { quota: ProviderQuota }) {
    const percent = (used: number, limit: number) => (limit > 0 ? Math.min(100, Math.floor((used * 100) / limit)) : 100);
    const lines: Array<{ text: string; value: number }> = [];
    if (quota.day) {
        const value = percent(quota.day.used, quota.day.limit);
        lines.push({ text: tr.brain.quotaDay(value, quota.day.resetsAt ? clock(quota.day.resetsAt) : ''), value });
    }
    if (quota.period) {
        const value = percent(quota.period.used, quota.period.limit);
        const date = quota.period.resetsAt ? new Date(quota.period.resetsAt).toLocaleDateString(locale(), { day: 'numeric', month: 'long' }) : '';
        lines.push({ text: tr.brain.quotaWeek(value, date), value });
    }
    if (lines.length === 0) return null;
    return (
        <Section title={tr.brain.quotaSection} group>
            {lines.map((line) => (
                <Row
                    key={line.text}
                    title={
                        <span class={`k-set-main-quota${line.value >= 100 ? ' is-danger' : line.value >= 80 ? ' is-warn' : ''}`}>
                            <span>{line.text}</span>
                            <Progress value={line.value} label={line.text} />
                        </span>
                    }
                />
            ))}
        </Section>
    );
}

/** «Что сейчас знает ИИ» (docs/plans/audio-interface.md, «Блок «Сейчас»»): the text the model gets with every question. */
function NowKnownSheet({ onClose }: { onClose: () => void }) {
    const t = tr.brain;
    const [text, setText] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const read = usePoll({
        every: 15_000,
        read: () =>
            api
                .talkNow()
                .then((now) => {
                    setText(now.text);
                    setError(null);
                })
                .catch((e) => setError(problemOf(e))),
    });
    return (
        <Sheet title={t.nowTitle} about={t.nowSub} onClose={onClose}>
            {error ? <Note tone="danger">{error}</Note> : text === null ? <SkeletonRows rows={2} label={t.nowReading} /> : text ? <div class="k-set-main-pre">{text}</div> : <Note>{t.nowEmpty}</Note>}
            <p class="k-sub">{t.nowAbout}</p>
            <div>
                <Button size="sm" onClick={read}>
                    {t.nowRefresh}
                </Button>
            </div>
        </Sheet>
    );
}

/** «When the model ran out of its limit and there is no backup»: ask by voice (the default), hand to Alice, say when. */
const ON_LIMIT: Array<{ id: OnLimit; label: () => string }> = [
    { id: 'ask', label: () => tr.brain.onLimitAsk },
    { id: 'alice', label: () => tr.brain.onLimitAlice },
    { id: 'say', label: () => tr.brain.onLimitSay },
];

/**
 * «Запасная»: who answers when the chosen model did not (a limit, no connection, a Turbo asleep) and what happens to a
 * question without one. The window of «Модель» and the page of the home (`BackupChoice`) show the same.
 */
function BackupPicker({ view, onView }: { view: BrainView; onView: (view: BrainView) => void }) {
    const t = tr.brain;
    const [busy, setBusy] = useState(false);
    /** What the person picked, while its answer is on its way. */
    const [picked, setPicked] = useState<string | undefined>(undefined);
    const [said, setSaid] = useState<Said>({});
    const panel = usePanel();
    // A speaker in the home: connected or asking to be. null (the list not read) is taken as one, as before.
    const hasSpeaker = panel.stations === null || panel.stations.some((entry) => entry.status !== 'blocked');
    const mayChoose = can('models.manage');
    const { choice, providers } = view;
    const backup = choice.backup ?? null;
    const where = backupPlace(view);
    const helperOf = (pick: BrainPick | null | undefined) => (pick ? providers.find((provider) => provider.id === pick.provider)?.helper : undefined);
    // Computers whose model answers (not this computer's own model server: the gateway's note speaks of it).
    const turbos = [choice.fast, choice.smart]
        .map((pick) => helperOf(pick))
        .filter((helper, i, all): helper is NonNullable<ProviderView['helper']> => !!helper && !helper.builtin && all.findIndex((other) => other?.id === helper.id) === i);
    const backupHelper = helperOf(backup)?.id;
    const besideMain = !!backupHelper && [choice.fast, choice.smart].some((pick) => helperOf(pick)?.id === backupHelper);
    const shut = view.note?.kind === 'backupClosed' && !besideMain;
    const apply = async (value: string): Promise<void> => {
        setBusy(true);
        setPicked(value);
        setSaid({});
        try {
            onView(await api.chooseBrain({ backup: backupOf(value, !!choice.autoBackup) }));
            setSaid({ notice: t.applied });
        } catch (e) {
            setSaid({ error: problemOf(e) });
        } finally {
            setBusy(false);
            setPicked(undefined);
        }
    };
    const setOnLimit = async (onLimit: OnLimit): Promise<void> => {
        setBusy(true);
        setSaid({});
        try {
            onView(await api.chooseBrain({ onLimit }));
            setSaid({ notice: t.applied });
        } catch (e) {
            setSaid({ error: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    const onLimit = choice.onLimit ?? 'ask';
    const list = comboOf(view, 'backup');
    return (
        <>
            {/* One row with a drop-down list, as the fast and the smart one in «Модель» (owner 19.12). */}
            <div class="k-group bm-picks">
                <div class="bm-pick">
                    <span class="bm-pick-t">
                        <b>{t.backup}</b>
                    </span>
                    <ModelCombo
                        label={t.backupTitle}
                        value={busy && picked !== undefined ? picked : backupShown(choice)}
                        blank={list.blank}
                        groups={list.groups}
                        disabled={!mayChoose || busy}
                        onPick={(value) => void apply(value)}
                    />
                </div>
            </div>
            {/* Without a backup: through a speaker (a station, or a computer that answers one) a «Алиса + ваш ИИ»
                question goes to Alice; in «Микрофон» there is no Alice. */}
            {turbos.map((helper) => (
                <p key={helper.id} class="k-sub">
                    {t.helperState(helper.name, isUp(helper))}{' '}
                    {backup && where && backupHelper !== helper.id && !shut
                        ? t.helperIfAway(where.title, backup.model)
                        : backup && where
                          ? t.helperBackupIdle
                          : byMode(t.helperIfAwayStation, t.helperIfAwayComputer)}
                </p>
            ))}
            {backupIdle(choice, [choice.fast, choice.smart].some((pick) => !!helperOf(pick))) && <Note>{tr.brain.backupGatewayIdle}</Note>}
            {where && <p class="k-sub">{t.backupExplain(where.title, where.cloud)}</p>}
            {/* A gateway before the limits (0.18) sends no `onLimit`: nothing to choose there. */}
            {choice.onLimit && (
                <Section title={t.onLimitTitle}>
                    <Chips label={t.onLimitTitle}>
                        {/* Alice answers only through a speaker: with none in the home her choice is not offered, unless it
                            is the one already chosen (owner 20.12). */}
                        {ON_LIMIT.filter((option) => option.id !== 'alice' || hasSpeaker || onLimit === 'alice').map((option) => (
                            <ChipButton key={option.id} selected={onLimit === option.id} disabled={!mayChoose || busy} onClick={() => void setOnLimit(option.id)}>
                                {option.label()}
                            </ChipButton>
                        ))}
                    </Chips>
                    {(hasSpeaker || onLimit === 'alice') && <p class="k-sub">{t.onLimitSub}</p>}
                </Section>
            )}
            {view.note && <Note tone={view.note.kind === 'backupAuto' ? undefined : 'warn'}>{view.note.text}</Note>}
            <SaidNote said={said} />
        </>
    );
}

/**
 * «Если Турбо уснёт» → «Думает» on the page of the home (decision of 16.11): the row of the backup, as on «Модель», and
 * the same window behind it, with its own reading of the gateway.
 */
export function BackupChoice() {
    const panel = usePanel();
    const [view, setView] = useState<BrainView | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [open, setOpen] = useState(false);
    // Every 15 s and on the gateway's news: the backup the gateway sets itself right after a choice shows at once.
    usePoll({
        every: 15_000,
        version: panel.version,
        read: () =>
            api.brain().then(
                (fresh) => {
                    setView(fresh);
                    setError(null);
                },
                (e) => setError(problemOf(e)),
            ),
    });
    if (!view) return error ? <Note tone="danger">{error}</Note> : <SkeletonRows rows={1} icon label={tr.brain.reading} />;
    return (
        <div class="k-set-main-picks">
            <RowGroup>
                <Row
                    icon={
                        <Tile>
                            <KShield size={16} />
                        </Tile>
                    }
                    title={tr.brain.backup}
                    sub={tr.brain.backupSub}
                    value={<span class="k-set-main-clip">{backupWords(view.choice)}</span>}
                    onClick={() => setOpen(true)}
                />
            </RowGroup>
            {open && (
                <Sheet title={tr.brain.backupTitle} about={tr.brain.backupAbout} onClose={() => setOpen(false)}>
                    <BackupPicker view={view} onView={setView} />
                </Sheet>
            )}
        </div>
    );
}

/**
 * «Добавить аккаунт ИИ»: which one first (ready services and an own address), then its key, address and fields.
 * «Проверить и сохранить» saves and checks at once; the first account that works is offered to answer. A service with
 * a sign-in (OpenRouter) needs no key pasted: «Войти через …» adds the account without one, the key comes with the
 * sign-in.
 */
function AddProvider({
    presets,
    firstOne,
    invite,
    onClose,
    onDone,
}: {
    presets: ProviderPreset[];
    firstOne: boolean;
    /** DuoWave's invite code is already at the gateway: DuoWave's sign-in is «Получить подарок». */
    invite: boolean;
    onClose: () => void;
    onDone: (fresh?: BrainView) => void;
}) {
    const t = tr.brain;
    const [preset, setPreset] = useState<ProviderPreset | null>(null);
    const [key, setKey] = useState('');
    const [url, setUrl] = useState('');
    const [title, setTitle] = useState('');
    const [fields, setFields] = useState<Record<string, string>>({});
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [result, setResult] = useState<{ provider: ProviderView; check: ProviderCheck } | null>(null);
    /** An account already added by a sign-in: a key pasted later goes to it, not to a second one like it. */
    const [created, setCreated] = useState<ProviderView | null>(null);
    /**
     * DuoWave's invite code (remark 19 after 0.18.2: there was nowhere to type it here): what is typed and whether it is
     * being saved. The code goes before the sign-in: the gift comes only at the very first sign-in on the site.
     */
    const [inviteDraft, setInviteDraft] = useState('');
    const [inviteBusy, setInviteBusy] = useState(false);

    const checked = async (provider: ProviderView) => {
        setBusy(true);
        setError(null);
        try {
            setResult({ provider, check: await api.checkProvider(provider.id) });
            onDone();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    const signIn = useSignIn(() => {
        if (created) void checked(created);
    });

    const start = (chosen: ProviderPreset) => {
        setPreset(chosen);
        setUrl(chosen.baseUrl ?? '');
        setTitle('');
        setFields({});
        setKey('');
        setError(null);
        if (created && created.preset !== chosen.id) setCreated(null);
    };

    const fieldsOf = (chosen: ProviderPreset) => ({
        ...(title.trim() ? { title: title.trim() } : {}),
        ...(chosen.editableUrl ? { baseUrl: url.trim() } : {}),
        options: fields,
    });

    /** Sign in: the account is added without a key (if it is not there yet), then the service's page. */
    const beginSignIn = (chosen: ProviderPreset, service: string) =>
        signIn.start('new', service, async () => {
            const provider = created ?? (await api.addProvider({ preset: chosen.id, ...fieldsOf(chosen) }));
            setCreated(provider);
            onDone();
            return api.signInProvider(provider.id);
        });

    const saveInvite = async () => {
        if (!inviteDraft.trim() || inviteBusy) return;
        setInviteBusy(true);
        setError(null);
        try {
            onDone(await api.setInvite(inviteCode(inviteDraft) || null));
            setInviteDraft('');
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setInviteBusy(false);
        }
    };

    const save = async () => {
        if (!preset) return;
        setBusy(true);
        setError(null);
        try {
            const given = { ...fieldsOf(preset), ...(key.trim() ? { key: key.trim() } : {}) };
            const provider = created ? await api.updateProvider(created.id, given) : await api.addProvider({ preset: preset.id, ...given });
            const check = await api.checkProvider(provider.id);
            setResult({ provider, check });
            onDone();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    const useIt = async () => {
        if (!result?.check.model) return;
        setBusy(true);
        try {
            onDone(await api.chooseBrain({ fast: { provider: result.provider.id, model: result.check.model } }));
            onClose();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    if (!preset) {
        return (
            <Sheet title={t.addTitle} about={t.addAbout} onClose={onClose}>
                <RowGroup>
                    {[...presets]
                        .sort((a, b) => a.order - b.order)
                        .map((entry) => (
                            <Row
                                key={entry.id}
                                icon={<ProviderIcon brand={entry.brand} title={entry.title} />}
                                title={entry.title}
                                sub={entry.description}
                                value={entry.local ? <Chip tone="ok">{t.home}</Chip> : undefined}
                                onClick={() => start(entry)}
                            />
                        ))}
                </RowGroup>
            </Sheet>
        );
    }

    const words = result ? checkWords(result.check) : null;
    const keyless = !!preset.signIn?.keyless;
    const duowave = preset.id === 'duowave';
    const signInLabel = signIn.starting
        ? t.opening
        : duowave
          ? invite
              ? t.inviteGift
              : t.inviteNoCode
          : (preset.signIn?.label ?? t.signInWith(preset.signIn?.with ?? preset.title));
    const signInButton = (main: boolean) =>
        preset.signIn && (
            <Button kind={main ? 'dark' : 'plain'} busy={signIn.starting} disabled={busy} onClick={() => preset.signIn && beginSignIn(preset, preset.signIn.with)}>
                {signInLabel}
            </Button>
        );
    // At the bottom: «Назад» to the list and the main one — «Проверить и сохранить» or, when no key is needed,
    // «Войти через …»; after the check — «Отвечать моделью …» (the first account). The cross closes.
    const footer = result ? (
        firstOne && result.check.ok && result.check.model ? (
            <Button kind="dark" busy={busy} onClick={() => void useIt()}>
                {t.useIt(result.check.model)}
            </Button>
        ) : undefined
    ) : (
        <>
            <Button onClick={() => setPreset(null)}>{t.back}</Button>
            <span class="k-win-grow" />
            {keyless ? (
                signInButton(true)
            ) : (
                <Button kind="dark" busy={busy} disabled={(preset.needsKey && !key.trim()) || (preset.editableUrl && !url.trim())} onClick={() => void save()}>
                    {busy ? t.checking : t.checkAndSave}
                </Button>
            )}
        </>
    );
    const home = preset.local || (preset.editableUrl && url.trim() && isHomeAddress(url.trim()));
    return (
        <Sheet
            title={preset.title}
            about={home ? t.aboutHomeAddress : preset.editableUrl && !url.trim() ? t.aboutOwnAddress : t.aboutInternet}
            icon={<ProviderMark brand={preset.brand} title={preset.title} big />}
            onClose={onClose}
            footer={footer}
        >
            {!result && (
                <>
                    <p class="k-lead">{preset.description}</p>
                    {preset.signIn && (
                        <Section title={t.signInSection}>
                            {/* DuoWave: the invite code first, above the sign-in; accepted — a line, and the sign-in
                                brings the gift. No code — «Войти через DuoWave без кода». */}
                            {duowave &&
                                (invite ? (
                                    <Note>{t.inviteHere}</Note>
                                ) : (
                                    <form
                                        class="k-set-main-inline"
                                        onSubmit={(event) => {
                                            event.preventDefault();
                                            void saveInvite();
                                        }}
                                    >
                                        <Field label={t.inviteAsk}>
                                            {(id) => (
                                                <Input
                                                    id={id}
                                                    autocomplete="off"
                                                    spellcheck={false}
                                                    placeholder="s_…"
                                                    value={inviteDraft}
                                                    onInput={(event) => setInviteDraft((event.target as HTMLInputElement).value)}
                                                />
                                            )}
                                        </Field>
                                        <Button type="submit" busy={inviteBusy} disabled={!inviteDraft.trim()}>
                                            {t.inviteSave}
                                        </Button>
                                    </form>
                                ))}
                            {duowave && !invite && <p class="k-small">{t.inviteWhy}</p>}
                            {!keyless && <div>{signInButton(false)}</div>}
                            <p class="k-sub">{keyless ? t.keylessNote(preset.signIn.with) : t.keyCreated(preset.signIn.with)}</p>
                            {keyless && preset.usageUrl && (
                                <div class="k-set-main-links">
                                    <Button kind="outline" size="sm" href={preset.usageUrl} target="_blank">
                                        {t.limits}
                                    </Button>
                                </div>
                            )}
                            {signIn.steps && <Steps>{signIn.steps}</Steps>}
                        </Section>
                    )}
                    <form
                        class="k-page"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void save();
                        }}
                    >
                        {preset.editableUrl && (
                            <Field label={t.address}>
                                {(id) => <Input id={id} mono value={url} placeholder="http://localhost:8000/v1" onInput={(event) => setUrl((event.target as HTMLInputElement).value)} />}
                            </Field>
                        )}
                        {!keyless && (
                            <Field
                                label={preset.needsKey ? t.keyField : t.keyFieldOptional}
                                note={
                                    preset.keyUrl && (
                                        <a class="k-link" href={preset.keyUrl} target="_blank" rel="noopener noreferrer">
                                            {t.whereKey}
                                        </a>
                                    )
                                }
                            >
                                {(id) => <Input id={id} type="password" mono autocomplete="off" value={key} onInput={(event) => setKey((event.target as HTMLInputElement).value)} />}
                            </Field>
                        )}
                        {keyless && preset.keyUrl && (
                            <a class="k-link" href={preset.keyUrl} target="_blank" rel="noopener noreferrer">
                                {t.whereKey}
                            </a>
                        )}
                        {(preset.fields ?? []).map((field) => (
                            <Field key={field.id} label={field.title}>
                                {(id) => (
                                    <Input
                                        id={id}
                                        value={fields[field.id] ?? ''}
                                        placeholder={field.placeholder}
                                        onInput={(event) => setFields((all) => ({ ...all, [field.id]: (event.target as HTMLInputElement).value }))}
                                    />
                                )}
                            </Field>
                        ))}
                        <Field label={t.titleField}>
                            {(id) => <Input id={id} value={title} placeholder={preset.title} onInput={(event) => setTitle((event.target as HTMLInputElement).value)} />}
                        </Field>
                        {/* Enter in a field saves, as the main button does. */}
                        <button type="submit" hidden />
                    </form>
                    <p class="k-small">{keyless ? byMode(t.loginStoredSpeaker, t.loginStoredComputer) : t.keyStored}</p>
                </>
            )}
            {result && words && <Note tone={words.ok ? undefined : 'warn'}>{words.ok ? t.savedOk(words.text) : t.savedFailed(words.text)}</Note>}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}
