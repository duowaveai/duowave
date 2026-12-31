// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const es: PartialTranslation<typeof ru> = {
    title: 'Voces en la nube',
    forApps: 'para apps',
    intro: 'Las apps dicen sus frases con las voces del equipo y, con una clave, también con las de la nube. El texto de las frases va al proveedor y gasta tu plan, por eso cada app pide primero tu «sí».',
    noKey: 'sin clave',
    none: 'Conecta un servicio que tenga voz, y las apps podrán hablar con sus voces.',
    connected: 'conectado',
    check: 'Comprobar',
    works: (voices: number) => `Funciona. Voces: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `Quedan ${left} ${unit} de ${limit}${tier ? `, plan ${tier}` : ''}`,
    removeKey: 'Quitar la clave',
    removeTitle: (title: string) => `¿Quitar la clave de ${title}?`,
    removeText: 'Las apps dejarán de hablar con sus voces.',
    remove: 'Quitar',
};

export default es;
