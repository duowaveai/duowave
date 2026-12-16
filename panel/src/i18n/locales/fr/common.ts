// French: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const fr: PartialTranslation<typeof ru> = {
    save: 'Enregistrer',
    cancel: 'Annuler',
    close: 'Fermer',
    delete: 'Supprimer',
    remove: 'Retirer',
    add: 'Ajouter',
    edit: 'Modifier',
    retry: 'Réessayer',
    back: 'Retour',
    next: 'Suivant',
    done: 'Terminé',
    yes: 'Oui',
    no: 'Non',
    ok: 'OK',
    on: 'Activé',
    off: 'Désactivé',
    enable: 'Activer',
    disable: 'Désactiver',
    loading: 'Chargement…',
    wait: 'Un instant…',
    saved: 'Enregistré',
    error: 'Erreur',
    errorCode: (status: number) => `Erreur ${status}`,
    gatewayUnavailable: 'Le hub est inaccessible — veuillez réessayer.',
    notFromGateway: 'Le fichier ne provient pas du hub',
    stationAnswersAgain: 'L’enceinte répond à nouveau — veuillez réessayer.',
    more: 'Plus',
    show: 'Afficher',
    hide: 'Masquer',
    open: 'Ouvrir',
    copy: 'Copier',
    copied: 'Copié',
    search: 'Rechercher',
    nothingFound: 'Aucun résultat',
    language: 'Langue',
    minutes: (n: number) => `${n} ${plural(n, { one: 'minute', other: 'minutes' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'seconde', other: 'secondes' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'heure', other: 'heures' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'jour', other: 'jours' })}`,
};

export default fr;
