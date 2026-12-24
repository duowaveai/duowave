// A word an app gives its own open windows in the answer to what a person said or wrote (`tell`,
// crates/duowave-apps/src/plugins/page.rs): «пауза» said to a speaker reaches the film on the screen at once. The live
// channel brings it by the app's package (`packages.word`), the frame of its window hears it (frame/host.tsx, `useWord`).
// The same answer may ask for the app's page itself (`open`): then it is a place of the panel, `app:<package>/…`.

/** An app's page among the places asked for by voice (`talk.place`), and the place in it; null: another place. */
export function appPlaceOf(asked: string): { app: string; tab?: string; item?: string } | null {
    if (!asked.startsWith('app:')) return null;
    const [app, tab, item] = asked.slice('app:'.length).split('/');
    return app ? { app, tab: tab || undefined, item: item || undefined } : null;
}

const listeners = new Map<string, Set<(word: string) => void>>();

/** What the live channel said: a word goes only to the windows of the app it came from. */
export function noteAppWord(name: string, subject?: string, change?: string): void {
    if (name !== 'packages.word' || !subject || !change) return;
    for (const listener of [...(listeners.get(subject) ?? [])]) listener(change);
}

/** Hears the words of the app `id`; returns the way to stop. */
export function onAppWord(id: string, listener: (word: string) => void): () => void {
    const set = listeners.get(id) ?? new Set<(word: string) => void>();
    set.add(listener);
    listeners.set(id, set);
    return () => {
        set.delete(listener);
        if (set.size === 0) listeners.delete(id);
    };
}
