// French: a draft by scripts/i18n/draft-panel.mjs from en/cloudVoices.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/cloudVoices';

const fr: PartialTranslation<typeof ru> = {
    title: 'Voix cloud',
    forApps: 'pour les applications',
    intro: 'Les applications lisent leurs répliques avec les voix de l’ordinateur, et avec une clé aussi avec des voix cloud. Le texte des répliques part au fournisseur et consomme votre forfait, donc chaque application demande d’abord votre « oui ».',
    keySet: (hint: string) => `clé …${hint}`,
    noKey: 'pas de clé',
    cloud: 'cloud',
    paid: 'payant',
    connected: 'connecté',
    check: 'Vérifier',
    works: (voices: number) => `Ça marche. Voix : ${voices}`,
    left: (left: string, limit: string, unit: string, tier: string | null) =>
        `${left} ${unit} restants sur ${limit}${tier ? `, forfait ${tier}` : ''}`,
    newKey: 'Nouvelle clé',
    keyOf: (title: string) => `Clé ${title}`,
    save: 'Enregistrer',
    removeKey: 'Retirer la clé',
    whereKey: 'Où trouver une clé',
    keyByPeople: 'Une personne avec le droit aux connexions colle la clé.',
    removeTitle: (title: string) => `Retirer la clé ${title} ?`,
    removeText: 'Les applications cesseront de parler avec ses voix.',
    remove: 'Retirer',
    removed: 'La clé est retirée.',
};

export default fr;
