// The home's speakers. On a speaker's page in «Устройства» (docs/plans/one-interface.md, stage 8; board `SetDevice`):
// what it does for the home, its own things («Кто отвечает», «Что уходит в Яндекс», its room, the character there, the
// answer's volume, its name and look) and its connection («Обновление колонки», where the hub runs, its memory, the
// way back to Yandex, «Убрать из дома»). Also: the first setup of a new speaker (connect, name, look) and the line
// about it over every place. The former shell's top bar keeps its speaker switch and the window «Колонки» (answer 2 of
// the plan). What a speaker says of itself (model, colour) is the gateway's (gateway/src/stations/looks.rs); a person
// chooses the rest.

import { useEffect, useRef, useState } from 'preact/hooks';

import { useEgressLine } from './egress';
import { LookSource, LookVariant, ModeView, PanelMode, SessionSnapshot, Station, StationLook, StationPresence, api, can, problemOf } from '../api';
import type { HomeDevice } from '../api';
import { available, here, useAvailability, whyNot, type FeatureId } from '../availability';
import { IconCheck, IconEar, IconPlus } from '../icons';
import { locale, tr } from '../i18n';
import { deviceTitle } from '../home-devices';
import { ControlRow, Done, KSpeakerPill } from '../kit/areas/set-home';
import { KCheck, KUser } from '../kit/icons';
import { Banner, Button, Chip, ChipButton, Chips, DangerRow, Field, Input, Note, Row, Section, Segments, Tile, Toggle } from '../kit/parts';
import { Reach, dotClass, isReachable, reachOf } from '../presence';
import { StationDrawing, colorInfo, drawingOf, toneOf } from '../stations';
import { timeAgo } from '../time';
import { usePanel } from '../shell/context';
import { syncStationName } from '../station-name';
import { ask } from '../ui/confirm';
import { Sheet, WinSection, useDialogFocus } from '../ui/sheet';
import { ConnectSheet, RestoreSheet, UninstallSheet } from './connect';
import { modeWord } from './room-card';
import { useFaceName } from '../face/state';
import { useUid } from '../kit/uid';

/** Имя, с которым колонка приходит в первый раз (StationsService.admit). */
const DEFAULT_NAME = 'Колонка';

/** Имя для людей: своё, а пока его нет — модель («Лайт 2»). */
export function displayName(station: Station | null | undefined, drawing: StationDrawing): string {
    return !station || station.name === DEFAULT_NAME ? drawing.title : station.name;
}

/** Выбор вида до сохранения: null — оставить как решит шлюз. */
export interface LookValue {
    model: string | null;
    color: string | null;
    /** Наклейка-котик (только Лайт 2); null — как сохранено. */
    sticker?: boolean | null;
}

/** Вид с выбором поверх — так, как его решит шлюз (looks.rs, look_of): для рисунка до сохранения. */
export function previewLook(look: StationLook, value: LookValue): { variant: LookVariant; color: string; colors: string[] } {
    const variant =
        look.variants.find((entry) => entry.id === value.model) ??
        look.variants.find((entry) => entry.id === look.model) ??
        look.variants[0];
    const colors = look.colorFrom === 'station' ? look.colors : variant.colors;
    const color = look.colorFrom === 'station' ? look.color : value.color && colors.includes(value.color) ? value.color : colors[0];
    return { variant, color, colors };
}

/** Колонке нужна первая настройка: её не подключили, или про неё есть что спросить у человека (часы, цвет). */
export function needsSetup(station: Station): boolean {
    if (station.status === 'pending') return true;
    const look = station.look;
    if (station.status !== 'approved' || !look) return false;
    return (
        (station.model == null && look.variants.length > 1) ||
        (station.color == null && look.colorFrom === 'default' && look.colors.length > 1)
    );
}

/** «Лайт 2 с часами · синяя». */
export function lookName(look: StationLook | null | undefined, drawing: StationDrawing): string {
    if (!look) return drawing.title;
    const variant = look.variants.find((entry) => entry.id === look.model);
    return `${variant?.title ?? look.title} · ${colorInfo(look.color).name}`;
}

const source = (key: LookSource): string => ({ station: tr.stationsScreen.sourceStation, chosen: tr.stationsScreen.sourceChosen, default: tr.stationsScreen.sourceDefault })[key];

/** «модель выбрана вами, цвет по данным колонки» — с родом каждого слова. */
function howOf(model: LookSource, color: LookSource): string {
    if (model === color) return source(model);
    const part = (from: LookSource, chosen: string): string => (from === 'chosen' ? chosen : source(from));
    return tr.stationsScreen.howMixed(part(model, tr.stationsScreen.modelChosen), part(color, tr.stationsScreen.colorChosen));
}

