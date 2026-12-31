// The computer's own player (crates/duowave-brain/src/skills/media/here.rs, desktop/src-tauri/src/player.rs): the
// DuoWave app keeps this page in a hidden window and plays in it the radio, music and tales asked of the computer, or of
// a home without a station. What plays, the pause and the volume are the gateway's; the page follows it and tells what
// happened: started, finished, failed. HLS the <audio> cannot take itself (not WebKit) goes through the gateway (MP3 by
// ffmpeg), and so does a station whose own address did not play: a packed app on a Mac is refused plain http.

import { useEffect, useRef, useState } from 'preact/hooks';

import { HerePlayerView, HerePlayerWord, api } from '../api';
import { useLive } from '../live';

/** How much quieter the music is while the computer listens or speaks. */
const DUCKED = 0.3;

/** A link through the gateway already (gateway/media/stream.rs): its way changes no more. */
const RELAYED = '/media/stream/';

export function HerePlayerPage() {
    const audio = useRef<HTMLAudioElement>(null);
    const [view, setView] = useState<HerePlayerView | null>(null);
    const [version, setVersion] = useState(0);
    // What the <audio> has loaded (the play id and the link), and which play id was told started already.
    const loaded = useRef<string | null>(null);
    const current = useRef<string | null>(null);
    const told = useRef<string | null>(null);
    useLive(true, (name) => {
        if (name === 'player.here' || name === 'hello') setVersion((value) => value + 1);
    });
    useEffect(() => {
        let alive = true;
        api.herePlayer()
            .then((read) => alive && setView(read))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [version]);

    const word = (playId: string, event: HerePlayerWord): Promise<unknown> => api.herePlayerWord(playId, event).catch(() => undefined);
    // The stream goes through the gateway, and the page reads the new link. No such way for it: it failed.
    const relay = (playId: string): void => void api.herePlayerWord(playId, 'relay').catch(() => word(playId, 'failed'));

    // What sounds: a new play loads from its offset, a pause pauses, nothing is silence.
    useEffect(() => {
        const element = audio.current;
        if (!element || !view) return;
        const item = view.item;
        if (!item) {
            current.current = null;
            if (loaded.current !== null) {
                loaded.current = null;
                element.pause();
                element.removeAttribute('src');
                element.load();
            }
            return;
        }
        current.current = item.playId;
        const key = `${item.playId} ${item.url}`;
        if (loaded.current !== key) {
            loaded.current = key;
            const hls = item.format === 'HLS' && !item.url.includes(RELAYED);
            if (hls && element.canPlayType('application/vnd.apple.mpegurl') === '') {
                relay(item.playId);
                return;
            }
            element.src = item.url;
            if (item.offsetMs > 0) {
                const offset = item.offsetMs / 1000;
                element.addEventListener('loadedmetadata', () => (element.currentTime = offset), { once: true });
            }
        }
        if (view.paused) element.pause();
        else
            void element.play().catch((error: unknown) => {
                // A new link breaks the play() before it: no failure. Sound refused without a click is one.
                if (error instanceof DOMException && error.name === 'NotAllowedError') void word(item.playId, 'failed');
            });
    }, [view]);

    // The gateway's volume (0–10), quieter while a talk goes on.
    useEffect(() => {
        const element = audio.current;
        if (!element || !view) return;
        element.volume = view.muted ? 0 : Math.max(0, Math.min(1, (view.volume / 10) * (view.ducked ? DUCKED : 1)));
    }, [view?.volume, view?.muted, view?.ducked]);

    const playing = (): void => {
        const playId = current.current;
        if (playId && told.current !== playId) {
            told.current = playId;
            void word(playId, 'started');
        }
    };
    const ended = (): void => {
        if (current.current) void word(current.current, 'finished');
    };
    const failed = (): void => {
        const [playId, link] = loaded.current?.split(' ') ?? [];
        if (!playId || !link || current.current !== playId) return;
        // What is not ours has the gateway's way left, once: its link is the gateway's own after that.
        if (link.startsWith(`${location.origin}/`)) void word(playId, 'failed');
        else relay(playId);
    };

    return (
        <div>
            <p>{view?.item?.title ?? ''}</p>
            <audio ref={audio} preload="auto" onPlaying={playing} onEnded={ended} onError={failed} />
        </div>
    );
}
