// «Настроить внешний пульт» (docs/plans/self-host-site-connect-prompt.md): the outside panel in one window, step by
// step, all of it at home. Step 1, one's own codes: the panel from outside asks for them. Step 2, «Пересылка DuoWave»:
// «Войти и вернуться» opens the DuoWave site's page for a hub's relay key. With the panel on this computer the browser
// comes back to the hub by itself and the hub pairs with the relay; on another device the site shows the key. Before
// the press the step has that one button; the press opens the site at once and brings the link to it again and the
// field «Ключ с сайта», for when the return did not work (owner's hand check 15.12). Step 3, the switch, with the line
// on trust before it, then the outside address and its QR.
// From «Подключить снаружи» (a phone or a computer calling in) the window has step 2 only: those call through the
// relay with keys of their own, not with codes.

import { useEffect, useState } from 'preact/hooks';

import { ApiError, FactorView, OutsideAccess, OutsideRelay, SignInStart, api, problemOf } from '../api';
import { tr } from '../i18n';
import { KGlobe } from '../kit/icons';
import { Button, Field, Input, Note, SkeletonRows } from '../kit/parts';
import { QrImage } from '../ui/qr-image';
import { Sheet } from '../ui/sheet';
import { Step, Steps } from '../ui/steps';
import { windowKey } from '../window-key';
import { CodesSetup, RecoveryCodes, outsideAddress } from './outside-access';
import '../kit/areas/set-home.css';

/** How often the window asks the hub whether the site's return came. */
const POLL_MS = 2000;

type StepState = 'done' | 'now' | 'next';

/** The window «Внешний пульт». `relayOnly`: step 2 alone, for the devices that call in. */
export function OutsideGuide({ relayOnly = false, onClose }: { relayOnly?: boolean; onClose: () => void }) {
    const t = tr.outside;
    const [factor, setFactor] = useState<FactorView | null>(null);
    const [access, setAccess] = useState<OutsideAccess | null>(null);
    const [relay, setRelay] = useState<OutsideRelay | null | undefined>(undefined);
    const [recovery, setRecovery] = useState<string[] | null>(null);
    const [problem, setProblem] = useState<string | null>(null);

    const load = (): void => {
        if (!relayOnly) {
            api.factor().then(setFactor, (e) => setProblem(problemOf(e)));
            api.outsideAccess().then(setAccess, (e) => setProblem(problemOf(e)));
        }
        api.outsideRelay().then(
            (answer) => setRelay(answer.relay),
            () => setRelay(null),
        );
    };
    useEffect(load, []);

    const ready = relay !== undefined && (relayOnly || (factor !== null && access !== null));
    const codes: StepState = recovery || !factor?.on ? 'now' : 'done';
    const relayState: StepState = relay ? 'done' : relayOnly || codes === 'done' ? 'now' : 'next';
    const open: StepState = access?.on ? 'done' : codes === 'done' && relay ? 'now' : 'next';
    const finished = relayOnly ? relayState === 'done' : open === 'done';

    return (
        <Sheet
            title={t.guideTitle}
            icon={<KGlobe size={16} />}
            onClose={onClose}
            footer={
                <Button kind={finished ? 'dark' : undefined} onClick={onClose}>
                    {finished ? t.done : t.guideLater}
                </Button>
            }
        >
            {!ready ? (
                problem ? (
                    <Note tone="danger">{problem}</Note>
                ) : (
                    <SkeletonRows rows={3} label={t.guideTitle} />
                )
            ) : relayOnly ? (
                <div class="k-outside-guide">
                    <Steps title={t.guideRelayLead}>
                        <RelayStep mark={1} state={relayState} relay={relay ?? null} onConnected={load} />
                    </Steps>
                </div>
            ) : (
                <div class="k-outside-guide">
                    <Steps title={t.guideLead}>
                        <Step
                            mark={1}
                            state={codes}
                            title={t.codesTitle}
                            sub={codes === 'done' ? t.guideCodesDone : t.codesAbout}
                            top={codes === 'now'}
                        >
                            {codes === 'now' &&
                                (recovery ? (
                                    <RecoveryCodes
                                        codes={recovery}
                                        onDone={() => {
                                            setRecovery(null);
                                            load();
                                        }}
                                    />
                                ) : (
                                    <CodesSetup
                                        onConfirmed={(given) => {
                                            setRecovery(given);
                                            load();
                                        }}
                                    />
                                ))}
                        </Step>
                        <RelayStep mark={2} state={relayState} relay={relay ?? null} onConnected={load} />
                        <OpenStep state={open} relay={relay ?? null} onOpened={load} />
                    </Steps>
                </div>
            )}
        </Sheet>
    );
}

