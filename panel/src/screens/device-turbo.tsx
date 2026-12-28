// A Turbo's window opened from the hub (docs/plans/one-interface-devices.md, stage D4; docs/plans/settings-simple.md).
// In sight: the state line when it sleeps or is away, «Что берёт на себя» as four switches and «Ещё берёт». In
// «Дополнительно»: «Сам компьютер» (its character's voice model, what stands in when it sleeps, what is plugged into it,
// its version, the connection and the order among the Turbos, «Сделать хабом») and «Опасное». Its own models, voices,
// keep-awake and update are set on that computer (the note for later, section 3, item 2); RAM and storage are not shown
// (item 3). The home's relay and a phone have three rows each: short windows, no fold.

import { useEffect, useState } from 'preact/hooks';

import { api, can } from '../api';
import type { Ability, BrainView, HelperView, HelpersView, HomeDevice, HomeDevices } from '../api';
import { ABILITY_ICONS, abilityTitle, applyHelpers, awayTitle, placeTitle, useHelpers } from '../helpers';
import { formatList, tr } from '../i18n';
import { Lines } from '../kit/areas/set-home';
import { More } from '../kit/more';
import { DangerRow, IconButton, Note, Row, Section, SkeletonRows, State, Tile, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';
import { ask } from '../ui/confirm';
import { backupWords } from './brain';
import { DevDanger, DevSection, DevState, DevStateButton, DevSub, DevWindow, helperOfDevice, roleChip, troubleTitle, useSub } from './device-parts';
import { Plugged } from './device-plugged';
import {
    AddHelperSheet,
    FallSection,
    KUp,
    NameWindow,
    WithoutSheet,
    connectionLines,
    stateTone,
    switchTitle,
    stateWords,
    useHelpersChange,
} from './helpers';
import { KDown } from '../kit/icons';
import { CharacterVoiceRow } from './voice-home';
import { TurboHubRow } from './hub-move';

/** The four switches of the board; the rest of what it can do is behind «Ещё берёт». */
const MAIN: Ability[] = ['hearing', 'voice', 'model', 'works'];

const MAIN_SUB: Partial<Record<Ability, () => string>> = {
    hearing: () => tr.device.takesHearingSub,
    voice: () => tr.device.takesVoiceSub,
    model: () => tr.device.takesModelSub,
    works: () => tr.device.takesWorksSub,
};

type Sub = 'more' | 'models' | 'fall' | 'plugged' | 'version' | 'link' | 'name' | 'repair';

/** The backup model's words («облачная модель …»): what thinks while a Turbo sleeps; null — not read. */
function useBackupWords(): string | null {
    const [choice, setChoice] = useState<BrainView['choice'] | null>(null);
    useEffect(() => {
        let alive = true;
        api.brain().then(
            (view) => alive && setChoice(view.choice),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, []);
    return choice ? backupWords(choice) : null;
}

export function TurboWindow({ device, devices, sub, onClose }: { device: HomeDevice; devices: HomeDevices; sub?: string; onClose: () => void }) {
    const panel = usePanel();
    const t = tr.device;
    const { view, error } = useHelpers();
    const change = useHelpersChange();
    const [open, setOpen] = useSub<Sub>((sub as Sub) ?? null);
    const [waking, setWaking] = useState<'waking' | 'woke' | 'slept' | null>(null);
    const [wakeable, setWakeable] = useState<string[]>([]);
    const backup = useBackupWords();
    const manage = can('connectors.manage');
    const helper = helperOfDevice(device, view);
    useEffect(() => {
        let alive = true;
        api.homePlugged().then(
            (plugged) => alive && setWakeable(plugged.wakeable),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, [device.state]);
    const several = devices.devices.length > 1;
    const close = (): void => onClose();
    if (!view || !helper)
        return (
            <DevWindow device={device} name={device.name} mine={false} chip={several ? roleChip(device) : null} onClose={close}>
                {error ? <Note tone="danger">{error}</Note> : !view ? <SkeletonRows rows={4} icon label={t.reading} /> : <Note>{tr.devices.givesNone}</Note>}
            </DevWindow>
        );
    // The home's relay has a window of its own: none of a Турбо's rows, and the hub never moves to it.
    if (helper.relay) return <RelayWindow device={device} helper={helper} view={view} sub={sub} onClose={close} />;
    // A phone is the home's remote: a window of its own, till it gives the home something of its own (then a Турбо).
    if (device.kind === 'phone' && !device.roles.includes('turbo')) return <PhoneWindow device={device} helper={helper} view={view} sub={sub} onClose={close} />;
    const stored = view.helpers.filter((entry) => !entry.builtin);
    const at = stored.indexOf(helper);
    const settable = manage && !helper.builtin;
    const give = (ability: Ability, on: boolean): void =>
        void change.run(() => api.updateHelper(helper.id, { without: on ? helper.without.filter((entry) => entry !== ability) : [...helper.without, ability] }));
    const move = (by: -1 | 1): void => {
        const to = at + by;
        if (at < 0 || to < 0 || to >= stored.length) return;
        const next = stored.slice();
        [next[at], next[to]] = [next[to], next[at]];
        applyHelpers({ ...view, helpers: [...view.helpers.filter((entry) => entry.builtin), ...next] });
        void change.run(() => api.orderHelpers(next.map((entry) => entry.id)));
    };
    const remove = async (): Promise<void> => {
        const h = tr.helpers;
        if (!(await ask({ title: h.removeTitle(helper.name), text: h.removeText, ok: h.removeOk, danger: true }))) return;
        if (await change.run(() => api.removeHelper(helper.id))) close();
    };
    const wake = async (): Promise<void> => {
        setWaking('waking');
        try {
            setWaking((await api.wakePlace(helper.id)).awake ? 'woke' : 'slept');
        } catch {
            setWaking('slept');
        }
    };
    // The state line: asleep or away — who does its work meanwhile, and «Разбудить» when the hub can wake it.
    const troubled = device.state === 'asleep' || device.state === 'offline';
    const cover = helper.enabled && !helper.without.includes('model') && helper.abilities.some((entry) => entry.id === 'model') && backup ? t.coversCloud : null;
    const state = troubled ? (
        <DevState
            title={troubleTitle(device)}
            text={waking === 'slept' ? t.notWoke : waking === 'woke' ? t.woke : cover ? t.turboCovers(cover) : t.turboCoversNobody}
            action={
                manage &&
                (wakeable.includes(helper.id) ? (
                    <DevStateButton busy={waking === 'waking'} onClick={() => void wake()}>
                        {waking === 'waking' ? t.waking : t.wake}
                    </DevStateButton>
                ) : (
                    <DevStateButton busy={change.busy} onClick={() => void change.run(() => api.checkHelper(helper.id))}>
                        {t.checkNow}
                    </DevStateButton>
                ))
            }
        />
    ) : null;
    const notes = [
        device.kept && tr.devices.keptAbout,
        helper.allowed === false && !device.kept && tr.helpers.blocked(awayTitle(view.away)),
    ].filter((note): note is string => !!note);
    const lines = connectionLines(helper, view);
    // The hub takes nothing from it though it answers: it is this hub itself, or a Turbo listed twice. Said in sight.
    const odd = helper.state === 'self' || helper.state === 'twin';
    const link = (
        <Row
            title={t.link}
            value={helper.state === 'up' ? placeLine(helper.kind, !!helper.link) : <State tone={stateTone(helper)}>{stateWords(helper)}</State>}
            onClick={() => setOpen('link')}
        />
    );
    return (
        <>
            <DevWindow
                device={device}
                name={helper.name}
                mine={false}
                chip={roleChip(device)}
                menu={
                    manage
                        ? [
                              { label: t.rename, act: () => setOpen('name') },
                              { label: t.checkLink, act: () => void change.run(() => api.checkHelper(helper.id)) },
                              // A device that dials in pairs again with a new key from «Подключить снаружи».
                              ...(helper.dial ? [] : [{ label: t.repair, act: () => setOpen('repair') }]),
                          ]
                        : undefined
                }
                state={state}
                onClose={close}
            >
                {notes.map((note) => (
                    <Note key={note} tone="warn">
                        {note}
                    </Note>
                ))}
                {odd && <Section group>{link}</Section>}
                <DevSection title={t.takes}>
                    <TakesRows helper={helper} settable={settable} busy={change.busy} onGive={give} onMore={() => setOpen('more')} />
                </DevSection>
                {change.error && <Note tone="danger">{change.error}</Note>}
                <More id="turbo" inside={t.foldTurbo} open={!!sub}>
                    <DevSection title={t.ownComputer}>
                        {can('station.view') && <Row title={t.models} onClick={() => setOpen('models')} />}
                        {can('connectors.view') && <Row title={t.ifSleeps} value={backup ?? undefined} onClick={() => setOpen('fall')} />}
                        <Row title={t.plugged} onClick={() => setOpen('plugged')} />
                        {helper.version && <Row title={t.version} value={`DuoWave ${helper.version}`} onClick={() => setOpen('version')} />}
                        {!odd && link}
                        <TurboHubRow helper={helper} />
                    </DevSection>
                    {settable && (
                        <DevDanger>
                            <DangerRow disabled={change.busy} onClick={() => void remove()}>
                                {t.removeFromHome}
                            </DangerRow>
                        </DevDanger>
                    )}
                </More>
            </DevWindow>
            {open === 'more' && <WithoutSheet helper={helper} onClose={() => setOpen(null)} />}
            {open === 'models' && (
                <DevSub title={t.modelsTurboTitle} onClose={() => setOpen(null)}>
                    <CharacterVoiceRow section={t.characterVoice} />
                    <Note>{t.modelsTurboNote}</Note>
                </DevSub>
            )}
            {open === 'fall' && (
                <DevSub title={t.ifSleeps} onClose={() => setOpen(null)}>
                    <FallSection view={view} station={panel.health?.placement?.role === 'station'} />
                </DevSub>
            )}
            {open === 'plugged' && (
                <DevSub title={t.plugged} about={tr.devices.pluggedSub} onClose={() => setOpen(null)}>
                    <Plugged place={helper.id} bare />
                </DevSub>
            )}
            {open === 'version' && helper.version && (
                <DevSub title={t.version} onClose={() => setOpen(null)}>
                    <Section group>
                        <Row title={tr.setHome.version} value={`DuoWave ${helper.version}`} />
                    </Section>
                    <Note>{t.versionTurboNote}</Note>
                    {device.older && <Note tone="warn">{t.versionOlder}</Note>}
                </DevSub>
            )}
            {open === 'link' && (
                <DevSub title={t.link} onClose={() => setOpen(null)}>
                    <Section group>
                        <Row
                            title={t.connectionState}
                            sub={lines.length ? <Lines lines={lines} /> : undefined}
                            value={<State tone={stateTone(helper)}>{stateWords(helper)}</State>}
                        />
                        <Row title={t.whereIs} value={placeTitle(helper.kind)} />
                        {manage && at >= 0 && stored.length >= 2 && (
                            <Row
                                title={t.order}
                                sub={t.orderSub}
                                value={t.orderOf(at + 1, stored.length)}
                                end={
                                    <>
                                        <IconButton label={tr.helpers.moveUp(helper.name)} icon={KUp} disabled={change.busy || at === 0} onClick={() => move(-1)} />
                                        <IconButton label={tr.helpers.moveDown(helper.name)} icon={KDown} disabled={change.busy || at === stored.length - 1} onClick={() => move(1)} />
                                    </>
                                }
                            />
                        )}
                    </Section>
                    {change.error && <Note tone="danger">{change.error}</Note>}
                </DevSub>
            )}
            {open === 'name' && (
                <NameWindow
                    title={tr.helpers.nameTitle}
                    name={helper.name}
                    onSave={async (value) => applyHelpers(await api.updateHelper(helper.id, { name: value }))}
                    onClose={() => setOpen(null)}
                />
            )}
            {open === 'repair' && <AddHelperSheet repair={helper} listed={view.helpers} onClose={() => setOpen(null)} onDone={() => undefined} />}
        </>
    );
}

/**
 * The home's relay for «Внешний пульт» (docs/plans/self-host-stage3.md, 2.1): it carries the panel from outside and takes
 * no work. Its window has what it is for, its version and connection, and «Убрать пересылку». None of a Турбо's rows:
 * what it takes, its models, «Если уснёт», what is plugged into it, «Сделать хабом» (owner's hand check 15.12).
 */
function RelayWindow({
    device,
    helper,
    view,
    sub,
    onClose,
}: {
    device: HomeDevice;
    helper: HelperView;
    view: HelpersView;
    sub?: string;
    onClose: () => void;
}) {
    const panel = usePanel();
    const t = tr.device;
    const change = useHelpersChange();
    const [open, setOpen] = useSub<'link' | 'name'>(sub === 'link' || sub === 'name' ? sub : null);
    const manage = can('connectors.manage');
    const lines = connectionLines(helper, view);
    const check = (): void => void change.run(() => api.checkHelper(helper.id));
    const remove = async (): Promise<void> => {
        if (!(await ask({ title: t.relayRemoveTitle(helper.name), text: t.relayRemoveText, ok: t.relayRemoveOk, danger: true }))) return;
        if (await change.run(() => api.removeHelper(helper.id))) onClose();
    };
    const troubled = device.state === 'asleep' || device.state === 'offline';
    const state = troubled ? (
        <DevState
            title={troubleTitle(device)}
            text={t.relayDown}
            action={
                manage && (
                    <DevStateButton busy={change.busy} onClick={check}>
                        {t.checkNow}
                    </DevStateButton>
                )
            }
        />
    ) : null;
    const linkState = <State tone={stateTone(helper)}>{stateWords(helper)}</State>;
    return (
        <>
            <DevWindow
                device={device}
                name={helper.name}
                mine={false}
                chip={roleChip(device)}
                menu={
                    manage
                        ? [
                              { label: t.rename, act: () => setOpen('name') },
                              { label: t.checkLink, act: check },
                          ]
                        : undefined
                }
                state={state}
                onClose={onClose}
            >
                <DevSection title={t.relaySection}>
                    <Row title={t.relayOutside} sub={t.relayOutsideSub} onClick={() => panel.openItem('settings', 'access', 'outside')} />
                    {helper.version && <Row title={t.relayVersion} value={`DuoWave ${helper.version}`} />}
                    <Row title={t.link} value={helper.state === 'up' ? placeLine(helper.kind, !!helper.link) : linkState} onClick={() => setOpen('link')} />
                </DevSection>
                {change.error && <Note tone="danger">{change.error}</Note>}
                {manage && (
                    <DevDanger>
                        <DangerRow disabled={change.busy} onClick={() => void remove()}>
                            {t.relayRemove}
                        </DangerRow>
                    </DevDanger>
                )}
            </DevWindow>
            {open === 'link' && (
                <DevSub title={t.link} onClose={() => setOpen(null)}>
                    <Section group>
                        <Row title={t.connectionState} sub={lines.length ? <Lines lines={lines} /> : undefined} value={linkState} />
                        <Row title={t.whereIs} value={placeTitle(helper.kind)} />
                    </Section>
                    {change.error && <Note tone="danger">{change.error}</Note>}
                </DevSub>
            )}
            {open === 'name' && (
                <NameWindow
                    title={tr.helpers.nameTitle}
                    name={helper.name}
                    onSave={async (value) => applyHelpers(await api.updateHelper(helper.id, { name: value }))}
                    onClose={() => setOpen(null)}
                />
            )}
        </>
    );
}

/**
 * A phone that dialed in (docs/plans/self-host-phone-spec.md): the home's remote in a pocket. It takes no work, so none
 * of a Турбо's rows: what it takes, its models, «Если уснёт», what is plugged into it, «Сделать хабом». Its window has
 * what it is for, its version and connection, and «Отключить телефон».
 */
function PhoneWindow({
    device,
    helper,
    view,
    sub,
    onClose,
}: {
    device: HomeDevice;
    helper: HelperView;
    view: HelpersView;
    sub?: string;
    onClose: () => void;
}) {
    const t = tr.device;
    const change = useHelpersChange();
    const [open, setOpen] = useSub<'link' | 'name'>(sub === 'link' || sub === 'name' ? sub : null);
    const manage = can('connectors.manage');
    const lines = connectionLines(helper, view);
    const remove = async (): Promise<void> => {
        if (!(await ask({ title: t.phoneRemoveTitle(helper.name), text: t.phoneRemoveText, ok: t.phoneRemoveOk, danger: true }))) return;
        if (await change.run(() => api.removeHelper(helper.id))) onClose();
    };
    const troubled = device.state === 'asleep' || device.state === 'offline';
    const state = troubled ? <DevState title={troubleTitle(device)} text={t.phoneDown} /> : null;
    const linkState = <State tone={stateTone(helper)}>{stateWords(helper)}</State>;
    return (
        <>
            <DevWindow
                device={device}
                name={helper.name}
                mine={false}
                chip={roleChip(device)}
                menu={manage ? [{ label: t.rename, act: () => setOpen('name') }] : undefined}
                state={state}
                onClose={onClose}
            >
                <DevSection title={t.phoneSection}>
                    <Row title={t.phoneWhat} sub={t.phoneWhatSub} />
                    {helper.version && <Row title={t.relayVersion} value={`DuoWave ${helper.version}`} />}
                    <Row title={t.link} value={helper.state === 'up' ? t.linkPass : linkState} onClick={() => setOpen('link')} />
                </DevSection>
                {change.error && <Note tone="danger">{change.error}</Note>}
                {manage && (
                    <DevDanger>
                        <DangerRow disabled={change.busy} onClick={() => void remove()}>
                            {t.phoneRemove}
                        </DangerRow>
                    </DevDanger>
                )}
            </DevWindow>
            {open === 'link' && (
                <DevSub title={t.link} onClose={() => setOpen(null)}>
                    <Section group>
                        <Row title={t.connectionState} sub={lines.length ? <Lines lines={lines} /> : undefined} value={linkState} />
                    </Section>
                </DevSub>
            )}
            {open === 'name' && (
                <NameWindow
                    title={tr.helpers.nameTitle}
                    name={helper.name}
                    onSave={async (value) => applyHelpers(await api.updateHelper(helper.id, { name: value }))}
                    onClose={() => setOpen(null)}
                />
            )}
        </>
    );
}

/** «домашняя сеть», «через интернет», «облако»: how the hub reaches a Turbo. */
function placeLine(kind: 'home' | 'own' | 'cloud', linked: boolean): string {
    const t = tr.device;
    if (linked) return t.linkPass;
    return kind === 'home' ? t.linkHome : kind === 'own' ? t.linkOwn : t.linkCloud;
}

/**
 * «Что берёт на себя»: the four switches of the board (on — the hub takes it from this computer; off — the next Turbo
 * or a cloud gives it) and «Ещё берёт» with every other ability. Who may not change them sees «берём» or «не берём».
 * The same rows stand in the window of this computer on itself (device-this.tsx): it is the hub that takes.
 */
export function TakesRows({ helper, settable, busy, onGive, onMore }: { helper: HelperView; settable: boolean; busy: boolean; onGive: (ability: Ability, on: boolean) => void; onMore: () => void }) {
    const t = tr.device;
    const taken = (ability: Ability): boolean => helper.enabled && !helper.without.includes(ability);
    const declared = (ability: Ability) => helper.abilities.find((entry) => entry.id === ability);
    const main = MAIN.filter((ability) => declared(ability));
    const others = helper.abilities.filter((entry) => !MAIN.includes(entry.id) && entry.id in ABILITY_ICONS);
    const othersTaken = others.filter((entry) => entry.ready && taken(entry.id)).map((entry) => abilityTitle(entry.id).toLowerCase());
    return (
        <>
            {main.map((ability) => {
                const Icon = ABILITY_ICONS[ability];
                const entry = declared(ability)!;
                const title = switchTitle(ability);
                return (
                    <Row
                        key={ability}
                        icon={
                            <Tile>
                                <Icon size={16} />
                            </Tile>
                        }
                        title={title}
                        sub={entry.ready ? MAIN_SUB[ability]?.() : t.notReady}
                        value={settable ? undefined : taken(ability) ? tr.setHome.taken : tr.setHome.skipped}
                        end={settable ? <Toggle checked={taken(ability)} label={`${title}: ${helper.name}`} disabled={busy || !helper.enabled} onChange={(on) => onGive(ability, on)} /> : undefined}
                    />
                );
            })}
            {/* The list goes under the title: as a one-line value on the right it squeezed «Ещё берёт» to a letter a line (owner, 07.12). */}
            {settable && <Row title={t.moreTakes} sub={othersTaken.length ? formatList(othersTaken) : t.moreTakesNone} onClick={onMore} />}
        </>
    );
}
