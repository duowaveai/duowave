// Whose card a model's provider is on among the ways to connect a mind (brain-connect.ts), and whether the panel looks
// for a model on this computer. Apart from the hook, without a DOM: scripts/panel-check.ts checks it.

import type { BrainView, ProviderView } from '../api';

export type Path = 'duowave' | 'openrouter' | 'chatgpt' | 'key' | 'local';

/** The services of «Свой ключ» (the gateway's presets) and the models on this computer. */
export const KEY_PRESETS = ['claude', 'openai', 'deepseek', 'gemini', 'groq', 'mistral', 'yandexgpt'];
export const LOCAL_PRESETS = ['ollama', 'lmstudio'];
/** A service that no preset names: its own address, OpenAI-compatible. «Свой ключ» counts it and the Anthropic one as its own. */
export const CUSTOM_PRESET = 'custom-openai';
const CUSTOM_PRESETS = [CUSTOM_PRESET, 'custom-anthropic'];

type Seen = Pick<BrainView, 'choice' | 'providers'>;

/** Работает ли провайдер: вошли (подписка), есть ключ, на компьютере назвал модели — и проверка не упала, а сервис не
 * сказал, что доступа нет (DuoWave). */
export function ready(provider: ProviderView): boolean {
    if (provider.check && !provider.check.ok) return false;
    if (provider.access && (!provider.access.active || provider.access.problem === 'revoked')) return false;
    if (provider.account) return provider.account.signedIn;
    if (provider.local) return !!provider.check?.ok || provider.models.length > 0;
    return provider.key.set || (!provider.needsKey && !!provider.check?.ok);
}

/** Путь карточки, которому принадлежит провайдер. */
export function pathOf(provider: ProviderView): Path {
    if (provider.preset === 'duowave') return 'duowave';
    if (provider.preset === 'openrouter') return 'openrouter';
    if (provider.preset === 'chatgpt') return 'chatgpt';
    if (LOCAL_PRESETS.includes(provider.preset) || provider.local) return 'local';
    return 'key';
}

/**
 * The provider of a way that works already: the one that answers first. The home's own service at a local address and a
 * Turbo's model are on the card of this computer too (`pathOf`), so there they count while they answer.
 */
export function workingOf(which: Path, view: Seen, keyAdded: string | null): ProviderView | undefined {
    const answering = view.choice.fast?.provider;
    const fits = (provider: ProviderView) =>
        which === 'key'
            ? provider.id === keyAdded || KEY_PRESETS.includes(provider.preset) || CUSTOM_PRESETS.includes(provider.preset)
            : which === 'local'
              ? LOCAL_PRESETS.includes(provider.preset) || (provider.local && provider.id === answering)
              : provider.preset === which;
    const all = view.providers.filter((provider) => fits(provider) && ready(provider));
    return all.find((provider) => provider.id === answering) ?? all[0];
}

/**
 * Whether the panel looks for Ollama and LM Studio now: what it finds becomes the home's model, so only after a press on
 * «Модель на компьютере», once. The card also stands there by itself, when the home's model is a local one, and then
 * there is nothing to look for, asleep as that model may be.
 */
export function looksForLocal(at: { path: Path; view: Seen; pressed: Path | null; searched: boolean }): boolean {
    return at.path === 'local' && at.pressed === 'local' && !workingOf('local', at.view, null) && !at.searched;
}
