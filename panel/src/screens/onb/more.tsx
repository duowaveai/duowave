// The cards of the last screen, «Готово. Что подключим?» (docs/plans/onboarding-simple.md): the phone, the speaker, a
// Турбо and DuoWave's own device, each with a picture in the style of «Добавить устройство», one line and one button.
// Everything here is by choice. A button opens a window over the steps with today's content of that action; «Готово»
// or × comes back to the cards, and a card whose thing is connected shows a done mark, read from the hub. Nothing leads
// out to the settings.
//
// The phone, the speaker and a Турбо need the home's password: their windows ask for it first (ui/first-password.tsx),
// and the same window comes back at its next step after the hub's restart.

import type { ComponentChildren } from 'preact';
import { useEffect, useState } from 'preact/hooks';

import { type HomeDevice, type MachineView, api, can } from '../../api';
import { useHomeDevices } from '../../home-devices';
import { tr, useLanguage } from '../../i18n';
import { KindArt } from '../../kit/areas/set-home';
import { KCheck, KExternal, KPhone, KSpeaker } from '../../kit/icons';
import { Button, Chip, State } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { PasswordSheet, useWindowOnly } from '../../ui/first-password';
import { askAtOnce } from '../../ui/permissions';
import { Sheet } from '../../ui/sheet';
import { AddSpeakerWindow, FoundRows } from '../add-speaker';
import { PhoneLine, WIKI_ROOT } from '../connect';
import { DialSheet } from '../dial';
import { NetworkAccess, useNetworkBlocked } from './net-access';
import { notePick, patchRecord, readRecord } from './record';
import type { Branch } from './steps';
import { TurboWindow } from './turbo';
import '../../ui/onb-more.css';

type Win = 'phone' | 'speaker' | 'turbo';
const WINDOWS: readonly string[] = ['phone', 'speaker', 'turbo'] satisfies Win[];

/** The card's window the record keeps open: after the hub's restart the steps come back into it. */
function keptWindow(): Win | null {
    const kept = readRecord()?.window;
    return kept && WINDOWS.includes(kept) ? (kept as Win) : null;
}

// ─── The card ───────────────────────────────────────

/** A card: picture, title, one line, one action at the bottom. All of a row are of one height. */
function MoreCard({ art, title, line, done, mark, children }: { art: ComponentChildren; title: string; line: string; done?: boolean; mark?: string; children: ComponentChildren }) {
    return (
        <article class={`om-card${done ? ' is-done' : ''}`}>
            <div class="om-pic">
                {art}
                {mark && (
                    <span class="om-pic-mark">
                        <Chip>{mark}</Chip>
                    </span>
                )}
                {done && (
                    <span class="om-pic-done" aria-hidden="true">
                        <KCheck size={14} />
                    </span>
                )}
            </div>
            <h2 class="om-card-t">{title}</h2>
            <p class="om-card-s">{line}</p>
            <div class="om-act">{children}</div>
        </article>
    );
}

/** The action of a card that opens a window: its button, or once done the done words and «Открыть». */
function OpenAction({ label, done, doneText, onOpen }: { label: string; done: boolean; doneText: string; onOpen: () => void }) {
    if (!done)
        return (
            <Button size="sm" onClick={onOpen}>
                {label}
            </Button>
        );
    return (
        <>
            <span class="om-act-t">
                <State tone="ok">{doneText}</State>
            </span>
            <Button size="sm" kind="ghost" onClick={onOpen}>
                {tr.onbHub.more.again}
            </Button>
        </>
    );
}

// ─── Windows of the cards ─────────────────────────────

/**
 * The phone: the DuoWave app pairs by a QR (the window of «Добавить устройство» → «Телефон»). Before it, the home
 * password while there is none and, on Windows and Linux, the firewall. One who may not add people sees the panel's address.
 */
function PhoneWindow({ onClose }: { onClose: () => void }) {
    const t = tr.onbHub.more;
    const { windowOnly, reread } = useWindowOnly();
    // A phone comes in to this computer: a firewall (Windows, Linux) and a public network keep it out, macOS' «Local
    // Network» is about what goes out.
    const blocked = useNetworkBlocked(true);
    const [qr, setQr] = useState(false);
    const admin = can('users.manage');
    if (windowOnly === null) return null;
    if (windowOnly) return <PasswordSheet title={t.phoneTitle} icon={<KPhone size={20} />} next={t.phoneNext} onDone={reread} onClose={onClose} />;
    if (admin && (qr || !blocked)) return <DialSheet phone simple onClose={onClose} />;
    return (
        <Sheet
            title={t.phoneTitle}
            about={t.phoneLead}
            icon={<KPhone size={20} />}
            onClose={onClose}
            footer={
                admin ? (
                    <Button kind="dark" onClick={() => setQr(true)}>
                        {t.phoneQr}
                    </Button>
                ) : (
                    <Button kind="dark" onClick={onClose}>
                        {t.done}
                    </Button>
                )
            }
        >
            <NetworkAccess incoming />
            {!admin && <PhoneLine />}
        </Sheet>
    );
}

/**
 * The speaker, as the hub's ear (H5): the speakers found in the home network and the window «Добавить колонку» of
 * «Добавить устройство». The search starts only here; on a Mac it asks for the local network first (33). Root and SSH
 * are needed on the speaker beforehand: the hackalice guide opens in a new tab.
 */