/** Что сказать под выбором: что колонка сообщила сама, что выбрано и что остаётся выбрать. */
function noteOf(look: StationLook, model: LookSource, color: LookSource): string {
    if (model === 'station' && color === 'station') return tr.stationsScreen.noteBothStation;
    if (color === 'station')
        return model === 'chosen'
            ? tr.stationsScreen.noteColorStationChosen
            : tr.stationsScreen.noteColorStation(look.variants[0].label.toLowerCase());
    if (model === 'station') return tr.stationsScreen.noteModelStation;
    if (model === 'chosen' || color === 'chosen') return tr.stationsScreen.noteChosen(look.title);
    return tr.stationsScreen.noteDefault(look.title);
}

/** The record of a speaker of the home, by its device; the hub speaker itself is the one the panel talks to. */
export function stationOf(device: HomeDevice, stations: Station[] | null, current: Station | null, centre: boolean): Station | null {
    return (stations ?? []).find((entry) => entry.device === device.device) ?? (centre ? current : null);
}

// ─── A speaker's page ────────────────────────────────────────────

/**
 * «Сделать хабом» (stage 4): at the hub — a speaker with a copy of the home becomes the hub, the present hub hears for
 * it.
 */
export function MakeHubRow({ device, hubOnStation, onPlace }: { device: HomeDevice; hubOnStation: boolean; onPlace: () => void }) {
    const t = tr.setHome;
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const run = async (): Promise<void> => {
        if (!device.device) return;
        // No copy of the home and, as a rule, no DuoWave on it at all: the move brings both. A copy would never come.
        if (!device.copy) return onPlace();
        if (!(await ask({ title: tr.devices.makeCentreAsk(device.name), text: tr.devices.makeCentreText, ok: tr.devices.makeCentre }))) return;
        setBusy(true);
        setNote(null);
        try {
            await api.makeCentre(device.device);
            setNote({ ok: true, text: tr.devices.makeCentreDone });
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    // Only a computer puts DuoWave on a speaker, so a hub that is on another speaker goes back to it first.
    const about = device.copy ? tr.devices.makeCentreAbout : hubOnStation ? tr.devices.makeCentreBackFirst : tr.devices.makeCentreMove;
    // The speaker is named in its row: «Сделать хабом» says which speaker «эту колонку» is.
    return (
        <Row
            icon={
                <Tile>
                    <KSpeakerPill size={16} />
                </Tile>
            }
            title={deviceTitle(device)}
            sub={note ? <span class={note.ok ? undefined : 'k-set-home-warn'} role={note.ok ? 'status' : 'alert'}>{note.text}</span> : about}
            end={
                <Button size="sm" busy={busy} onClick={() => void run()}>
                    {t.makeHubRow}
                </Button>
            }
        />
    );
}

/**
 * One way to Yandex (docs/plans/panel-rebuild.md, stage 6): the whole speaker is Yandex's again, as before DuoWave.
 * Undone by the mode above; DuoWave stays on the speaker and waits.
 */
export function BackToYandex() {
    const t = tr.places;
    const [busy, setBusy] = useState(false);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const back = async (): Promise<void> => {
        if (!(await ask({ title: t.backAskTitle, text: t.backAskText, ok: t.backAskOk, danger: true }))) return;
        setBusy(true);
        setNote(null);
        try {
            await api.setMode('relay');
            setNote({ ok: true, text: t.backDone });
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    return (
        <>
            <DangerRow disabled={busy} onClick={() => void back()}>
                {busy ? t.backBusy : tr.setHome.backYandexRow}
            </DangerRow>
            {note && <div class="k-set-home-block">{note.ok ? <Done>{note.text}</Done> : <Note tone="danger">{note.text}</Note>}</div>}
        </>
    );
}

const MODES: Array<{ value: PanelMode; feature: FeatureId }> = [
    { value: 'relay', feature: 'mode.relay' },
    { value: 'gateway', feature: 'mode.gateway' },
    { value: 'own', feature: 'mode.own' },
];

/** «с 14:02»: the time of a move today, else with its date. */
function sinceAt(at: string): string {
    const date = new Date(at);
    const time = date.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });
    return date.toDateString() === new Date().toDateString() ? time : `${date.toLocaleDateString(locale())} ${time}`;
}

/**
 * «Кто отвечает» of the hub speaker: its mode «Алиса · Вместе · Ваш ИИ». The switch closes the connection and the
 * speaker reconnects in the new mode. A mode this build has not got answers with the gateway's words; «Ваш ИИ» with
 * Alice's voice asks first; a move the gateway made itself is said with «Остаться»; in «Вместе» — «Слух Яндекса».
 */
export function StationModeRow({ page = false }: { page?: boolean } = {}) {
    const panel = usePanel();
    const health = panel.health;
    const t = tr.home;
    const [mode, setMode] = useState<PanelMode | null>(health?.panelMode ?? null);
    const [note, setNote] = useState('');
    const [voice, setVoice] = useState<'yandex' | 'own'>('own');
    /** A move the gateway made itself (the computer went away): why, and «Остаться». */
    const [auto, setAuto] = useState<ModeView['auto']>(undefined);
    /** «Слух Яндекса» (docs/plans/yandex-ear.md); an older gateway does not send it: no switch. */
    const [yandexEar, setYandexEar] = useState<boolean | undefined>(health?.yandexEar);
    const [earBusy, setEarBusy] = useState(false);
    // What is available where: read again on every change at the gateway — the modes follow it.
    useAvailability();
    const [busy, setBusy] = useState(false);
    const [reconnecting, setReconnecting] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const [warn, setWarn] = useState(false);
    /** A mode this build has not got: its reason instead of the switch. */
    const [unavailable, setUnavailable] = useState<string | null>(null);
    const mayPick = can('station.mode');
    const face = useFaceName(panel.version, tr.onbTry.wake.computer, can('station.view'));
    // For the timer: the fresh flags, not those of its making.
    const quiet = useRef(true);
    quiet.current = !busy && !reconnecting;
    // The speaker's connection before the switch: «back» is «none → there».
    const wasConnected = useRef<boolean | undefined>(undefined);
    useEffect(() => {
        const read = () =>
            api
                .mode()
                .then((current) => {
                    if (!quiet.current) return;
                    setMode(current.mode);
                    setNote(current.note);
                    setVoice(current.voice);
                    setAuto(current.by === 'auto' ? current.auto : undefined);
                    setYandexEar(current.yandexEar);
                })
                .catch(() => {});
        void read();
        // The mode and the voice change from other devices too.
        const id = setInterval(read, 5000);
        return () => clearInterval(id);
    }, []);
    const doSwitch = async (next: PanelMode): Promise<void> => {
        const before = mode;
        setWarn(false);
        setBusy(true);
        setError(null);
        setMode(next);
        try {
            const switched = await api.setMode(next);
            setMode(switched.mode);
            setNote(switched.note);
            setVoice(switched.voice);
            setAuto(undefined);
            wasConnected.current = true;
            setReconnecting(true);
        } catch (e) {
            setMode(before);
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    /** A switch takes a second or two: the segments answer at once, the buttons wait, an error puts it back. */
    const pick = async (next: PanelMode): Promise<void> => {
        if (!mayPick || busy || next === mode) return;
        const feature = MODES.find((option) => option.value === next)?.feature;
        if (feature && !available(feature)) return setUnavailable(whyNot(feature) ?? t.modeUnavailable);
        setUnavailable(null);
        // «Ваш ИИ» without its own voice: a warning first — the answers would go to Yandex.
        if (next === 'own' && voice === 'yandex') return setWarn(true);
        await doSwitch(next);
    };
    /** «Слух Яндекса»: from the next question, without reconnecting the speaker. */
    const switchEar = async (on: boolean): Promise<void> => {
        if (!mayPick || earBusy) return;
        setEarBusy(true);
        setError(null);
        setYandexEar(on);
        try {
            setYandexEar((await api.setYandexEar(on)).yandexEar);
        } catch (e) {
            setYandexEar(!on);
            setError(problemOf(e));
        } finally {
            setEarBusy(false);
        }
    };
    // The speaker reconnects after the break: once back («none → there») the words go.
    useEffect(() => {
        const connected = health?.station?.connected;
        if (!reconnecting) return;
        if (connected === false) wasConnected.current = false;
        if (connected && wasConnected.current === false) setReconnecting(false);
    }, [health, reconnecting]);
    // Not back in 20 seconds: the words go. Its own timer: a fresh /health does not reset it.
    useEffect(() => {
        if (!reconnecting) return;
        const giveUp = setTimeout(() => setReconnecting(false), 20_000);
        return () => clearTimeout(giveUp);
    }, [reconnecting]);
    // Why «Ваш ИИ» is not here, said once: in the line all the time, and pressing it makes that line stand out.
    const noOwn = !available('mode.own') && !auto ? whyNot('mode.own') : undefined;
    const saidInLine = !!unavailable && unavailable === noOwn;
    const line = busy ? t.switching : reconnecting ? t.reconnecting : [note, !mayPick ? t.adminSwitches.trim() : '', !page ? (noOwn ?? '') : ''].filter(Boolean).join(' ');
    const chosen = mode ?? 'gateway';
    const segments = (
        <Segments<PanelMode>
            role="group"
            size={page ? 'sm' : undefined}
            label={t.modeGroup}
            value={chosen}
            items={MODES.map((option) => ({ id: option.value, label: modeWord(option.value), disabled: !mayPick || busy }))}
            onChange={(next) => void pick(next)}
        />
    );
    return (
        <>
            {page ? (
                <Section label={tr.setPages.divi.whoAnswers} group>
                    <div class="k-set-char-who">
                        <div class="k-set-char-who-line">
                            <span class="k-row-t">{tr.setPages.divi.whoAnswers}</span>
                            {segments}
                        </div>
                        <p class="k-row-s" aria-live="polite">
                            {line || { relay: tr.setPages.divi.relaySub, gateway: tr.setPages.divi.gatewaySub(face), own: tr.setPages.divi.ownSub(face) }[chosen]}
                        </p>
                        {noOwn && (
                            <p class={`k-row-s${saidInLine ? ' is-asked' : ''}`} role={saidInLine ? 'status' : undefined}>
                                <b>{modeWord('own')}.</b> {noOwn}
                            </p>
                        )}
                    </div>
                </Section>
            ) : (
                <ControlRow icon={<Tile><KUser size={16} /></Tile>} title={tr.setHome.whoAnswers} sub={line || undefined}>
                    {segments}
                </ControlRow>
            )}
            {!page && mode === 'gateway' && yandexEar !== undefined && (
                <Row icon={<Tile><IconEar size={16} /></Tile>} title={t.yandexEar} sub={t.yandexEarNote} end={<Toggle checked={yandexEar} label={t.yandexEar} disabled={!mayPick || earBusy} onChange={(on) => void switchEar(on)} />} />
            )}
            {(auto && mode === auto.to) || (unavailable && !saidInLine) || warn || error ? (
                <div class="k-set-home-block">
                    {auto && mode === auto.to && (
                        <Note>
                            <p class="k-text">{t.autoNow(modeWord(auto.to), auto.reason, sinceAt(auto.at), modeWord(auto.from))}</p>
                            {mayPick && (
                                <div class="k-set-home-actions">
                                    <Button
                                        size="sm"
                                        onClick={() =>
                                            void api
                                                .keepMode()
                                                .then(() => setAuto(undefined))
                                                .catch((e) => setError(problemOf(e)))
                                        }
                                    >
                                        {t.stayIn(modeWord(auto.to))}
                                    </Button>
                                </div>
                            )}
                        </Note>
                    )}
                    {unavailable && !saidInLine && <Note>{unavailable}</Note>}
                    {warn && (
                        <Note tone="warn">
                            <p class="k-h3">{t.warnTitle}</p>
                            <p class="k-text">{t.warnText}</p>
                            <div class="k-set-home-actions">
                                <Button size="sm" onClick={() => panel.go('settings', 'persona')}>
                                    {t.pickOwnVoice}
                                </Button>
                                <Button size="sm" onClick={() => void doSwitch('own')}>
                                    {t.proceed}
                                </Button>
                                <Button size="sm" kind="ghost" onClick={() => setWarn(false)}>
                                    {t.cancel}
                                </Button>
                            </div>
                        </Note>
                    )}
                    {error && <Note tone="danger">{error}</Note>}
                </div>
            ) : null}
        </>
    );
}

/** «Как выглядит колонка»: the model and the colour are saved at once, as the gateway decides what to take. */
export function LookWindow({ station, onClose }: { station: Station; onClose: () => void }) {
    const panel = usePanel();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const mayManage = can('stations.manage');
    // The record read again after each change: this window shows the panel's own list.
    const fresh = (panel.stations ?? []).find((entry) => entry.device === station.device) ?? station;
    const save = async (change: Partial<LookValue>): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await api.updateStation(fresh.device, change);
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet title={tr.setHome.lookTitle} onClose={onClose}>
            <LookEditor
                station={fresh}
                value={{ model: fresh.model ?? null, color: fresh.color ?? null, sticker: fresh.look?.sticker ?? null }}
                disabled={!mayManage || busy}
                onChange={(change) => void save(change)}
            />
            {!mayManage && <p class="k-sub">{tr.stationsScreen.onlyAdminLook}</p>}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}

// ─── The look of a speaker ───────────────────────────────────────

/**
 * Выбор вида: рисунок, модель (если данные оставили выбор) и цвет. Меняет одно за раз: `onChange` получает только то,
 * что выбрали, — окно вида сохраняет сразу, первая настройка копит до «Готово».
 */
export function LookEditor({ station, value, disabled, onChange }: { station: Station; value: LookValue; disabled: boolean; onChange: (change: Partial<LookValue>) => void }) {
    const t = tr.stationsScreen;
    const look = station.look;
    const drawing = drawingOf(look, station.deviceModel);
    const { Art } = drawing;
    if (!look)
        return (
            <div class="k-set-home-look">
                <div class="k-set-home-look-art">
                    <Art skin={drawing.color} clock={drawing.clock} sticker={drawing.sticker} ring="var(--k-own)" stage="idle" />
                </div>
                <p class="k-sub">{station.deviceModel ? t.noDrawing : t.modelUnknown}</p>
            </div>
        );
    const { variant, color, colors } = previewLook(look, value);
    const sticker = value.sticker ?? look.sticker ?? false;
    const modelFrom: LookSource =
        look.variants.length === 1 ? 'station' : value.model && look.variants.some((entry) => entry.id === value.model) ? 'chosen' : 'default';
    const colorFrom: LookSource = look.colorFrom === 'station' ? 'station' : value.color && colors.includes(value.color) ? 'chosen' : 'default';
    return (
        <>
            <div class="k-set-home-look">
                <div class="k-set-home-look-art">
                    <Art skin={color} clock={variant.clock} sticker={sticker} ring="var(--k-own)" stage="idle" />
                </div>
                <div class="k-set-home-look-side">
                    <span class="k-section-title">{t.model}</span>
                    {look.variants.length > 1 ? (
                        <Segments<string>
                            role="group"
                            label={t.modelLabel}
                            value={variant.id}
                            items={look.variants.map((entry) => ({ id: entry.id, label: entry.label, disabled }))}
                            onChange={(id) => id !== variant.id && onChange({ model: id })}
                        />
                    ) : (
                        <Chip>{variant.label}</Chip>
                    )}
                    <span class="k-row-main">
                        <span class="k-row-t">
                            {variant.title}, {colorInfo(color).name}
                        </span>
                        <span class="k-row-s">{howOf(modelFrom, colorFrom)}</span>
                    </span>
                </div>
            </div>
            <Section title={t.color}>
                <div role="radiogroup" aria-label={t.colorLabel} class="k-set-home-swatches">
                    {colors.map((id, index) => {
                        const info = colorInfo(id);
                        const tone = toneOf(look.family, id);
                        const on = id === color;
                        return (
                            <button
                                key={id}
                                type="button"
                                role="radio"
                                aria-checked={on}
                                aria-label={t.colorLabelOf(info.label, look.colorFrom === 'station', index === 0)}
                                disabled={disabled || colors.length === 1}
                                class="k-set-home-swatch"
                                style={{ background: `linear-gradient(160deg, ${tone.top} 0%, ${tone.body} 75%)` }}
                                onClick={() => !on && onChange({ color: id })}
                            >
                                {on && <KCheck size={16} />}
                            </button>
                        );
                    })}
                </div>
            </Section>
            {look.sticker != null && (
                <div class="k-group">
                    <Row title={t.sticker} sub={t.stickerAbout} end={<Toggle checked={sticker} label={t.stickerLabel} disabled={disabled} onChange={(on) => onChange({ sticker: on })} />} />
                </div>
            )}
            <p class="k-sub">{noteOf(look, modelFrom, colorFrom)}</p>
        </>
    );
}

// ─── The former shell's speaker switch (answer 2: it keeps its look until it is drawn) ──

interface PickerProps {
    /** null — список не прочитать (нет права или шлюз постарше). */
    stations: Station[] | null;
    current: Station | null;
    sessions: SessionSnapshot[] | null;
    /** Присутствие колонок из живого канала: на месте ли колонка, даже без голосового канала. */
    presence?: Record<string, StationPresence>;
    onPick: (device: string) => void;
    onSetup: (device: string) => void;
    onChanged: () => void;
    onClose: () => void;
    /** «Мозг» из мастера подключения: своя модель вместо ответов Яндекса. */
    onOpenBrain?: () => void;
}

/** Окно «Колонки» прежней рамки: какие есть и какая в сети, «Добавить колонку» и вид выбранной. */
export function StationsPicker({ stations, current, sessions, presence, onPick, onSetup, onChanged, onClose, onOpenBrain }: PickerProps) {
    // «Выход в интернет»: через какой сервер идут модели и Алиса (egress.tsx); без подключений — ничего.
    const vpnLine = useEgressLine();
    const panel = useRef<HTMLElement>(null);
    const labelId = useUid();
    const [connecting, setConnecting] = useState(false);
    const [restoring, setRestoring] = useState(false);
    const [removing, setRemoving] = useState(false);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useDialogFocus(panel, onClose);

    const visible = (stations ?? []).filter((station) => station.status !== 'blocked');
    const approved = visible.filter((station) => station.status === 'approved');
    const reach = (device: string): Reach =>
        reachOf(presence?.[device], sessions ? sessions.some((session) => session.deviceTag === device && !session.closedAt) : undefined);
    const mayManage = can('stations.manage');

    /** Вид меняется сразу, как в макете: шлюз решает, что из выбора принять. */
    const save = async (change: Partial<LookValue>): Promise<void> => {
        if (!current) return;
        setBusy(true);
        setError(null);
        try {
            await api.updateStation(current.device, change);
            onChanged();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    // Мастер подключения и откат — свои окна вместо списка: одно окно за раз.
    if (connecting)
        return (
            <ConnectSheet
                onClose={() => {
                    setConnecting(false);
                    onChanged();
                }}
                onConnected={(device) => {
                    onChanged();
                    onSetup(device);
                }}
                onOpenBrain={onOpenBrain}
            />
        );
    if (restoring && current?.lastAddress)
        return <RestoreSheet address={current.lastAddress} name={displayName(current, drawingOf(current.look, current.deviceModel))} onClose={() => setRestoring(false)} />;
    if (removing && current?.lastAddress)
        return <UninstallSheet address={current.lastAddress} name={displayName(current, drawingOf(current.look, current.deviceModel))} onClose={() => setRemoving(false)} />;

    return (
        <div class="picker-layer">
            <button class="picker-scrim" aria-label={tr.stationsScreen.close} tabIndex={-1} onClick={onClose} />
            <section ref={panel} role="dialog" aria-modal="true" aria-labelledby={labelId} class="picker menu">
                <div class="picker-head">
                    <h2 id={labelId} class="t-title m-0">
                        {tr.stationsScreen.title}
                    </h2>
                    {stations && (
                        <span class="t-meta">{tr.stationsScreen.online(approved.filter((station) => isReachable(reach(station.device))).length, approved.length)}</span>
                    )}
                </div>
                {stations === null ? (
                    <p class="t-meta m-0">{tr.stationsScreen.listForAdmins}</p>
                ) : (
                    <div class="flex flex-col">
                        <div role="radiogroup" aria-labelledby={labelId} class="flex flex-col">
                            {visible.map((station) => {
                                const drawing = drawingOf(station.look, station.deviceModel);
                                const pending = station.status === 'pending';
                                const on = station.device === current?.device;
                                const { Glyph } = drawing;
                                return (
                                    <button
                                        key={station.device}
                                        role="radio"
                                        aria-checked={on}
                                        class="picker-row"
                                        onClick={() => (pending ? onSetup(station.device) : onPick(station.device))}
                                    >
                                        <span class="picker-glyph" aria-hidden="true">
                                            <Glyph color={drawing.color} size={26} />
                                        </span>
                                        <span class="dash-option-text">
                                            <b>{displayName(station, drawing)}</b>
                                            <span class="t-caption">
                                                {pending ? (mayManage ? tr.stationsScreen.pendingManage : tr.stationsScreen.pendingAdmin) : lookName(station.look, drawing)}
                                            </span>
                                        </span>
                                        <span aria-hidden="true" class={pending ? 'status-dot dot-unknown' : dotClass(reach(station.device))} />
                                        <span class={`dash-radio${on ? ' on' : ''}`} aria-hidden="true">
                                            {on && <IconCheck />}
                                        </span>
                                    </button>
                                );
                            })}
                            {!visible.length && <p class="t-meta m-0 py-8 px-2">{tr.stationsScreen.noStations}</p>}
                        </div>
                        {mayManage && !here('stations.connect') && (
                            <p class="t-caption m-0 py-8 px-2">
                                {tr.stationsScreen.onStationBefore}
                                <code>duowave station point local --reboot</code>
                            </p>
                        )}
                        {mayManage && here('stations.connect') && (
                            <button class="picker-row picker-add" onClick={() => setConnecting(true)}>
                                <span class="picker-add-icon" aria-hidden="true">
                                    <IconPlus />
                                </span>
                                <span class="dash-option-text">
                                    <b class="c-accent-text">{tr.stationsScreen.addTitle}</b>
                                    <span class="t-caption">{tr.stationsScreen.addAbout}</span>
                                </span>
                            </button>
                        )}
                    </div>
                )}
                {current && (
                    <>
                        <div class="divider" />
                        <LookEditor
                            station={current}
                            value={{ model: current.model ?? null, color: current.color ?? null, sticker: current.look?.sticker ?? null }}
                            disabled={!mayManage || busy}
                            onChange={(change) => void save(change)}
                        />
                        {!mayManage && <p class="t-caption m-0">{tr.stationsScreen.onlyAdminLook}</p>}
                        {vpnLine && <p class="t-caption m-0">{vpnLine}</p>}
                        {current.firmware && (
                            <p class="t-caption m-0">
                                {tr.stationsScreen.firmware(current.firmware)}
                                {current.firmwareTried === true && tr.stationsScreen.firmwareTried}
                                {current.firmwareTried === false && tr.stationsScreen.firmwareUntried}
                            </p>
                        )}
                        {mayManage && here('stations.connect') && current.status === 'approved' && current.lastAddress && (
                            <button class="pill pill-off dash-wide" onClick={() => setRestoring(true)}>
                                {tr.stationsScreen.restoreYandex}
                            </button>
                        )}
                        {mayManage && here('stations.connect') && current.lastAddress && (
                            <button class="danger-link" onClick={() => setRemoving(true)}>
                                {tr.stationsScreen.removeDuowave}
                            </button>
                        )}
                    </>
                )}
                {error && (
                    <p role="alert" class="t-meta m-0 c-dot-offline">
                        {error}
                    </p>
                )}
                <button class="dash-done" onClick={onClose}>
                    {tr.stationsScreen.done}
                </button>
            </section>
        </div>
    );
}

// ─── The first setup of a speaker ────────────────────────────────

/**
 * Первая настройка колонки: подключить (если ждёт одобрения), назвать и сказать, какая она, — только то, чего шлюз не
 * видит по её данным. `start` — с какого шага (имя из страницы колонки).
 */
export function SetupSheet({
    station,
    start,
    onClose,
    onChanged,
    onLater,
}: {
    station: Station;
    start?: 'name';
    onClose: () => void;
    onChanged: () => void;
    onLater: () => void;
}) {
    const health = usePanel().health;
    const t = tr.stationsScreen;
    const [step, setStep] = useState<'approve' | 'name' | 'look'>(station.status === 'pending' && !start ? 'approve' : 'name');
    const [name, setName] = useState(station.name === DEFAULT_NAME ? '' : station.name);
    const [value, setValue] = useState<LookValue>({ model: station.model ?? null, color: station.color ?? null, sticker: station.look?.sticker ?? null });
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const mayManage = can('stations.manage');
    const drawing = drawingOf(station.look, station.deviceModel);
    const look = station.look;
    const askLook = !!look && (look.variants.length > 1 || (look.colorFrom !== 'station' && look.colors.length > 1) || look.sticker != null);
    const { Art } = drawing;

    const run = async (work: () => Promise<void>): Promise<void> => {
        setBusy(true);
        setError(null);
        try {
            await work();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };
    const approve = () =>
        run(async () => {
            await api.updateStation(station.device, { status: 'approved' });
            onChanged();
            setStep('name');
        });
    const block = () =>
        run(async () => {
            await api.updateStation(station.device, { status: 'blocked' });
            onChanged();
            onClose();
        });
    /** Имя и вид — одним изменением: то, что человек подтвердил «Готово», становится его выбором. */
    const finish = () =>
        run(async () => {
            const change: { name?: string; model?: string | null; color?: string | null; sticker?: boolean | null } = {};
            if (name.trim()) change.name = name.trim();
            if (look && askLook) {
                const preview = previewLook(look, value);
                if (look.variants.length > 1) change.model = preview.variant.id;
                if (look.colorFrom !== 'station' && preview.colors.length > 1) change.color = preview.color;
                if (look.sticker != null && value.sticker != null && value.sticker !== look.sticker) change.sticker = value.sticker;
            }
            if (Object.keys(change).length) await api.updateStation(station.device, change);
            // Одно имя колонки (владелец 16.11): то же имя — во вторую запись, у компьютера или у колонки.
            if (change.name) await syncStationName(station.device, change.name, health);
            onChanged();
            onClose();
        });

    const problem = error && <Note tone="danger">{error}</Note>;

    if (step === 'approve')
        return (
            <Sheet
                title={t.newStation}
                meta={
                    <>
                        <Chip>{lookName(look, drawing)}</Chip>
                        {station.lastAddress && <Chip>{station.lastAddress}</Chip>}
                    </>
                }
                onClose={onClose}
                footer={
                    mayManage ? (
                        <>
                            <Button disabled={busy} onClick={() => void block()}>
                                {t.dontConnect}
                            </Button>
                            <span class="k-win-grow" />
                            <Button kind="dark" busy={busy} onClick={() => void approve()}>
                                {busy ? t.connecting : t.connect}
                            </Button>
                        </>
                    ) : undefined
                }
            >
                <div class="k-set-home-look">
                    <div class="k-set-home-look-art">
                        <Art skin={drawing.color} clock={drawing.clock} sticker={drawing.sticker} ring="var(--k-off)" stage="idle" offline />
                    </div>
                    <p class="k-text">
                        {t.asksBefore}
                        {station.firstSeen ? t.firstSeen(timeAgo(station.firstSeen)) : ''}
                        {t.asksAfter}
                    </p>
                </div>
                {!mayManage && <p class="k-sub">{t.onlyAdminConnect}</p>}
                {problem}
            </Sheet>
        );

    if (step === 'name')
        return (
            <Sheet
                title={t.nameTitle}
                about={t.nameAbout}
                onClose={onClose}
                footer={
                    <>
                        <Button disabled={busy} onClick={onLater}>
                            {t.later}
                        </Button>
                        <span class="k-win-grow" />
                        <Button kind="dark" busy={busy && !askLook} disabled={busy} onClick={() => (askLook ? setStep('look') : void finish())}>
                            {askLook ? t.next : busy ? t.saving : t.done}
                        </Button>
                    </>
                }
            >
                <Field label={t.nameLabel}>
                    {(id) => (
                        <Input
                            id={id}
                            value={name}
                            maxLength={40}
                            placeholder={t.namePlaceholder}
                            data-autofocus
                            onInput={(event) => setName((event.currentTarget as HTMLInputElement).value)}
                            onKeyDown={(event) => {
                                if (event.key === 'Enter') askLook ? setStep('look') : void finish();
                            }}
                        />
                    )}
                </Field>
                <WinSection title={t.readyNames}>
                    <Chips label={t.readyNames}>
                        {t.places.map((place) => (
                            <ChipButton key={place} selected={name === place} onClick={() => setName(place)}>
                                {place}
                            </ChipButton>
                        ))}
                    </Chips>
                </WinSection>
                {problem}
            </Sheet>
        );

    return (
        <Sheet
            title={t.lookTitle}
            about={t.lookAbout}
            onClose={onClose}
            footer={
                <>
                    <Button disabled={busy} onClick={() => setStep('name')}>
                        {t.back}
                    </Button>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={busy} onClick={() => void finish()}>
                        {busy ? t.saving : t.done}
                    </Button>
                </>
            }
        >
            <LookEditor station={station} value={value} disabled={busy} onChange={(change) => setValue({ ...value, ...change })} />
            {problem}
        </Sheet>
    );
}

/** The line over every place: a new speaker waits to be let in, or there is something to ask about it; «Позже» — in the setup. */
export function SetupBanner({ station, onOpen }: { station: Station; onOpen: () => void }) {
    const t = tr.stationsScreen;
    const drawing = drawingOf(station.look, station.deviceModel);
    const pending = station.status === 'pending';
    const mayManage = can('stations.manage');
    const { Small } = drawing;
    const unknown = station.look && station.look.colorFrom === 'default' ? t.unknownBoth : t.unknownClock;
    return (
        <Banner
            label={pending ? t.newStation : t.setupLabel}
            icon={<Small color={drawing.color} />}
            title={pending ? t.newStation : t.whichYours(drawing.title)}
            text={pending ? (mayManage ? `${t.asksConnect}${station.lastAddress ? ` · ${station.lastAddress}` : ''}` : t.waitingAdmin) : t.gatewayCantSee(unknown)}
            actions={
                mayManage ? (
                    <Button kind="dark" size="sm" onClick={onOpen}>
                        {pending ? t.look : t.setUp}
                    </Button>
                ) : undefined
            }
        />
    );
}
