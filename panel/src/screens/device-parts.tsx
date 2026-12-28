// The parts every device's window is made of (docs/plans/one-interface-devices.md, «The window of a device»; boards
// `DevHub`, `DevTurbo`, `DevSpeaker`, `DevThis`, `DevSub`) and the words of a device the list and the window share.
// From top to bottom: the head (the device's icon, its name, its mark «хаб», «Турбо» or «слышит», its state with a
// dot, «Ещё», the close button), the state line when something is wrong (one sentence, what it means, one dark
// button), the main block, and «Дополнительно» (kit/more.tsx, docs/plans/settings-simple.md) with the rest: rows with a
// value that open a sub-window in the window's place with «Назад», «Опасное» last in it. A sub-window is an ordinary
// window opened from the device's window: ui/sheet.tsx stacks them.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import type { HelperView, HelpersView, HomeDevice, HomeDevices } from '../api';
import { deviceStateWords, deviceTitle } from '../home-devices';
import { dotOf } from '../home-model';
import { tr } from '../i18n';
import { KServer, KSpeakerPill } from '../kit/areas/set-home';
import { KComputer, KDevices, KGlobe, KPhone } from '../kit/icons';
import { Button, Chip, Section, State, StatusDot, Tile, type Tone } from '../kit/parts';
import { since } from '../time';
import { Sheet, type SheetMenuItem } from '../ui/sheet';

import '../kit/areas/devices.css';

// ─── The words of a device ───────────────────────────────────────

/** The device's icon: a speaker, a server, a cloud, a phone, this computer or another one. */
export function DeviceIcon({ device, mine, size }: { device: HomeDevice; mine: boolean; size: number }) {
    if (device.kind === 'station') return <KSpeakerPill size={size} />;
    if (device.kind === 'phone') return <KPhone size={size} />;
    if (device.kind === 'server') return <KServer size={size} />;
    if (device.kind === 'cloud') return <KGlobe size={size} />;
    return mine ? <KDevices size={size} /> : <KComputer size={size} />;
}

/** The name people see: the computer the panel is opened on is «Этот компьютер». */
export function deviceName(device: HomeDevice, mine: boolean): string {
    return mine && device.kind === 'computer' ? tr.setHome.thisComputer : deviceTitle(device);
}

/** «хаб», «Турбо», «телефон», or «слышит» of a speaker; the list shows them only with a second device in the home. */
export function roleChip(device: HomeDevice): string | null {
    const t = tr.setHome;
    if (device.relay) return t.chipRelay;
    if (device.roles.includes('centre')) return t.chipHub;
    if (device.roles.includes('turbo')) return t.chipTurbo;
    if (device.kind === 'phone') return t.chipPhone;
    return device.kind === 'station' ? t.chipHears : null;
}

/** The dot of a device: on the line — green; asleep or away — amber, as the boards draw it; off — grey. */
export function deviceTone(device: HomeDevice): Tone {
    if (device.state === 'asleep' || device.state === 'offline') return 'warn';
    return dotOf(device);
}

/** A Turbo of the list behind its device (`turbo:<id>`). */
export const helperOfDevice = (device: HomeDevice, view: HelpersView | null | undefined): HelperView | undefined =>
    view?.helpers.find((entry) => `turbo:${entry.id}` === device.id);

/** «Мак в кабинете» for the line under the character: its own name, not «Колонка «…»» twice. */
export function shortName(device: HomeDevice): string {
    return device.kind === 'station' ? deviceTitle(device) : device.name;
}

/** The first device of the home that is asleep or away, for the line under the character; never this one. */
export function troubledDevice(view: HomeDevices | undefined, mine: string | undefined): HomeDevice | undefined {
    if (!view || view.devices.length < 2) return undefined;
    return view.devices.find((device) => device.id !== mine && device.enabled !== false && !device.kept && (device.state === 'asleep' || device.state === 'offline'));
}

