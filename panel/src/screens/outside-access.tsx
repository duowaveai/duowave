// «Люди и доступ» → «Снаружи» and «Вход с кодами» (docs/plans/self-host-stage3.md, 2.5 and 2.9). «Снаружи», for the
// admins: the relay that carries the panel from outside, the home's outside address with its QR, the line on trust
// before the switch «Внешний пульт», who has codes and the reset of a person's codes. «Вход с кодами», each person's
// own: the setup (the QR and the key, then the first code), the recovery codes shown once, the devices remembered.
// The gateway checks everything: the setup and the switch from home only, the switch only for an admin with codes.

import { useEffect, useState } from 'preact/hooks';

import { FactorView, OutsideAccess, OutsideRelay, RememberedDevice, api, problemOf } from '../api';
import { formatDate, tr } from '../i18n';
import { KPhone } from '../kit/icons';
import { Button, Field, Input, Note, Row, Section, SkeletonRows, Toggle } from '../kit/parts';
import { timeAgo } from '../time';
import { ask } from '../ui/confirm';
import { QrImage } from '../ui/qr-image';
import { Sheet } from '../ui/sheet';
import { OutsideGuide } from './outside-guide';
import '../kit/areas/set-home.css';

/** The relay's state as the panel words it. */
function relayLine(relay: OutsideRelay): string {
    const t = tr.outside;
    return `${t.relay(relay.name)} · ${relay.up ? t.up : t.down}`;
}

/** The panel at the home's outside address: the first name the relay gave, as the home rows of «Пульт на телефоне». */
export function outsideAddress(relay: OutsideRelay | null): string | null {
    const name = relay?.details.names[0];
    return name ? `https://${name}/panel/` : null;
}

/** «Снаружи»: the relay, the address, the switch and who can sign in from outside, and «Настроить внешний пульт» while
 *  something of it is left to do. For admins. `onGuideClosed`: the guide changed the codes too, read them again. */
export function OutsideSection({ onGuideClosed }: { onGuideClosed?: () => void } = {}) {
    const t = tr.outside;
    const [guide, setGuide] = useState(false);
    const [relay, setRelay] = useState<OutsideRelay | null | undefined>(undefined);
    const [access, setAccess] = useState<OutsideAccess | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    const [qr, setQr] = useState(false);

    const load = (): void => {
        api.outsideRelay().then(
            (answer) => setRelay(answer.relay),
            () => setRelay(null),
        );
        api.outsideAccess().then(setAccess, (e) => setProblem(problemOf(e)));
    };
    useEffect(load, []);

    if (!access) {
        return (
            <Section title={t.title}>{problem ? <Note tone="danger">{problem}</Note> : <SkeletonRows rows={2} label={t.title} />}</Section>
        );
    }

    const flip = (on: boolean): void => {
        setBusy(true);
        setProblem(null);
        api.setOutsideAccess(on)
            .then(
                () => load(),
                (e) => setProblem(problemOf(e)),
            )
            .finally(() => setBusy(false));
    };

    const reset = async (id: string, name: string): Promise<void> => {
        if (!(await ask({ title: t.resetTitle(name), text: t.resetText, ok: t.reset, danger: true }))) return;
        setProblem(null);
        api.resetFactor(id).then(load, (e) => setProblem(problemOf(e)));
    };

    const address = outsideAddress(relay ?? null);
    // The line on trust goes before the switch (a warning before the click). Stage 3 has the DuoWave cloud's relay only;
    // one's own server («Мой сервер») gets its own line with it.
    const trust = relay ? t.trustCloud : null;
    return (
        <Section title={t.title}>
            <p class="k-sub">{t.lead}</p>
            {relay === null && <Note>{t.noRelay}</Note>}
            {(relay === null || !access.on) && (
                <div class="k-set-home-actions">
                    <Button kind={relay === null ? 'dark' : undefined} onClick={() => setGuide(true)}>
                        {t.guideOpen}
                    </Button>
                </div>
            )}
            {relay && (
                <div class="k-group">
                    <Row title={relayLine(relay)} sub={relay.keptOut ? t.keptOut : !address ? t.noName : undefined} />
                    {address && (
                        <Row
                            icon={<KPhone size={16} />}
                            title={<span class="k-mono">{address}</span>}
                            sub={t.name}
                            onClick={() => setQr(true)}
                            label={t.nameQr}
                        />
                    )}
                </div>
            )}
            {trust && <Note>{trust}</Note>}
            {!access.on && !access.mine && <Note tone="warn">{t.needsMine}</Note>}
            <div class="k-group">
                <Row
                    title={t.switchTitle}
                    sub={`${access.on ? t.switchOn : t.switchOff} ${t.homeOnly}`}
                    end={
                        <Toggle
                            checked={access.on}
                            label={t.switchTitle}
                            busy={busy}
                            disabled={!access.on && !access.mine}
                            onChange={flip}
                        />
                    }
                />
            </div>
            {problem && <Note tone="danger">{problem}</Note>}
            <p class="k-sub">{t.people}</p>
            <div class="k-group">
                {access.people.map((person) => (
                    <Row
                        key={person.id}
                        title={person.name}
                        sub={person.codes ? t.codesOn : t.codesOff}
                        end={
                            person.codes ? (
                                <Button size="sm" onClick={() => void reset(person.id, person.name)}>
                                    {t.reset}
                                </Button>
                            ) : undefined
                        }
                    />
                ))}
            </div>
            {guide && (
                <OutsideGuide
                    onClose={() => {
                        setGuide(false);
                        if (onGuideClosed) onGuideClosed();
                        else load();
                    }}
                />
            )}
            {qr && address && (
                <Sheet title={t.name} icon={<KPhone size={16} />} onClose={() => setQr(false)}>
                    <p class="k-text">{t.nameQrText}</p>
                    <QrImage text={address} label={t.nameQr} />
                    <p class="k-text k-mono">{address}</p>
                </Sheet>
            )}
        </Section>
    );
}

