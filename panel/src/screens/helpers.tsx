// The parts of the hub and its Turbos the device windows use (docs/plans/one-interface-devices.md; before: a device's
// page, docs/plans/one-interface.md, stage 8, and «Дом», docs/plans/home-and-helpers.md, block 1). People call a helper
// «Турбо», and the gateway «хаб» (only with a second device). Here: one change of the list of Turbos, who gives each
// thing now, keep-awake, how to talk to DuoWave, «Что уходит из дома» (a page of «Приватность»: what stands in when a
// Turbo sleeps and the regulator), the name windows, «Что брать у него» and adding a Turbo by its address and
// connection key, typed, pasted whole or read from a photo of its QR (our own reader, ui/qr-read.ts).

import { useEffect, useRef, useState } from 'preact/hooks';

import { api, can, ownApi, problemOf } from '../api';
import type { Ability, HelperView, HelpersView, VoiceInput, WhereRow } from '../api';
import {
    ABILITIES,
    ABILITY_ICONS,
    AWAYS,
    abilityAbout,
    abilityTitle,
    applyHelpers,
    awayLine,
    awayTitle,
    looksLikeKey,
    parseConnection,
    placeTitle,
    readHelpers,
    useHelpers } from '../helpers';
import { tr } from '../i18n';
import { ChoiceGroup, ChoiceRow, type Line } from '../kit/areas/set-home';
import { KBackIcon, KDown, KMic } from '../kit/icons';
import { Button, Chip, Field, Input, Note, Row, Section, SkeletonRows, State, Tile, Toggle } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { since } from '../time';
import { ask } from '../ui/confirm';
import { decodeQr } from '../ui/qr-read';
import { SaveBar, Sheet, WinSection } from '../ui/sheet';
import { noteVoiceInput, onComputer, useOnComputer } from '../voice-input';
import { BackupChoice } from './brain';
import { fallOf, turboOf } from './turbo-model';
import { HubPlaceSection } from './hub-move';

/** Abilities this panel knows (a newer gateway may list more). */
const known = (helper: HelperView) => helper.abilities.filter((ability) => ability.id in ABILITY_ICONS);

/** One change of the list: its answer is the whole list; a refusal shows the gateway's words and the list is read afresh. */
export function useHelpersChange() {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const run = async (job: () => Promise<HelpersView | void>): Promise<boolean> => {
        setBusy(true);
        setError(null);
        try {
            const answer = await job();
            if (answer) applyHelpers(answer);
            return true;
        } catch (e) {
            setError(problemOf(e));
            // Afresh: a swap of the order shown before the answer goes.
            void readHelpers(true);
            return false;
        } finally {
            setBusy(false);
        }
    };
    return { busy, error, run };
}

// ─── Who does a thing now ────────────────────────────────────────

type Tone = 'own' | 'agent' | 'out' | 'off' | 'bad';

/** Where a thing happens: at home, at a Turbo out of home, in a cloud or at Yandex, nowhere. */
export function Where({ text, tone }: { text: string; tone: Tone }) {
    return <span class={`k-set-home-where is-${tone}`}>{text}</span>;
}

export function giverOf(row: WhereRow | undefined, ability: Ability, view: HelpersView, station: boolean): { text: string; tone: Tone } {
    const t = tr.helpers;
    if (!row) return { text: t.whereUnknown, tone: 'off' };
    if (row.by === 'helper') {
        const helper = view.helpers.find((entry) => entry.id === row.helper);
        const home = helper ? helper.builtin || helper.kind === 'home' : row.reach === 'home';
        return { text: row.name ?? helper?.name ?? t.whereUnknown, tone: home ? 'own' : 'agent' };
    }
    // The model of no helper and no cloud (a person's own server at home) is `here` with its title: the title, not the
    // place — on a speaker «сама колонка» would claim a model it does not run.
    if (row.by === 'here') return { text: row.name ?? (station ? t.whereHereStation : t.whereHereComputer), tone: 'own' };
    if (row.by === 'cloud') return { text: t.whereCloud(row.name ?? ''), tone: 'out' };
    if (row.by === 'yandex') return { text: ability === 'voice' ? t.whereAliceVoice : t.whereYandex, tone: 'out' };
    // Nobody hears, thinks or speaks — a fault; nobody passes messages — an ordinary home without a Telegram bot.
    return { text: t.whereNone, tone: ability === 'hearing' || ability === 'model' || ability === 'voice' ? 'bad' : 'off' };
}

// ─── The hub's own things ────────────────────────────────────────

