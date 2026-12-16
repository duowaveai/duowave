// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const pt: PartialTranslation<typeof ru> = {
    title: 'Vozes na nuvem',
    forApps: 'para apps',
    intro: 'Os apps falam suas falas com as vozes do computador e, com uma chave, também com as da nuvem. O texto das falas vai para o provedor e gasta o seu plano, então cada app primeiro pede o seu «sim».',
    keySet: (hint: string) => `chave …${hint}`,
    noKey: 'sem chave',
    cloud: 'nuvem',
    paid: 'pago',
    connected: 'conectado',
    check: 'Verificar',
    works: (voices: number) => `Funciona. Vozes: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `Restam ${left} ${unit} de ${limit}${tier ? `, plano ${tier}` : ''}`,
    newKey: 'Nova chave',
    keyOf: (title: string) => `Chave do ${title}`,
    save: 'Salvar',
    removeKey: 'Remover a chave',
    whereKey: 'Onde pegar uma chave',
    keyByPeople: 'Uma pessoa com direito a conexões cola a chave.',
    removeTitle: (title: string) => `Remover a chave do ${title}?`,
    removeText: 'Os apps vão parar de falar com as vozes dela.',
    remove: 'Remover',
    removed: 'A chave foi removida.',
};

export default pt;