/** The recovery codes, shown once: the warning before anything is pressed, the codes, «Скопировать» and «Готово». */
export function RecoveryCodes({ codes, onDone }: { codes: string[]; onDone: () => void }) {
    const t = tr.outside;
    const [copied, setCopied] = useState(false);
    const copy = async (): Promise<void> => {
        try {
            await navigator.clipboard.writeText(codes.join('\n'));
            setCopied(true);
        } catch {
            setCopied(false);
        }
    };
    return (
        <div class="k-set-home-block">
            <p class="k-text">{t.recoveryTitle}</p>
            {/* The warning before the click: they are shown this once. */}
            <Note tone="warn">{t.recoveryWarn}</Note>
            <pre class="k-mono k-set-home-recovery">{codes.join('\n')}</pre>
            <div class="k-set-home-actions">
                <Button onClick={() => void copy()}>{copied ? t.copied : t.copy}</Button>
                <Button kind="dark" onClick={onDone}>
                    {t.done}
                </Button>
            </div>
        </div>
    );
}

/** One's codes switched on: «Включить коды», then the QR and the key, then the first code from the app. The recovery
 *  codes the gateway gives back go to `onConfirmed`, for `RecoveryCodes`. */
export function CodesSetup({ onConfirmed }: { onConfirmed: (recovery: string[]) => void }) {
    const t = tr.outside;
    const [begun, setBegun] = useState<{ secret: string; uri: string } | null>(null);
    const [typed, setTyped] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);

    const run = (work: () => Promise<void>): void => {
        setBusy(true);
        setProblem(null);
        work()
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };

    const begin = (): void =>
        run(async () => {
            setBegun(await api.factorBegin());
            setTyped('');
        });

    const confirm = (): void => {
        const digits = typed.replace(/\D/g, '');
        if (digits.length !== 6) return setProblem(t.codeShort);
        run(async () => {
            const answer = await api.factorConfirm(digits);
            setBegun(null);
            onConfirmed(answer.recovery);
        });
    };

    return (
        <>
            {!begun && (
                <div>
                    <Button kind="dark" busy={busy} onClick={begin}>
                        {t.start}
                    </Button>
                </div>
            )}
            {begun && (
                <form
                    class="k-group"
                    onSubmit={(event) => {
                        event.preventDefault();
                        confirm();
                    }}
                >
                    <div class="k-set-home-block">
                        <p class="k-text">{t.scan}</p>
                        <QrImage text={begun.uri} label={t.qrLabel} />
                        <p class="k-sub">
                            {t.secret}: <span class="k-mono">{begun.secret.replace(/(.{4})/g, '$1 ').trim()}</span>
                        </p>
                        <Field label={t.confirmField}>
                            {(id) => (
                                <Input
                                    id={id}
                                    value={typed}
                                    onInput={(event) => setTyped((event.currentTarget as HTMLInputElement).value)}
                                    inputMode="numeric"
                                    autocomplete="one-time-code"
                                    placeholder="123456"
                                    mono
                                />
                            )}
                        </Field>
                        <div class="k-set-home-actions">
                            <Button type="submit" kind="dark" busy={busy}>
                                {t.confirm}
                            </Button>
                            <Button kind="ghost" onClick={() => setBegun(null)}>
                                {t.cancel}
                            </Button>
                        </div>
                    </div>
                </form>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
        </>
    );
}

/** «Вход с кодами»: one's own codes for the sign-in from outside. For everyone signed in. */
export function CodesSection() {
    const t = tr.outside;
    const [factor, setFactor] = useState<FactorView | null>(null);
    const [devices, setDevices] = useState<RememberedDevice[]>([]);
    const [recovery, setRecovery] = useState<string[] | null>(null);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);

    const load = (): void => {
        api.factor().then(setFactor, (e) => setProblem(problemOf(e)));
        api.devices().then(setDevices, () => setDevices([]));
    };
    useEffect(load, []);

    const run = (work: () => Promise<void>): void => {
        setBusy(true);
        setProblem(null);
        work()
            .catch((e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };

    const newRecovery = async (): Promise<void> => {
        if (!(await ask({ title: t.newRecoveryTitle, text: t.newRecoveryText, ok: t.newRecovery }))) return;
        run(async () => {
            setRecovery((await api.factorRecovery()).recovery);
            load();
        });
    };

    const off = async (): Promise<void> => {
        if (!(await ask({ title: t.offTitle, text: t.offText, ok: t.off, danger: true }))) return;
        run(async () => {
            await api.factorOff();
            load();
        });
    };

    const forget = (id: string): void =>
        run(async () => {
            await api.forgetDevice(id);
            load();
        });

    if (!factor) {
        return (
            <Section title={t.codesTitle}>
                {problem ? <Note tone="danger">{problem}</Note> : <SkeletonRows rows={2} label={t.codesTitle} />}
            </Section>
        );
    }

    return (
        <Section title={t.codesTitle}>
            <p class="k-sub">{t.codesAbout}</p>
            {factor.on && (
                <p class="k-text">
                    {factor.since ? t.codesSince(formatDate(factor.since, { dateStyle: 'medium' })) : null}{' '}
                    {t.recoveryLeft(factor.recoveryLeft)}
                </p>
            )}
            {!factor.on && !recovery && (
                <CodesSetup
                    onConfirmed={(codes) => {
                        setRecovery(codes);
                        load();
                    }}
                />
            )}
            {recovery && <RecoveryCodes codes={recovery} onDone={() => setRecovery(null)} />}
            {factor.on && !recovery && (
                <div class="k-set-home-actions">
                    <Button busy={busy} onClick={() => void newRecovery()}>
                        {t.newRecovery}
                    </Button>
                    <Button kind="ghost" busy={busy} onClick={() => void off()}>
                        {t.off}
                    </Button>
                </div>
            )}
            {problem && <Note tone="danger">{problem}</Note>}
            {(factor.on || devices.length > 0) && (
                <>
                    <p class="k-sub">{t.devices}</p>
                    <div class="k-group">
                        {devices.length === 0 ? (
                            <Row title={t.devicesNone} />
                        ) : (
                            devices.map((device) => (
                                <Row
                                    key={device.id}
                                    title={device.name || '·'}
                                    sub={[
                                        device.lastUsedAt ? t.deviceUsed(timeAgo(device.lastUsedAt)) : null,
                                        t.deviceUntil(formatDate(device.expiresAt, { dateStyle: 'medium' })),
                                    ]
                                        .filter(Boolean)
                                        .join(' · ')}
                                    end={
                                        <Button size="sm" kind="ghost" busy={busy} onClick={() => forget(device.id)}>
                                            {t.forget}
                                        </Button>
                                    }
                                />
                            ))
                        )}
                    </div>
                </>
            )}
        </Section>
    );
}
