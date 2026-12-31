// Waking a sleeping computer of the home over the home network: from its page and from its card on the scheme.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';

export interface Wake {
    /** The hub knows how to wake it. */
    may: boolean;
    state: 'waking' | 'woke' | 'slept' | null;
    wake: () => Promise<void>;
}

/** `id`: its record among the Турбо; `asleep`: whether to ask the hub at all. */
export function useWake(id: string | undefined, asleep: boolean): Wake {
    const [state, setState] = useState<Wake['state']>(null);
    const [wakeable, setWakeable] = useState<string[]>([]);
    useEffect(() => {
        if (!asleep) return;
        let alive = true;
        api.homePlugged().then(
            (plugged) => alive && setWakeable(plugged.wakeable),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, [asleep]);
    const wake = async (): Promise<void> => {
        if (!id) return;
        setState('waking');
        try {
            setState((await api.wakePlace(id)).awake ? 'woke' : 'slept');
        } catch {
            setState('slept');
        }
    };
    return { may: !!id && wakeable.includes(id), state, wake };
}