/** Step «Пересылка DuoWave»: «Войти и вернуться», then the link to the site again and the field «Ключ с сайта». */
function RelayStep({
    mark,
    state,
    relay,
    onConnected,
}: {
    mark: number;
    state: StepState;
    relay: OutsideRelay | null;
    onConnected: () => void;
}) {
    const t = tr.outside;
    const [started, setStarted] = useState<SignInStart | null>(null);
    // Pressed once: the field stays, also after the sign-in itself ended.
    const [tried, setTried] = useState(false);
    const [opened, setOpened] = useState(false);
    const [starting, setStarting] = useState(false);
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);

    // The site's page is open on this computer: has the hub paired with the relay yet?
    useEffect(() => {
        if (!started || started.mode !== 'here') return;
        let live = true;
        const timer = setInterval(async () => {
            try {
                const status = await api.signInStatus(started.id);
                if (!live) return;
                if (status.state === 'done') {
                    setStarted(null);
                    onConnected();
                } else if (status.state === 'failed') {
                    setStarted(null);
                    setProblem(status.message);
                }
            } catch (e) {
                // The hub no longer knows this sign-in (it is old, or the hub started again); a dropped call asks again.
                if (live && e instanceof ApiError && e.status === 404) {
                    setStarted(null);
                    setProblem(problemOf(e));
                }
            }
        }, POLL_MS);
        return () => {
            live = false;
            clearInterval(timer);
        };
    }, [started?.id]);

    if (state !== 'now') {
        const sub = relay ? t.guideRelayDone(relay.name) : t.guideRelayNext;
        return <Step mark={mark} state={state} title={t.guideRelayTitle} sub={sub} />;
    }

    const go = (): void => {
        setProblem(null);
        setOpened(false);
        setStarting(true);
        // The window opens now, on the press: one opened after the hub's answer is a popup to the browser. The DuoWave
        // app refuses a blank window and opens every other site in the browser itself (desktop main.rs, on_navigation),
        // so there the page is opened by going to it, as the MCP sign-in does.
        const page = window.open('about:blank', '_blank');
        if (page) page.opener = null;
        api.outsideSignIn()
            .then((fresh) => {
                setStarted(fresh);
                setTried(true);
                try {
                    if (page && !page.closed) {
                        page.location.href = fresh.url;
                        setOpened(true);
                    } else if (windowKey()) {
                        window.location.assign(fresh.url);
                        setOpened(true);
                    }
                } catch {
                    // Closed while the hub answered: the link opens the page.
                }
            })
            .catch((e) => {
                page?.close();
                setProblem(problemOf(e));
            })
            .finally(() => setStarting(false));
    };

    const connect = async (): Promise<void> => {
        const text = key.trim();
        if (!text) return;
        setBusy(true);
        setProblem(null);
        try {
            // The address a browser stopped at on its way back (`…?code=…&state=…`) ends the sign-in; a key pairs.
            if (started && /[?&]code=/.test(text)) await api.completeSignIn(started.id, text);
            else await api.outsideKey(text);
            setStarted(null);
            setKey('');
            onConnected();
        } catch (e) {
            setProblem(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Step mark={mark} state="now" title={t.guideRelayTitle} sub={t.guideRelayAbout} top>
            <div class="k-set-home-step-form">
                <div class="k-set-home-actions">
                    <Button kind="dark" busy={starting} onClick={go}>
                        {t.guideRelayGo}
                    </Button>
                </div>
                {started && (
                    <>
                        <p class="k-sub">{started.mode === 'here' ? t.guideRelayHere : t.guideRelayAway}</p>
                        <a class="k-link k-sub" href={started.url} target="_blank" rel="noopener noreferrer">
                            {opened ? t.guideRelayOpenAgain : t.guideRelayOpen}
                        </a>
                    </>
                )}
                {tried && (
                    <form
                        class="k-set-home-step-form"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void connect();
                        }}
                    >
                        <Field label={t.guideKey} note={t.guideKeyHint}>
                            {(id) => (
                                <Input
                                    id={id}
                                    value={key}
                                    onInput={(event) => setKey((event.currentTarget as HTMLInputElement).value)}
                                    autocomplete="off"
                                    spellcheck={false}
                                    placeholder="XXXXX-XXXXX-XXXXX-XXXXX-XXXXXX"
                                    mono
                                />
                            )}
                        </Field>
                        <div class="k-set-home-actions">
                            <Button type="submit" busy={busy} disabled={!key.trim()}>
                                {t.guideKeyConnect}
                            </Button>
                        </div>
                    </form>
                )}
                {problem && <Note tone="danger">{problem}</Note>}
            </div>
        </Step>
    );
}

/** Step «Открыть внешний пульт»: the line on trust before the press, then the outside address and its QR. */
function OpenStep({ state, relay, onOpened }: { state: StepState; relay: OutsideRelay | null; onOpened: () => void }) {
    const t = tr.outside;
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const address = outsideAddress(relay);

    const open = (): void => {
        setBusy(true);
        setProblem(null);
        api.setOutsideAccess(true)
            .then(onOpened, (e) => setProblem(problemOf(e)))
            .finally(() => setBusy(false));
    };

    if (state === 'next') return <Step mark={3} state="next" title={t.guideOpenTitle} sub={t.guideOpenNext} />;
    if (state === 'done') {
        return (
            <Step mark={3} state="done" title={t.guideOpenTitle} sub={address ? t.nameQrText : t.noName} top>
                {address && (
                    <>
                        <QrImage text={address} label={t.nameQr} />
                        <p class="k-text k-mono">{address}</p>
                    </>
                )}
            </Step>
        );
    }
    return (
        <Step mark={3} state="now" title={t.guideOpenTitle} sub={t.guideOpenAbout} top>
            <div class="k-set-home-step-form">
                {/* The warning before the press. */}
                <Note>{t.trustCloud}</Note>
                <div class="k-set-home-actions">
                    <Button kind="dark" busy={busy} onClick={open}>
                        {t.guideOpenGo}
                    </Button>
                </div>
                {problem && <Note tone="danger">{problem}</Note>}
            </div>
        </Step>
    );
}