/** «Не давать засыпать»: a setting of the DuoWave app; in a browser outside it there is none. */
export function useKeepAwake(own = false): { shown: boolean; on: boolean; busy: boolean; set: (on: boolean) => void } {
    const src = own ? ownApi : api;
    const [state, setState] = useState<{ managed: boolean; keepAwake?: boolean } | null>(null);
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        let alive = true;
        void src
            .desktopAwake()
            .then((fresh) => alive && setState(fresh))
            .catch(() => alive && setState({ managed: false }));
        return () => {
            alive = false;
        };
    }, []);
    return {
        shown: !!state?.managed,
        on: state?.keepAwake !== false,
        busy,
        set: (on) => {
            setBusy(true);
            void src
                .setDesktopAwake(on)
                .then(setState)
                .catch(() => undefined)
                .finally(() => setBusy(false));
        },
    };
}

/** «Как говорить с DuoWave»: through the speaker or with this computer's microphone; asked before the change. */
export function TalkWindow({ onClose }: { onClose: () => void }) {
    const t = tr.voiceInput;
    const computer = useOnComputer();
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const may = can('station.mode');
    const pick = async (input: VoiceInput): Promise<void> => {
        if (input === (computer ? 'computer' : 'station')) return;
        const asked =
            input === 'computer'
                ? { title: t.toComputerTitle, text: t.toComputerText, ok: t.toComputerOk }
                : { title: t.toStationTitle, text: t.toStationText, ok: t.toStationOk };
        if (!(await ask(asked))) return;
        setBusy(true);
        setProblem(null);
        try {
            // The gateway goes to «Своё» and locks it, or gives the former mode back; the panel reads it again itself.
            noteVoiceInput((await api.setTalkInput(input)).input);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet title={tr.setHome.talkTitle} about={tr.setHome.talkLead} onClose={onClose}>
            <ChoiceGroup label={t.howToTalk}>
                <ChoiceRow
                    checked={computer}
                    disabled={busy || !may}
                    icon={
                        <Tile>
                            <KMic size={16} />
                        </Tile>
                    }
                    title={t.optionComputerTitle}
                    sub={t.optionComputerSub}
                    onPick={() => void pick('computer')}
                />
                <ChoiceRow checked={!computer} disabled={busy || !may} title={t.optionStationTitle} sub={t.optionStationSub} onPick={() => void pick('station')} />
            </ChoiceGroup>
            {!may && <p class="k-sub">{t.adminChooses}</p>}
            {problem && <Note tone="danger">{problem}</Note>}
        </Sheet>
    );
}

// ─── A Turbo ─────────────────────────────────────────────────────

export function switchTitle(id: Ability): string {
    const t = tr.setHome;
    switch (id) {
        case 'hearing':
            return t.abilityHearing;
        case 'voice':
            return t.abilityVoice;
        case 'model':
            return t.abilityModel;
        case 'works':
            return t.abilityWorks;
        case 'apps':
            return t.abilityApps;
        default:
            return abilityTitle(id);
    }
}

/** «Выше» of the order: the kit's «down» turned over. */
export function KUp({ size = 18, class: cls }: { size?: number; class?: string }) {
    return <KDown size={size} class={`k-set-home-up${cls ? ` ${cls}` : ''}`} />;
}

export function stateWords(helper: HelperView): string {
    const t = tr.helpers;
    if (helper.builtin) return t.stateHere;
    if (!helper.enabled || helper.state === 'off') return t.stateOff;
    if (helper.state === 'self') return t.stateSelf;
    if (helper.state === 'twin') return t.stateTwin;
    if (helper.state === 'up') return helper.since ? t.stateUp(since(helper.since, true)) : t.stateUpNow;
    if (helper.state === 'down') return helper.since ? t.stateDown(since(helper.since, true)) : t.stateDownNow;
    return t.stateUnknown;
}

/** The dot of a Turbo's state: on the line — green, asleep — red, the rest — grey. */
export function stateTone(helper: HelperView): 'ok' | 'danger' | 'off' {
    if (!helper.enabled || helper.state === 'off') return 'off';
    if (helper.state === 'up' || helper.builtin) return 'ok';
    if (helper.state === 'down') return 'danger';
    return 'off';
}

/**
 * What to say under «Связь»: warnings (kept out, the last check's words, why the link is down) in the warning colour,
 * facts plain. A linked helper's error is its link's reason (stage 7): said once.
 */
export function connectionLines(helper: HelperView, view: HelpersView): Line[] {
    const t = tr.helpers;
    const pin = helper.link?.pin ?? '';
    const linkDown = helper.link?.state === 'down' ? helper.link.reason : undefined;
    const failed = helper.state === 'down' || helper.state === 'twin' || (helper.state === 'unknown' && helper.allowed !== false);
    return [
        { id: 'blocked', text: helper.allowed === false && t.blocked(awayTitle(view.away)), warn: true },
        { id: 'older', text: helper.contract === 0 && helper.version && t.older(helper.version), warn: false },
        { id: 'link', text: helper.link && [t.viaLink, pin.startsWith('public:') ? t.linkPublic(pin.slice(7)) : t.linkPinned].join(' · '), warn: false },
        { id: 'link-down', text: linkDown, warn: true },
        { id: 'error', text: failed && helper.error !== linkDown && helper.error, warn: true },
        // A home computer does not answer: most often its firewall closes it (the Windows test 21.11). What to check
        // is here; the button is on the computer itself.
        { id: 'unreached', text: helper.state === 'down' && helper.kind === 'home' && t.homeUnreached, warn: false },
    ].filter((line) => !!line.text) as Line[];
}

// ─── «Что уходит из дома» ────────────────────────────────────────

/**
 * «Что уходит из дома» (a page of «Приватность»): what stands in when a Turbo sleeps — «Думает» is «Запасная», «Слышит»
 * and «Говорит» are what the hub uses instead (a cloud on a key, Yandex, Alice or nobody, turbo-model.ts); without a
 * Turbo — who does it now — and the regulator «Что может уходить из дома».
 */
export function AwayPage() {
    const panel = usePanel();
    const { view, older, error } = useHelpers();
    const change = useHelpersChange();
    const manage = can('connectors.manage');
    const station = panel.health?.placement?.role === 'station';
    if (older) return <Note>{tr.helpers.olderGateway}</Note>;
    if (!view) return error ? <Note tone="danger">{error}</Note> : <SkeletonRows rows={3} label={tr.helpers.reading} />;
    return (
        <>
            <FallSection view={view} station={station} />
            <Section title={tr.helpers.awayTitle}>
                <ChoiceGroup label={tr.helpers.awayTitle}>
                    {AWAYS.map((value) => (
                        <ChoiceRow
                            key={value}
                            checked={view.away === value}
                            disabled={!manage || change.busy}
                            title={awayTitle(value)}
                            sub={awayLine(value)}
                            onPick={() => view.away !== value && void change.run(() => api.setAway(value))}
                        />
                    ))}
                </ChoiceGroup>
                {change.error && <Note tone="danger">{change.error}</Note>}
                {!manage && <p class="k-sub">{tr.helpers.awayAdminOnly}</p>}
                {!onComputer() && <p class="k-sub">{tr.helpers.awayYandex}</p>}
            </Section>
            <HubPlaceSection />
        </>
    );
}

/**
 * «Если Турбо уснёт»: «Думает» — «Запасная»; «Слышит» and «Говорит» — what the hub uses instead. Without a Turbo — «так
 * сейчас»: who hears and speaks by the rows of «где сейчас»; for the built-in Turbo — «если он не справится».
 */
export function FallSection({ view, station }: { view: HelpersView; station: boolean }) {
    const panel = usePanel();
    const [cloud, setCloud] = useState<{ ear: boolean; voice: boolean }>({ ear: false, voice: false });
    usePoll({
        on: can('connectors.view'),
        every: 30_000,
        version: panel.version,
        read: (signal) =>
            api.connectors().then(({ connectors }) => {
                if (signal.aborted) return;
                const on = (id: string) =>
                    connectors.some((entry) => entry.manifest.id === id && entry.manifest.cloud && (entry.status.state === 'ready' || entry.status.state === 'configured'));
                setCloud({ ear: on('asr'), voice: on('tts') });
            }),
    });
    const turbo = turboOf(view);
    const t = tr.helpers;
    const input = { station, computer: onComputer(), mode: panel.health?.panelMode, away: view.away, cloudEar: cloud.ear, cloudVoice: cloud.voice };
    const fallWords = (ability: 'hearing' | 'voice'): { text: string; tone: Tone } => {
        const { by } = fallOf(ability, input);
        if (by === 'cloud') return { text: ability === 'hearing' ? t.fallCloudEar : t.fallCloudVoice, tone: 'out' };
        if (by === 'yandex') return { text: ability === 'hearing' ? t.fallYandexEar : t.fallAliceVoice, tone: 'out' };
        if (by === 'text') return { text: t.fallText, tone: 'off' };
        return { text: t.fallNone, tone: 'off' };
    };
    const [title, sub] = !turbo ? [t.fallTitleNone, t.fallSubNone] : turbo.builtin ? [t.fallTitleBuiltin, t.fallSubBuiltin] : [t.fallTitle, t.fallSub];
    const modeFalls = !!turbo && !turbo.builtin && fallOf('hearing', input).modeFalls;
    const ThinksIcon = ABILITY_ICONS.model;
    return (
        <Section title={title} aside={sub}>
            <div class="k-group">
                <Row
                    icon={
                        <Tile>
                            <ThinksIcon size={16} />
                        </Tile>
                    }
                    title={abilityTitle('model', true)}
                    sub={turbo ? t.fallThinksSub : t.fallThinksSubNone}
                />
                {can('connectors.view') && (
                    <div class="k-set-home-block">
                        <BackupChoice />
                    </div>
                )}
                {(['hearing', 'voice'] as const).map((ability) => {
                    const Icon = ABILITY_ICONS[ability];
                    // With a Turbo: what stands in when it sleeps; without: who does it now, as the gateway says.
                    const giver = turbo && turbo.gives.includes(ability) ? fallWords(ability) : giverOf(view.now.find((row) => row.ability === ability), ability, view, station);
                    return (
                        <Row
                            key={ability}
                            icon={
                                <Tile>
                                    <Icon size={16} />
                                </Tile>
                            }
                            title={abilityTitle(ability, true)}
                            value={<Where text={giver.text} tone={giver.tone} />}
                        />
                    );
                })}
            </div>
            {modeFalls && <p class="k-sub">{t.fallModeBecomes}</p>}
        </Section>
    );
}

// ─── Windows ─────────────────────────────────────────────────────

/**
 * A name for a Turbo or for this hub: one field; changed — «Есть изменения · Отменить · Сохранить» below (nothing
 * changed — nothing sent, Enter closes); the gateway's words on a refusal. `loading` — the name is still being read:
 * the window is already open, a grey row in the field's place.
 */
export function NameWindow({
    title,
    name,
    placeholder,
    hint,
    loading = false,
    onSave,
    onClose,
}: {
    title: string;
    name: string;
    placeholder?: string;
    hint?: string;
    loading?: boolean;
    onSave: (name: string) => Promise<void>;
    onClose: () => void;
}) {
    /** What is typed; untouched (null) — the name as read, which may come after the window opened. */
    const [typed, setTyped] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const value = typed ?? name;
    const dirty = !loading && value.trim() !== name.trim();
    const save = async (): Promise<void> => {
        if (loading) return;
        if (value.trim() === name.trim()) return onClose();
        setBusy(true);
        setError(null);
        try {
            await onSave(value.trim());
            onClose();
        } catch (e) {
            setError(problemOf(e));
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={title}
            onClose={onClose}
            footer={dirty || busy ? <SaveBar dirty={dirty} busy={busy} saveLabel={tr.helpers.save} onRevert={() => (setTyped(null), setError(null))} onSave={() => void save()} /> : undefined}
        >
            {loading ? (
                <SkeletonRows rows={1} label={tr.helpers.reading} />
            ) : (
                <form
                    onSubmit={(event) => {
                        event.preventDefault();
                        void save();
                    }}
                >
                    <Field label={tr.helpers.nameField} note={hint}>
                        {(id) => <Input id={id} value={value} placeholder={placeholder} data-autofocus onInput={(event) => setTyped((event.currentTarget as HTMLInputElement).value)} />}
                    </Field>
                </form>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/**
 * This hub's name, as Turbos see it (`/api/v1/gateway/self`): the field holds a person's own name, the default is its
 * hint. Saved empty or as the default, the name is the default again — it then follows the station's model once known
 * and the reader's language. The window opens at once and shows the field once the name is read; not read (no right to
 * it) — the name as shown, kept as given.
 */
export function HubNameWindow({ name, onClose }: { name: string; onClose: () => void }) {
    const [self, setSelf] = useState<Awaited<ReturnType<typeof api.gatewaySelf>> | null>();
    useEffect(() => {
        let alive = true;
        api.gatewaySelf().then(
            (view) => alive && setSelf(view),
            () => alive && setSelf(null),
        );
        return () => {
            alive = false;
        };
    }, []);
    const fallback = self?.defaultName;
    return (
        <NameWindow
            title={tr.helpers.gatewayNameTitle}
            name={self ? (self.named ? self.name : '') : name}
            placeholder={fallback}
            hint={fallback && tr.helpers.gatewayNameDefault}
            loading={self === undefined}
            onSave={async (value) => {
                await api.renameGateway(value && value !== fallback ? value : null);
                // The answer is not the list: read it afresh, not the read already on its way from before the change.
                await readHelpers(true);
            }}
            onClose={onClose}
        />
    );
}

/** «Что брать у «…»»: the master switch, then each ability; saved by «Сохранить», a refusal (the model still answers) shown here. */
export function WithoutSheet({ helper, onClose }: { helper: HelperView; onClose: () => void }) {
    const t = tr.helpers;
    const [enabled, setEnabled] = useState(helper.enabled);
    const [without, setWithout] = useState<Ability[]>(helper.without);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    // The relay that carries the panel from outside (docs/plans/self-host-stage3.md, 2.1): its name as the home's
    // outside address, under the sheet's head.
    const [outside, setOutside] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        if (helper.kind === 'cloud' || helper.kind === 'own')
            api.outsideRelay().then(
                ({ relay }) => alive && setOutside(relay && relay.entry === helper.id ? (relay.details.names[0] ?? '') : null),
                () => undefined,
            );
        return () => {
            alive = false;
        };
    }, [helper.id, helper.kind]);
    const declared = new Map(helper.abilities.map((ability) => [ability.id, ability]));
    const save = async (): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            applyHelpers(await api.updateHelper(helper.id, { enabled, without }));
            onClose();
        } catch (e) {
            setError(problemOf(e));
            setBusy(false);
        }
    };
    // The switches wait for «Сохранить» (one change, as before): nothing changed — no bar, the window closes by ✕.
    const dirty = enabled !== helper.enabled || !sameSet(without, helper.without);
    const revert = (): void => {
        setEnabled(helper.enabled);
        setWithout(helper.without);
        setError(null);
    };
    const lastError = helper.state === 'down' && helper.error;
    return (
        <Sheet
            title={t.withoutTitle(helper.name)}
            meta={
                <>
                    <State tone={stateTone(helper)}>{stateWords(helper)}</State>
                    <Chip>{placeTitle(helper.kind)}</Chip>
                    {outside !== null && <Chip>{tr.outside.switchTitle}</Chip>}
                    {helper.version && <Chip>DuoWave {helper.version}</Chip>}
                </>
            }
            onClose={onClose}
            footer={dirty || busy ? <SaveBar dirty={dirty} busy={busy} saveLabel={t.save} onRevert={revert} onSave={() => void save()} /> : undefined}
        >
            <p class="k-sub">{t.withoutAbout}</p>
            {outside && <Row title={<span class="k-mono">{outside}</span>} sub={tr.outside.name} />}
            {lastError && <Note tone="warn">{t.lastError(lastError)}</Note>}
            <div class="k-group">
                <Row title={t.takeFrom} sub={enabled ? undefined : t.takeFromOff} end={<Toggle checked={enabled} label={t.takeFrom} onChange={setEnabled} />} />
            </div>
            <WinSection title={t.abilitiesLabel} group>
                {ABILITIES.map((id) => {
                    const ability = declared.get(id);
                    const Icon = ABILITY_ICONS[id];
                    const details = ability?.details;
                    const about = ability
                        ? [abilityAbout(id), details?.model, details?.voice, details?.languages?.join(', '), !ability.ready && t.notReady].filter(Boolean).join(' · ')
                        : t.notDeclared;
                    return (
                        <Row
                            key={id}
                            icon={
                                <Tile>
                                    <Icon size={16} />
                                </Tile>
                            }
                            title={abilityTitle(id)}
                            sub={about}
                            end={
                                <Toggle
                                    checked={!!ability && !without.includes(id)}
                                    label={abilityTitle(id)}
                                    disabled={!ability || !enabled}
                                    onChange={(on) => setWithout(on ? without.filter((entry) => entry !== id) : [...without, id])}
                                />
                            }
                        />
                    );
                })}
            </WinSection>
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

/** The same abilities, in any order. */
const sameSet = (a: Ability[], b: Ability[]): boolean => a.length === b.length && a.every((id) => b.includes(id));

type Detector = new (options: { formats: string[] }) => { detect: (source: CanvasImageSource) => Promise<Array<{ rawValue: string }>> };

/**
 * A photo → the text of its QR code: the browser's own reader when it has one (fast), else — or when it finds nothing —
 * ours, on a copy at most 1024 px on its long side; a larger photo that gave nothing is tried once more at 2048 px (a
 * QR far off in the frame).
 */
async function readQrPhoto(file: File): Promise<string | null> {
    const url = URL.createObjectURL(file);
    try {
        let source: CanvasImageSource;
        let [width, height] = [0, 0];
        try {
            const bitmap = await createImageBitmap(file);
            [source, width, height] = [bitmap, bitmap.width, bitmap.height];
        } catch {
            const image = new Image();
            image.src = url;
            await image.decode();
            [source, width, height] = [image, image.naturalWidth, image.naturalHeight];
        }
        for (const limit of [1024, 2048]) {
            const scale = Math.min(1, limit / Math.max(width, height));
            const canvas = document.createElement('canvas');
            canvas.width = Math.max(1, Math.round(width * scale));
            canvas.height = Math.max(1, Math.round(height * scale));
            const context = canvas.getContext('2d', { willReadFrequently: true });
            if (!context) return null;
            context.drawImage(source, 0, 0, canvas.width, canvas.height);
            const Native = (window as unknown as { BarcodeDetector?: Detector }).BarcodeDetector;
            if (Native && limit === 1024) {
                try {
                    const found = (await new Native({ formats: ['qr_code'] }).detect(canvas))[0]?.rawValue;
                    if (found) return found;
                } catch {
                    // no QR reader in this browser after all: ours below
                }
            }
            const text = decodeQr(context.getImageData(0, 0, canvas.width, canvas.height));
            if (text !== null || scale === 1 || Math.max(width, height) < 1.5 * limit) return text;
        }
        return null;
    } finally {
        URL.revokeObjectURL(url);
    }
}

/**
 * «Добавить Турбо», two steps: the address and the connection key (typed, pasted whole, or read from a photo of its
 * QR) → «Проверить» asks the gateway what the helper gives, storing nothing → what to take from it, the name →
 * «Добавить». «Подключить заново» (`repair`) starts from the row's address and renews only its link: the row keeps its
 * name, place and «Не брать у него…» (shown, not changed here — the gateway replaces the link alone), and the check
 * before saving names it too (`replace`), so a helper whose certificate or address changed is not refused as one
 * already listed. A helper the list has already, with the very certificate pinned (the check's `matched`, stage 7), is
 * that row connected again the same way: the gateway would renew it in place and keep its name and choices whatever
 * is typed here, so the window says which row it is and saves it as «Подключить заново». «Компьютер дома» is the
 * pair's own plain entry, never paired by a connection key (D27): its new address or API key from the computer goes
 * through the pair's door, which keeps the row as it is and looks at the computer at once; no key typed — the stored
 * one stays. `listed` — the list as shown, for the row `matched` names; `onDone` — the words for the page.
 */
export function AddHelperSheet({
    repair,
    listed,
    onClose,
    onDone,
}: {
    repair?: HelperView;
    listed: HelperView[];
    onClose: () => void;
    onDone: (text: string) => void;
}) {
    const t = tr.helpers;
    const door = repair?.id === 'home-computer' && !repair.link;
    const [url, setUrl] = useState(repair?.url ?? '');
    const [key, setKey] = useState('');
    const [name, setName] = useState('');
    const [found, setFound] = useState<HelperView | null>(null);
    /** The listed row the check found this helper to be (never with `repair`): saved as that row's «Подключить заново». */
    const [matched, setMatched] = useState<string | null>(null);
    const [without, setWithout] = useState<Ability[]>(repair?.without ?? []);
    const [busy, setBusy] = useState<'check' | 'add' | 'scan' | null>(null);
    const [error, setError] = useState<string | null>(null);
    const photo = useRef<HTMLInputElement>(null);
    const address = url.trim().replace(/\/+$/, '');
    /** Only the link is renewed: of the row repaired, or of the one matched. */
    const renewing = !!repair || matched !== null;
    /** That row as listed; a matched one the list does not have yet comes with the read afresh (until then: the helper's own name). */
    const row = repair ?? listed.find((helper) => helper.id === matched);
    /** The choices shown: a renewed row's, as they stay; a new helper's, to make. */
    const kept = row ?? { enabled: true, without };

    /**
     * Text put into a field. Pasted (more than one character at once): the whole connection text fills both fields, a
     * key alone in the address field or an address alone in the key field goes where it belongs. Typed letter by letter,
     * it stays where it is typed: a split halfway would send the next letters into the other field's text.
     */
    const typed = (text: string, field: 'url' | 'key'): void => {
        const pasted = text.length - (field === 'url' ? url : key).length > 1;
        const parsed = pasted ? parseConnection(text) : {};
        if (parsed.url && parsed.key) {
            setUrl(parsed.url);
            setKey(parsed.key);
        } else if (pasted && field === 'url' && !parsed.url && looksLikeKey(text)) {
            setUrl('');
            setKey(text.trim());
        } else if (field === 'key' && parsed.url) {
            setUrl(parsed.url);
            setKey('');
        } else (field === 'url' ? setUrl : setKey)(text);
    };
    const check = async (): Promise<void> => {
        if (!/^https?:\/\/\S+$/i.test(address)) return setError(t.addBadAddress);
        setBusy('check');
        setError(null);
        try {
            const answer = await api.probeHelper(address, key.trim(), repair?.id);
            // Listed already: saved, it is that row connected again, under its own name — none is put in here.
            const listedAs = repair ? null : (answer.matched ?? null);
            if (listedAs && !listed.some((helper) => helper.id === listedAs)) void readHelpers(true);
            setMatched(listedAs);
            setFound(answer.helper);
            if (!repair && !listedAs) setName((given) => (given.trim() ? given : answer.helper.name));
            setWithout(repair?.without ?? []);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    /** «Назад»: the helper's own name that «Проверить» put in goes too — another helper checked next gets its own. */
    const back = (): void => {
        if (name === found?.name) setName('');
        setFound(null);
        setMatched(null);
    };
    const add = async (): Promise<void> => {
        if (!found) return;
        setBusy('add');
        setError(null);
        try {
            const given = name.trim();
            const link = { url: address, key: key.trim() };
            const replace = repair?.id ?? matched;
            const answer = await api.addHelper(replace ? { ...link, replace } : { ...link, name: given || undefined, without });
            applyHelpers(answer);
            // The gateway's word on what it did (a row renewed in place keeps its name), with the name it stored.
            const saved = answer.helpers.find((helper) => helper.id === (answer.matched ?? answer.id));
            const shown = saved?.name ?? row?.name ?? (given || found.name);
            onDone(answer.matched ? t.repaired(shown) : t.addAdded(shown));
            onClose();
        } catch (e) {
            setError(problemOf(e));
            setBusy(null);
        }
    };
    /** «Компьютер дома» through the door: stored either way; a computer that does not take the key says why here. */
    const relink = async (): Promise<void> => {
        if (!repair) return;
        if (!/^https?:\/\/\S+$/i.test(address)) return setError(t.addBadAddress);
        const given = key.trim();
        if (given && !given.startsWith('vgw_')) return setError(t.repairDoorKey);
        setBusy('add');
        setError(null);
        try {
            const answer = await api.linkHomeServer({ url: address, key: given || undefined });
            await readHelpers(true);
            if (answer.state === 'down') {
                setError(answer.error ?? t.stateDownNow);
                setBusy(null);
                return;
            }
            onDone(t.repaired(repair.name));
            onClose();
        } catch (e) {
            setError(problemOf(e));
            setBusy(null);
        }
    };
    const scan = async (file: File): Promise<void> => {
        setBusy('scan');
        setError(null);
        try {
            const parsed = parseConnection((await readQrPhoto(file)) ?? '');
            if (!parsed.url && !parsed.key) setError(t.addScanNone);
            if (parsed.url) setUrl(parsed.url);
            if (parsed.key) setKey(parsed.key);
        } catch {
            setError(t.addScanNone);
        } finally {
            setBusy(null);
        }
    };
    const abilities = found ? known(found) : [];
    const nothing = !abilities.some((ability) => ability.ready);
    return (
        <Sheet
            title={found ? t.addGives(found.name) : repair ? t.menuRepair : t.addTitle}
            meta={
                found ? (
                    <>
                        <Chip>{placeTitle(found.kind)}</Chip>
                        {found.version && <Chip>DuoWave {found.version}</Chip>}
                    </>
                ) : repair ? (
                    <Chip>{repair.name}</Chip>
                ) : undefined
            }
            onClose={onClose}
            footer={
                door ? (
                    <>
                        <span class="k-win-grow" />
                        <Button kind="dark" busy={busy === 'add'} disabled={busy !== null || !address} onClick={() => void relink()}>
                            {t.menuRepair}
                        </Button>
                    </>
                ) : found ? (
                    <>
                        <Button icon={<KBackIcon size={16} />} disabled={busy !== null} onClick={back}>
                            {t.addBack}
                        </Button>
                        <span class="k-win-grow" />
                        <Button kind="dark" busy={busy === 'add'} disabled={busy !== null} onClick={() => void add()}>
                            {renewing ? t.menuRepair : t.addSave}
                        </Button>
                    </>
                ) : (
                    <>
                        <span class="k-win-grow" />
                        <Button kind="dark" busy={busy === 'check'} disabled={busy !== null || !address || !key.trim()} onClick={() => void check()}>
                            {busy === 'check' ? t.addChecking : t.addCheck}
                        </Button>
                    </>
                )
            }
        >
            {found ? (
                <>
                    {/* Before the switches: «Добавить» became «Подключить заново» of a row already there. */}
                    {matched !== null && <Note tone="warn">{t.addListed(row?.name ?? found.name)}</Note>}
                    {abilities.length > 0 && (
                        <div class="k-group">
                            {abilities.map((ability) => {
                                const Icon = ABILITY_ICONS[ability.id];
                                return (
                                    <Row
                                        key={ability.id}
                                        icon={
                                            <Tile>
                                                <Icon size={16} />
                                            </Tile>
                                        }
                                        title={abilityTitle(ability.id)}
                                        sub={ability.ready ? abilityAbout(ability.id) : t.notReady}
                                        end={
                                            <Toggle
                                                checked={kept.enabled && !kept.without.includes(ability.id)}
                                                label={abilityTitle(ability.id)}
                                                disabled={renewing}
                                                onChange={(on) => setWithout(on ? without.filter((entry) => entry !== ability.id) : [...without, ability.id])}
                                            />
                                        }
                                    />
                                );
                            })}
                        </div>
                    )}
                    {nothing && <Note>{t.addGivesNothing}</Note>}
                    {/* A computer gives its own home the apps always (a 0.11 one lists them too): none — another home,
                        given hearing, voice and the model until the computer's owner gives more (owner's decision 15). */}
                    {!found.abilities.some((ability) => ability.id === 'apps') && <p class="k-sub">{t.addOtherHome}</p>}
                    {found.contract === 0 && <Note>{t.addOlder(found.version)}</Note>}
                    {renewing ? (
                        <p class="k-text">{t.repairKeeps(row?.name ?? found.name)}</p>
                    ) : (
                        <Field label={t.nameField}>{(id) => <Input id={id} value={name} onInput={(event) => setName((event.currentTarget as HTMLInputElement).value)} />}</Field>
                    )}
                </>
            ) : (
                <form
                    class="k-page"
                    onSubmit={(event) => {
                        event.preventDefault();
                        if (door) void relink();
                        else if (address && key.trim()) void check();
                    }}
                >
                    <p class="k-sub">{door ? t.repairDoorAbout : t.addAbout}</p>
                    <Field label={t.addAddress}>
                        {(id) => (
                            <Input
                                id={id}
                                type="url"
                                inputMode="url"
                                autocomplete="off"
                                spellcheck={false}
                                value={url}
                                placeholder={door ? 'http://192.0.2.10:7780' : 'https://192.0.2.10:7781'}
                                data-autofocus
                                onInput={(event) => typed((event.currentTarget as HTMLInputElement).value, 'url')}
                            />
                        )}
                    </Field>
                    {/* The QR and the pasted text carry a connection key, which the pair's door does not take. */}
                    <Field label={door ? tr.placement.pcKey : t.addKey} note={door ? undefined : t.addPaste}>
                        {(id) => (
                            <Input
                                id={id}
                                mono
                                value={key}
                                placeholder={door ? repair?.key?.hint : undefined}
                                autocomplete="off"
                                spellcheck={false}
                                autocapitalize="off"
                                autocorrect="off"
                                onInput={(event) => typed((event.currentTarget as HTMLInputElement).value, 'key')}
                            />
                        )}
                    </Field>
                    {!door && (
                        <div>
                            <Button size="sm" busy={busy === 'scan'} disabled={busy !== null} onClick={() => photo.current?.click()}>
                                {busy === 'scan' ? t.addScanBusy : t.addScan}
                            </Button>
                            <input
                                ref={photo}
                                type="file"
                                accept="image/*"
                                capture="environment"
                                hidden
                                onChange={(event) => {
                                    const input = event.currentTarget as HTMLInputElement;
                                    const file = input.files?.[0];
                                    input.value = '';
                                    if (file) void scan(file);
                                }}
                            />
                        </div>
                    )}
                    {!repair && <Field label={t.addName}>{(id) => <Input id={id} value={name} onInput={(event) => setName((event.currentTarget as HTMLInputElement).value)} />}</Field>}
                </form>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}