/** «Спит с 14:20», «Не на связи с 9:05»: the time since the device's state, or just the state. */
export function troubleTitle(device: HomeDevice): string {
    const t = tr.device;
    const at = device.since ?? device.lastSeen;
    // «с 21:05 вчера», as the window's «Связь» says it.
    if (device.state === 'asleep') return at ? t.asleepSince(since(at, true)) : t.asleep;
    return at ? t.offlineSince(since(at, true)) : t.offline;
}

// ─── The window ──────────────────────────────────────────────────

/**
 * The window of a device: its head and body. `chip` — its mark; `stateWords` — the state next to the dot (the device's
 * own words when not given); `state` — the line when something is wrong; `menu` — «Ещё».
 */
export function DevWindow({
    device,
    name,
    about,
    mine,
    chip,
    stateWords,
    tone,
    menu,
    state,
    onClose,
    children,
}: {
    device: HomeDevice;
    name: string;
    /** A line under the name: this computer's own name in «Этот компьютер». */
    about?: string;
    mine: boolean;
    chip?: string | null;
    stateWords?: string;
    tone?: Tone;
    menu?: SheetMenuItem[];
    state?: ComponentChildren;
    onClose: () => void;
    children: ComponentChildren;
}) {
    return (
        <Sheet
            title={name}
            about={about}
            icon={
                <Tile round>
                    <DeviceIcon device={device} mine={mine} size={18} />
                </Tile>
            }
            meta={
                <>
                    {chip && <Chip>{chip}</Chip>}
                    <State tone={tone ?? deviceTone(device)}>{stateWords ?? deviceStateWords(device)}</State>
                </>
            }
            menu={menu?.length ? menu : undefined}
            onClose={onClose}
        >
            {state}
            {children}
        </Sheet>
    );
}

/** The line at the top of a window when something is wrong: one sentence, what it means, one dark button. */
export function DevState({ tone = 'warn', title, text, action, children }: { tone?: Tone; title: string; text?: ComponentChildren; action?: ComponentChildren; children?: ComponentChildren }) {
    return (
        <div class="k-dev-state" role="status">
            <StatusDot tone={tone} />
            <span class="k-dev-state-main">
                <span class="k-dev-state-t">{title}</span>
                {text && <span class="k-dev-state-s">{text}</span>}
                {children}
            </span>
            {action}
        </div>
    );
}

/** The dark button of the state line. */
export function DevStateButton({ busy, onClick, children }: { busy?: boolean; onClick: () => void; children: ComponentChildren }) {
    return (
        <Button kind="dark" busy={busy} onClick={onClick}>
            {children}
        </Button>
    );
}

/** A part of the window: its caption and its rows in one frame. Nothing to show — no part. */
export function DevSection({ title, children }: { title: string; children: ComponentChildren }) {
    const rows = (Array.isArray(children) ? children.flat(4) : [children]).filter((child) => child !== null && child !== undefined && child !== false);
    if (rows.length === 0) return null;
    return (
        <Section title={title} group>
            {children}
        </Section>
    );
}

/** «Опасное»: last in the window, its rows red. */
export function DevDanger({ children }: { children: ComponentChildren }) {
    return <DevSection title={tr.device.danger}>{children}</DevSection>;
}

/** A sub-window of a device's window: it takes the window's place and shows «‹ <device>» (ui/sheet.tsx). */
export function DevSub({ title, about, onClose, footer, wide, children }: { title: string; about?: string; onClose: () => void; footer?: ComponentChildren; wide?: boolean; children: ComponentChildren }) {
    return (
        <Sheet title={title} about={about} onClose={onClose} footer={footer} wide={wide}>
            {children}
        </Sheet>
    );
}

/** Which sub-window is open: one at a time, by its name. */
export function useSub<T extends string>(first?: T | null): [T | null, (next: T | null) => void] {
    const [open, setOpen] = useState<T | null>(first ?? null);
    useEffect(() => {
        if (first) setOpen(first);
    }, [first]);
    return [open, setOpen];
}
