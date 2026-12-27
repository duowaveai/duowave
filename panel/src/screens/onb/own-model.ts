// The two ways to a model that no sign-in and no known key gives (docs/plans/onboarding-simple.md): a model on this
// computer or a server of one's own by its address, and a service by its address, its key and the model's name. Both
// are kept only when they answer: one that does not is taken away again.

import { api } from '../../api';
import { tr } from '../../i18n';
import type { BrainConnect } from '../brain-connect';

/** An address of the home network, where there is no https: a number, a name without a dot, `.local` and the like. */
const atHome = (address: string) => /^(\d|localhost|\[)/i.test(address) || !address.split(/[:/]/)[0].includes('.') || /^[^:/]+\.(local|lan|home)([:/]|$)/i.test(address);

/** An address as a person types it («192.168.1.20:11434») made whole: the scheme, and /v1 when no path is given. */
export function wholeAddress(raw: string): string {
    let url = raw.trim().replace(/\/+$/, '');
    if (!/^https?:\/\//i.test(url)) url = `${atHome(url) ? 'http' : 'https'}://${url}`;
    try {
        const parsed = new URL(url);
        if (parsed.pathname === '/' || parsed.pathname === '') return `${parsed.origin}/v1`;
    } catch {
        // Not an address: the gateway says so.
    }
    return url;
}

export function hostOf(url: string): string {
    try {
        return new URL(url).host || url;
    } catch {
        return url;
    }
}

/** Ollama or LM Studio at an address: it answers with its models, and the first of them thinks. A problem's words, or null. */
export async function connectLocalAt(brain: BrainConnect, address: string): Promise<string | null> {
    const base = wholeAddress(address);
    const provider = await api.addProvider({ preset: /:1234(\/|$)/.test(base) ? 'lmstudio' : 'ollama', baseUrl: base });
    const models = await api
        .providerModels(provider.id)
        .then((listed) => listed.models)
        .catch(() => [] as string[]);
    if (!models.length) {
        await api.removeProvider(provider.id).catch(() => undefined);
        return tr.onbSteps.local.silent;
    }
    await api.chooseBrain({ fast: { provider: provider.id, model: models[0] } });
    await brain.load();
    return null;
}

/** A service by its address: the way of OpenAI first, then Anthropic's. A problem's words, or null. */
export async function connectOwnService(brain: BrainConnect, key: string, address: string, model: string): Promise<string | null> {
    const base = wholeAddress(address);
    let problem: string | null = null;
    for (const preset of ['custom-openai', 'custom-anthropic']) {
        if (!brain.view?.presets.some((known) => known.id === preset)) continue;
        const provider = await api.addProvider({ preset, key: key.trim(), baseUrl: base, title: hostOf(base) });
        const checked = await api.checkProvider(provider.id, model.trim() || undefined).catch(() => ({ ok: false as const, problem: undefined, model: undefined }));
        if (checked.ok) {
            await api.chooseBrain({ fast: { provider: provider.id, model: checked.model ?? model.trim() } });
            await brain.load();
            return null;
        }
        problem ??= checked.problem ?? null;
        await api.removeProvider(provider.id).catch(() => undefined);
    }
    return problem ?? tr.brain.notWorking;
}
