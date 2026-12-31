// What the windows «Кто распознаёт речь», «Голос ДиВи» (speech-window.tsx) and «Живой разговор» (live-talk.tsx) are made
// of: a list with a heading that says who does it, one of several to choose from, a service of the cloud with its mark and
// the window where it is connected.

import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';

import { CloudAsk, CloudServiceView, CloudSpeechView, problemOf } from '../api';
import { BRANDS, type BrandId } from '../brand-icons';
import { tr } from '../i18n';
import { KCheck } from '../kit/icons';
import { Button, Field, Input, Note } from '../kit/parts';
import { useUid } from '../kit/uid';
import { BrandMark } from '../ui/brand';
import { Sheet } from '../ui/sheet';
import { connectService } from './cloud-services';
import { gatewayOf, whereItGoes } from './cloud-speech';
import '../kit/areas/set-voice.css';

/** A list under the one who does it: «Распознаёт Мак в кабинете», at the right what it costs in privacy; `under` stands below. */
export function SpeechGroup({ icon, title, aside, where, under, children }: { icon: ComponentChildren; title: string; aside?: string; where?: ComponentChildren; under?: ComponentChildren; children: ComponentChildren }) {
    const id = useUid();
    return (
        <section class="k-speech-group" role="group" aria-labelledby={id}>
            <div class="k-speech-group-head">
                {icon}
                <h3 id={id}>{title}</h3>
                {aside && <span>{aside}</span>}
            </div>
            {where}
            <div class="k-group">{children}</div>
            {under}
        </section>
    );
}

/**
 * One of several to choose from: the mark, the words, and what else can be done with it (listen, download) on the right.
 * `going`: chosen, and not at work yet; a wheel turns in place of the mark, and `sub` says what goes on.
 */
export function Pick({ checked, going, title, sub, end, disabled, onPick, children }: { checked: boolean; going?: boolean; title: string; sub?: ComponentChildren; end?: ComponentChildren; disabled?: boolean; onPick?: () => void; children?: ComponentChildren }) {
    return (
        <div class={`k-speech-pick${checked ? ' is-on' : ''}`}>
            <div class="k-speech-pick-line">
                <button type="button" role="radio" aria-checked={checked} aria-busy={going || undefined} class="k-speech-pick-main" disabled={disabled || (!onPick && !checked)} onClick={() => !checked && onPick?.()}>
                    <span class={`k-set-voice-mark${going ? ' is-going' : checked ? ' is-on' : ''}`}>{going ? <span class="k-spinner" aria-hidden="true" /> : checked && <KCheck size={12} />}</span>
                    <span class="k-row-main">
                        <span class="k-row-t">{title}</span>
                        {sub && <span class="k-row-s">{sub}</span>}
                    </span>
                </button>
                {end && <span class="k-row-end">{end}</span>}
            </div>
            {children}
        </div>
    );
}

/** «Готово» of a settings window: everything in it works at once, the button only closes it. */
export function Done({ onClose }: { onClose: () => void }) {
    return (
        <>
            <span class="k-win-grow" />
            <Button kind="dark" onClick={onClose}>
                {tr.setPages.done}
            </Button>
        </>
    );
}

/** A service's mark: its own where the panel has one, else its first letter. */
export function ServiceMark({ service, size }: { service: { id: string; title: string }; size: number }) {
    return service.id in BRANDS ? <BrandMark id={service.id as BrandId} size={size} /> : <b>{service.title.slice(0, 1)}</b>;
}

/** «Подключить …»: the key, and what leaves the home, before the button. The service answers the key at once. `own`: for a second computer's own live talk. */
export function ConnectService({ part, service, before, own, onClose, onDone }: { part: CloudAsk; service: CloudServiceView; before: CloudSpeechView; own?: boolean; onClose: () => void; onDone: () => Promise<void> }) {
    const s = tr.setPages.speech;
    const c = tr.cloudSpeech;
    const name = service.title;
    const [key, setKey] = useState('');
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const connect = async () => {
        if (!key.trim() && !service.keySet) return setProblem(s.needKey(name));
        setBusy(true);
        setProblem(null);
        try {
            const refused = await connectService(gatewayOf(own), before, part, service, key);
            if (refused) return setProblem(refused);
            await onDone();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    return (
        <Sheet
            title={s.connectTitle(name)}
            about={part === 'live' ? c.liveConnect(name) : service.voice ? s.connectAbout : s.connectHears(name)}
            icon={<ServiceMark service={service} size={20} />}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="ghost" onClick={onClose}>
                        {tr.setPages.cancel}
                    </Button>
                    <Button kind="dark" busy={busy} disabled={busy} onClick={() => void connect()}>
                        {s.connect}
                    </Button>
                </>
            }
        >
            <form
                class="k-set-voice-form"
                onSubmit={(event) => {
                    event.preventDefault();
                    if (!busy) void connect();
                }}
            >
                <Field
                    label={c.keyOf(name)}
                    note={
                        <>
                            {service.keyShared && `${s.keyForThinking} `}
                            <a class="k-link" href={service.keyPage} target="_blank" rel="noopener noreferrer">
                                {c.whereKey}
                            </a>
                        </>
                    }
                    error={problem}
                >
                    {(id) => <Input id={id} type="password" autocomplete="off" placeholder={c.keyOf(name)} value={key} onInput={(event) => setKey((event.target as HTMLInputElement).value)} />}
                </Field>
            </form>
            <Note tone="warn">{whereItGoes(service, part)}</Note>
        </Sheet>
    );
}

