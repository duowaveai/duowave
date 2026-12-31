// Texts: screens/voice-providers.tsx — «Cloud voices» in the window of the voices: voice providers for apps.
import type { Translation } from '../../types';
import type ru from '../ru/cloudVoices';

const en: Translation<typeof ru> = {
    title: 'Cloud voices',
    forApps: 'for apps',
    intro: 'Apps voice their lines with the computer’s voices, and with a key with cloud ones too. The lines’ text goes to the provider and spends your plan, so each app asks for your “yes” first.',
    noKey: 'no key',
    none: 'Connect a service that has a voice, and apps will be able to speak with its voices.',
    connected: 'connected',
    check: 'Check',
    works: (voices: number) => `It works. Voices: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${left} ${unit} left of ${limit}${tier ? `, plan ${tier}` : ''}`,
    removeKey: 'Remove the key',
    removeTitle: (title: string) => `Remove the ${title} key?`,
    removeText: 'Apps will stop speaking with its voices.',
    remove: 'Remove',
};

export default en;
