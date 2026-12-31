// The parts every device's page is made of (docs/plans/hub-and-devices.md, «The list and the pages»; boards `AMac`, `ASpk`,
// `PhMac`) and the words of a device the list, «Дом» and its page share. From top to bottom: the name with its marks and its
// state, one line about what the device does, the state line when something is wrong (one sentence, what it means, one
// dark button), the blocks, and «Дополнительно» (kit/more.tsx) with the rest. What takes more than a row opens a window.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import type { HelperView, HelpersView, HomeDevice, HomeDevices } from '../api';
import { deviceStateWords, deviceTitle, deviceWord } from '../home-devices';
import { dotOf } from '../home-model';
import { tr } from '../i18n';
import { KServer, KSpeakerPill } from '../kit/areas/set-home';
import { KComputer, KDevices, KGlobe, KPhone, type KIcon } from '../kit/icons';
import { Button, Chip, PageHead, Section, State, StatusDot, type Tone } from '../kit/parts';
import type { PanelState } from '../shell/context';
import { since } from '../time';
import { MoreMenu, Sheet, type SheetMenuItem } from '../ui/sheet';

import '../kit/areas/devices.css';

// ─── The words of a device ───────────────────────────────────────

/** The device's icon: a speaker, a server, a cloud, a phone, this computer or another one. */
export function deviceIcon(device: HomeDevice, mine: boolean): KIcon {
    if (device.kind === 'station') return KSpeakerPill;
    if (device.kind === 'phone') return KPhone;
    if (device.kind === 'server') return KServer;
    if (device.kind === 'cloud') return KGlobe;
    return mine ? KDevices : KComputer;
}

export function DeviceIcon({ device, mine, size }: { device: HomeDevice; mine: boolean; size: number }) {
    const Icon = deviceIcon(device, mine);
    return <Icon size={size} />;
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

// ─── The page ────────────────────────────────────────────────────

/** Opens the page of a device from any place of the panel; `view` names the window of the page to open with it. */
export function openDevice(panel: Pick<PanelState, 'openItem'>, id: string, view?: string): void {
    panel.openItem('settings', 'devices', id, view ? { view } : {});
}

/** What a device is, as chips: this one, the hub, a Турбо, one that hears. For a home with more than one device. */
export function DeviceChips({ device, mine }: { device: HomeDevice; mine: boolean }) {
    const hub = device.roles.includes('centre');
    // A speaker that is the hub hears too; the word «телефон» says nothing new beside «этот телефон».
    const chip = hub ? (device.kind === 'station' ? tr.setHome.chipHears : null) : mine && device.kind === 'phone' ? null : roleChip(device);
    return (
        <>
            {mine && <Chip tone="here">{tr.device.page.here[deviceWord(device, true)]}</Chip>}
            {hub && <Chip tone="ok">{tr.setHome.chipHub}</Chip>}
            {chip && <Chip>{chip}</Chip>}
        </>
    );
}

/**
 * What a device is and how it is doing, beside its name on its page: its chips and its state with a dot. A home with one
 * device has only the state (docs/plans/hub-and-devices.md, rule 6).
 */
export function DeviceMarks({ device, mine, several, words, tone }: { device: HomeDevice; mine: boolean; several: boolean; words?: string; tone?: Tone }) {
    return (
        <span class="k-dev-marks">
            {several && <DeviceChips device={device} mine={mine} />}
            <State tone={tone ?? deviceTone(device)}>{words ?? deviceStateWords(device)}</State>
        </span>
    );
}

/**
 * The page of a device (boards `AMac`, `ASpk`, `PhMac`): its name with its marks, one line about what it does, what is wrong
 * with it, then its blocks. `menu` — «Ещё» beside the name.
 */
export function DevPage({
    title,
    marks,
    lead,
    menu,
    state,
    children,
}: {
    title: string;
    marks?: ComponentChildren;
    lead?: ComponentChildren;
    menu?: SheetMenuItem[];
    state?: ComponentChildren;
    children: ComponentChildren;
}) {
    return (
        <div class="k-page">
            <PageHead title={title} where={marks} lead={lead} end={menu?.length ? <MoreMenu title={title} items={menu} /> : undefined} />
            {state}
            {children}
        </div>
    );
}

/** The line at the top of a page when something is wrong: one sentence, what it means, one dark button. */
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

/** A part of the page: its caption and its rows in one frame. Nothing to show — no part. */
export function DevSection({ title, children }: { title: string; children: ComponentChildren }) {
    const rows = (Array.isArray(children) ? children.flat(4) : [children]).filter((child) => child !== null && child !== undefined && child !== false);
    if (rows.length === 0) return null;
    return (
        <Section title={title} group>
            {children}
        </Section>
    );
}

/** «Опасное»: last on the page, its rows red. */
export function DevDanger({ children }: { children: ComponentChildren }) {
    return <DevSection title={tr.device.danger}>{children}</DevSection>;
}

/** A window opened from a row of a device's page. */
export function DevSub({ title, about, onClose, footer, wide, children }: { title: string; about?: string; onClose: () => void; footer?: ComponentChildren; wide?: boolean; children: ComponentChildren }) {
    return (
        <Sheet title={title} about={about} onClose={onClose} footer={footer} wide={wide}>
            {children}
        </Sheet>
    );
}

/** Which window of the page is open: one at a time, by its name. */
export function useSub<T extends string>(first?: T | null): [T | null, (next: T | null) => void] {
    const [open, setOpen] = useState<T | null>(first ?? null);
    useEffect(() => {
        if (first) setOpen(first);
    }, [first]);
    return [open, setOpen];
}
