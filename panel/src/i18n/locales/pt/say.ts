// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/say.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/say';

const pt: PartialTranslation<typeof ru> = {
    title: 'Falar',
    stationOnline: 'alto-falante online',
    stationOffline: 'alto-falante offline',
    placeholder: 'O que deve dizer?',
    inputLabel: 'Texto para falar',
    sendLabel: 'Falar',
    said: 'O alto-falante falou.',
    noAnswer: 'O alto-falante não respondeu. Ele pode estar ocupado agora, tente de novo.',
    noSession: 'Sem sessão ativa com o alto-falante.',
    failed: 'Não funcionou. Tente de novo.',
    voiceLabel: 'Com qual voz',
    voiceOwn: 'Voz do personagem',
    voiceAlice: 'Alto-falante',
    onStation: 'Toca no alto-falante.',
    onComputer: 'Toca neste computador.',
    onComputer__mac: 'Toca neste Mac.',
    saying: 'Falando…',
    saidHere: 'Falado.',
    noOwnVoiceHere: 'Este computador não tem voz própria. Escolha uma em “Configurações” → “Deevi”.',
    noOwnVoiceHere__mac: 'Este Mac não tem voz própria. Escolha uma em “Configurações” → “Deevi”.',
    rowTitle: 'Falar um texto',
    rowSub: 'DuoWave fala o que você escrever',
};

export default pt;