function SpeakerWindow({ mac, onClose }: { mac: boolean; onClose: () => void }) {
    const t = tr.onbHub.more;
    const { windowOnly, reread } = useWindowOnly();
    const { view } = useHomeDevices();
    const blocked = useNetworkBlocked();
    // undefined: closed; null: the search; an address: that speaker's way at once.
    const [adding, setAdding] = useState<string | null | undefined>(undefined);
    useEffect(() => {
        if (windowOnly === false) void askAtOnce('localNetwork');
    }, [windowOnly]);
    if (windowOnly === null) return null;
    if (windowOnly)
        return <PasswordSheet title={t.speakerTitle} icon={<KSpeaker size={20} />} next={t.speakerNext} onDone={reread} onClose={onClose} />;
    const joined = (view?.devices ?? []).some((device) => device.kind === 'station' && !device.roles.includes('centre'));
    const search = (): void => {
        notePick({ what: 'speaker', picked: 'search' });
        setAdding(null);
    };
    return (
        <>
            <Sheet
                title={t.speakerTitle}
                about={t.speakerLead}
                icon={<KSpeaker size={20} />}
                onClose={onClose}
                footer={
                    <>
                        {joined && (
                            <Button kind="dark" onClick={onClose}>
                                {t.done}
                            </Button>
                        )}
                        <Button kind={joined ? 'plain' : 'dark'} onClick={search}>
                            {t.speakerOpen}
                        </Button>
                    </>
                }
            >
                {joined && <State tone="ok">{t.speakerDone}</State>}
                <NetworkAccess />
                {view && (
                    <FoundRows
                        view={view}
                        onAdd={(address) => {
                            notePick({ what: 'speaker', picked: 'found' });
                            setAdding(address);
                        }}
                    />
                )}
                <div class="om-line">
                    <span class="k-sub">{t.speakerRoot}</span>
                    <Button size="sm" kind="ghost" href={WIKI_ROOT} target="_blank" icon={<KExternal size={16} />}>
                        {t.speakerGuide}
                    </Button>
                </div>
                {mac && !blocked && !joined && <p class="k-sub">{t.speakerMac}</p>}
            </Sheet>
            {adding !== undefined && <AddSpeakerWindow first={adding ?? undefined} onClose={() => setAdding(undefined)} />}
        </>
    );
}

// ─── The cards ──────────────────────────────────────

/**
 * A Turbo of its own: a device that helps the centre, not the centre itself. The gateway lists a hub computer as «Центр»
 * and «Турбо» at once, because it does the heavy work itself; that is no Turbo connected (owner 19.12: «Подключён» with no
 * second computer). Nor is a relay.
 */
export const ownTurbo = (device: HomeDevice) => device.roles.includes('turbo') && !device.roles.includes('centre') && !device.relay;

export function MoreCards({ branch, machine }: { branch: Branch; machine: MachineView | null }) {
    const t = tr.onbHub.more;
    const c = tr.onbSteps.done;
    const lang = useLanguage();
    const [win, setWin] = useState<Win | null>(keptWindow);
    // The open window is in the record while the step is: a restart of the hub (the first password) comes back into
    // it; leaving the step forgets it. A page that goes away runs no cleanup, so a restart keeps it.
    useEffect(() => {
        if ((readRecord()?.window ?? null) !== win) patchRecord({ window: win ?? undefined });
    }, [win]);
    useEffect(
        () => () => {
            if (readRecord()?.window) patchRecord({ window: undefined });
        },
        [],
    );
    const { view } = useHomeDevices();
    const { stations } = usePanel();
    const computer = machine?.kind === 'computer' ? machine : null;
    const devices = view?.devices ?? [];
    const open = (which: Win) => () => {
        notePick({ what: which, picked: 'open' });
        setWin(which);
    };
    const close = () => setWin(null);
    const phoneDone = devices.some((device) => device.kind === 'phone');
    const turboDone = devices.some(ownTurbo);
    const joined = devices.find((device) => device.kind === 'station' && !device.roles.includes('centre'));
    const speakerDone = !!joined;
    // The speaker, shown by the language as today (H5): a card in Russian, a quiet line in the others.
    const speakerCard = lang === 'ru';
    const cards = [
        <MoreCard key="phone" art={<KindArt kind="phone" lit={phoneDone} />} title={c.phone} line={c.phoneSub} done={phoneDone}>
            <OpenAction label={c.phoneOpen} done={phoneDone} doneText={c.connected} onOpen={open('phone')} />
        </MoreCard>,
        speakerCard && branch !== 'speaker' && (
            <MoreCard key="speaker" art={<KindArt kind="station" lit={speakerDone} speaker={stations?.find((entry) => entry.device === joined?.device)} />} title={c.speaker} line={c.speakerSub} done={speakerDone}>
                <OpenAction label={c.speakerOpen} done={speakerDone} doneText={c.connected} onOpen={open('speaker')} />
            </MoreCard>
        ),
        <MoreCard key="turbo" art={<KindArt kind="computer" />} title={c.turbo} line={c.turboSub} done={turboDone}>
            <OpenAction label={c.turboOpen} done={turboDone} doneText={c.connected} onOpen={open('turbo')} />
        </MoreCard>,
        // DuoWave's own device, not out yet: what it will be, nothing to press (owner 19.12).
        <MoreCard key="device" art={<KindArt kind="own" />} title={c.device} line={c.deviceSub} mark={c.soon}>
            <span class="k-sub om-soon">{c.deviceLater}</span>
        </MoreCard>,
    ].filter(Boolean);
    return (
        <>
            <div class={`om-cards${cards.length === 3 ? ' is-three' : ''}`}>{cards}</div>
            {branch !== 'speaker' && !speakerCard && (
                <div>
                    <Button size="sm" kind="ghost" onClick={open('speaker')}>
                        {t.speakerOpen}
                    </Button>
                </div>
            )}
            {win === 'phone' && <PhoneWindow onClose={close} />}
            {win === 'speaker' && <SpeakerWindow mac={computer?.os === 'mac'} onClose={close} />}
            {win === 'turbo' && <TurboWindow onClose={close} />}
        </>
    );
}
