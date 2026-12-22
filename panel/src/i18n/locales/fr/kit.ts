// French: a draft by scripts/i18n/draft-panel.mjs from en/kit.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/kit';

const things = (n: number) => `${n === 1 ? 'Une' : n} ${plural(n, { one: 'tâche', many: 'tâches', other: 'tâches' })}`;
const waits = (n: number) => plural(n, { one: 'attend', many: 'attendent', other: 'attendent' });
const runs = (n: number) => plural(n, { one: 'tourne', many: 'tournent', other: 'tournent' });

const fr: PartialTranslation<typeof ru> = {
    faceLabel: (name: string, waiting: number, running: number) => {
        const parts: string[] = [];
        if (waiting > 0) parts.push(`${things(waiting)} ${waiting === 1 ? 'attend' : 'attendent'} votre retour`);
        if (running > 0) parts.push(`${waiting > 0 ? (running === 1 ? 'une' : running) : things(running)} ${running === 1 ? 'tourne' : 'tournent'}`);
        return parts.length ? `${name}. ${parts.join(', ')}. Réglages rapides` : `${name}. Réglages rapides`;
    },
    waitingWord: (n: number) => `${waits(n)} votre retour`,
    runningWords: (n: number) => `${n} en cours`,
    stepGo: (step: string) => `En cours : ${step} Voir dans la discussion`,
    waitingGo: (n: number) => `${things(n)} ${waits(n)} votre retour. Voir dans la discussion`,
    backTo: (label: string) => `Retour : ${label}`,
    close: 'Fermer',
    more: 'Plus',
    page: {
        title: 'La boîte à outils',
        lead: 'Chaque partie est dessinée d’après les tableaux du canevas « Une interface DuoWave ». Comparez avec eux.',
        buttons: 'Boutons',
        dark: 'Enregistrer',
        plain: 'Annuler',
        outline: 'Ajuster',
        danger: 'Déconnecter',
        busy: 'Enregistrement',
        switches: 'Interrupteurs et choix',
        rows: 'Lignes',
        rowTitle: 'Écoute',
        rowSub: 'Reconnaît la parole sur cet ordinateur',
        works: 'fonctionne',
        toggleTitle: 'Garder l’ordinateur éveillé',
        toggleSub: 'L’agent termine ses travaux pendant votre absence. L’écran peut s’éteindre.',
        fields: 'Champs',
        fieldLabel: 'Signature des messages',
        search: 'Trouver une connexion',
        cards: 'Cartes',
        cardTitle: 'Actus de Linux 6.18',
        cardSub: 'L’agent lit les sources : 4 sur 6',
        stop: 'Arrêter',
        progress: 'Sources lues',
        board: 'Tableau des projets',
        boardPlan: [
            { text: 'Trouver des vols directs le matin', state: 'done' as const },
            { text: 'Un hôtel calme au bord de la mer', state: 'working' as const },
            { text: 'Une table pour le premier soir', state: 'pending' as const },
            { text: 'Réserver et payer', state: 'pending' as const },
        ],
        boardLead: 'Deevi',
        boardPerson: 'Léna',
        windows: 'Fenêtres',
        openWindow: 'Ouvrir une fenêtre',
        openConfirm: 'Demander',
        windowTitle: 'Telegram',
        windowAbout: 'connecté',
        innerTitle: 'Où écrire',
        innerOpen: 'Ouvrir une fenêtre depuis la fenêtre',
        confirmTitle: 'Déconnecter Telegram ?',
        confirmText: 'DuoWave cessera de vous écrire et de prendre des tâches là-bas. Vous pourrez le reconnecter à tout moment.',
        chips: ['Habituel', 'Plus court', 'Plus de détails', 'Avec de l’humour', 'Plus strict'],
        segments: ['Desk', 'Liste', 'Catalogue'],
        filters: ['Toutes', 'Sur le Desk', 'Faites par vous'],
        chip: 'widget',
    },
};

export default fr;
