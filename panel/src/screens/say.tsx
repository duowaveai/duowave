// «Сказать текст» (the owner, 20.11; board `SetVoice`): write a text and hear it in the character's voice or Alice's. It
// sounds on the speaker, and without a live speaker on this computer. One window: from «Голос и слух» and from the
// search («Сказать текст»).
// - The speaker: `/station/sessions/latest/say` with `voice`; the gateway says it in the speaker's session with its own
//   voice or Yandex's synthesis, and a voice that is missing answers in words (409) before the speaker speaks.
// - The computer: the home's own voice (`/api/v1/talk/speech`) in the speakers. Alice speaks only through the speaker.

import { useEffect, useState } from 'preact/hooks';

import { ApiError, Health, SessionSnapshot, UnsupportedEntry, api, can, problemOf } from '../api';
import { tr } from '../i18n';
import { KChat } from '../kit/icons';
import { Button, Field, Segments, State, TextArea } from '../kit/parts';
import { Slot } from '../shell/slot';
import { Sheet } from '../ui/sheet';
import { onComputer } from '../voice-input';
import { sayAloud } from '../voice/speak';
import '../kit/areas/set-voice.css';

interface Props {
    health: Health | null;
    debug: { sessions: SessionSnapshot[] | null; unsupported: UnsupportedEntry[]; error: unknown };
    onClose: () => void;
}

type Voice = 'own' | 'alice';

type Outcome = { state: 'idle' } | { state: 'sending' } | { state: 'done'; where: 'station' | 'computer' } | { state: 'error'; message: string };

const VOICE_KEY = 'glass-say-voice';

function rememberedVoice(): Voice {
    try {
        return localStorage.getItem(VOICE_KEY) === 'alice' ? 'alice' : 'own';
    } catch {
        return 'own';
    }
}

/** The speakers' sessions: our own when none were given, once when the window opens. */
function useSessions(given?: SessionSnapshot[] | null): SessionSnapshot[] | null {
    const [own, setOwn] = useState<SessionSnapshot[] | null>(null);
    useEffect(() => {
        if (given !== undefined || !can('station.view')) return;
        let alive = true;
        api.sessions()
            .then((sessions) => alive && setOwn(sessions))
            .catch(() => alive && setOwn([]));
        return () => {
            alive = false;
        };
    }, [given]);
    return given !== undefined ? given : own;
}

/** The window «Сказать»: the text, whose voice, where it sounds, and «Сказать» as its main button. */
export function SaySheet({ health, debug, onClose }: Props) {
    const t = tr.say;
    const sessions = useSessions(debug.sessions);
    const [text, setText] = useState('');
    const [voice, setVoice] = useState<Voice>(rememberedVoice);
    const [outcome, setOutcome] = useState<Outcome>({ state: 'idle' });
    const live = sessions?.find((session) => !session.closedAt && session.canSpeak);
    const where: 'station' | 'computer' = live && can('station.say') ? 'station' : 'computer';
    // Alice speaks only in the speaker's voice: the computer has no synthesis of hers.
    const aliceHere = where === 'station';
    const chosen: Voice = voice === 'alice' && !aliceHere ? 'own' : voice;
    const connected = !!health?.station?.connected;

    const pick = (next: Voice): void => {
        setVoice(next);
        setOutcome({ state: 'idle' });
        try {
            localStorage.setItem(VOICE_KEY, next);
        } catch {
            // no storage: the choice holds for this window only
        }
    };

    const send = async (): Promise<void> => {
        const value = text.trim();
        if (!value || outcome.state === 'sending') return;
        setOutcome({ state: 'sending' });
        if (where === 'computer') {
            const said = await sayAloud(value);
            setOutcome(said ? { state: 'done', where } : { state: 'error', message: t.noOwnVoiceHere });
            return;
        }
        try {
            const { outcome: said } = await api.say(value, chosen);
            if (said === 'failed') {
                setOutcome({ state: 'error', message: t.noAnswer });
                return;
            }
            setOutcome({ state: 'done', where });
        } catch (e) {
            const status = e instanceof ApiError ? e.status : 0;
            setOutcome({
                state: 'error',
                message: status === 404 ? t.noSession : status === 403 || status === 409 ? problemOf(e) : t.failed,
            });
        }
    };

    return (
        <Sheet
            title={t.title}
            icon={<KChat size={20} />}
            meta={!onComputer() && <State tone={connected ? 'ok' : 'off'}>{connected ? t.stationOnline : t.stationOffline}</State>}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" busy={outcome.state === 'sending'} disabled={!text.trim()} onClick={() => void send()}>
                        {outcome.state === 'sending' ? t.saying : t.sendLabel}
                    </Button>
                </>
            }
        >
            <Field label={t.inputLabel} note={where === 'station' ? t.onStation : t.onComputer}>
                {(id) => (
                    <TextArea
                        id={id}
                        value={text}
                        rows={3}
                        maxLength={1000}
                        placeholder={t.placeholder}
                        autoFocus
                        data-autofocus
                        onInput={(event) => {
                            setText((event.target as HTMLTextAreaElement).value);
                            if (outcome.state !== 'sending') setOutcome({ state: 'idle' });
                        }}
                        onKeyDown={(event) => {
                            // Enter says it, Shift+Enter breaks the line.
                            if (event.key === 'Enter' && !event.shiftKey) {
                                event.preventDefault();
                                void send();
                            }
                        }}
                    />
                )}
            </Field>
            {aliceHere && (
                <Segments<Voice>
                    role="group"
                    size="sm"
                    label={t.voiceLabel}
                    value={chosen}
                    onChange={pick}
                    items={[
                        { id: 'own', label: t.voiceOwn },
                        { id: 'alice', label: t.voiceAlice },
                    ]}
                />
            )}
            {outcome.state === 'done' && (
                <p class="k-set-voice-note is-ok" role="status">
                    {outcome.where === 'station' ? t.said : t.saidHere}
                </p>
            )}
            {outcome.state === 'error' && (
                <p class="k-set-voice-note is-error" role="alert">
                    {outcome.message}
                </p>
            )}
            <Slot name="say.extras" props={{ speakable: debug.sessions?.find((session) => !session.closedAt)?.canSpeak === true }} />
        </Sheet>
    );
}
