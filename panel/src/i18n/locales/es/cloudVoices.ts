// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const es: PartialTranslation<typeof ru> = {
    title: 'Voces en la nube',
    forApps: 'para apps',
    intro: 'Las apps dicen sus frases con las voces del equipo y, con una clave, también con las de la nube. El texto de las frases va al proveedor y gasta tu plan, por eso cada app pide primero tu «sí».',
    keySet: (hint: string) => `clave …${hint}`,
    noKey: 'sin clave',
    cloud: 'nube',
    paid: 'de pago',
    connected: 'conectado',
    check: 'Comprobar',
    works: (voices: number) => `Funciona. Voces: ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `Quedan ${left} ${unit} de ${limit}${tier ? `, plan ${tier}` : ''}`,
    newKey: 'Nueva clave',
    keyOf: (title: string) => `Clave de ${title}`,
    save: 'Guardar',
    removeKey: 'Quitar la clave',
    whereKey: 'Dónde conseguir una clave',
    keyByPeople: 'La clave la pega una persona con permiso de conexiones.',
    removeTitle: (title: string) => `¿Quitar la clave de ${title}?`,
    removeText: 'Las apps dejarán de hablar con sus voces.',
    remove: 'Quitar',
    removed: 'Clave quitada.',
};

export default es;
