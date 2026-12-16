// French: a draft by scripts/i18n/draft-panel.mjs from en/sense.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/sense';

const fr: PartialTranslation<typeof ru> = {
    reading: 'Lecture…',
    // «How it learns»
    learnTitle: 'Comment ça apprend',
    learn: 'Apprendre la nuit',
    learnAbout:
        'La nuit, le sommeil cherche dans le journal des événements là où vous avez corrigé Sense ou la fenêtre de conversation, et trouve des exemples et des déplacements de seuils — par des règles simples, sans modèle. Une nuit peut être lancée maintenant dans Mémoire → Sommeil.',
    learnOff: 'Désactivé : Sense décide comme le code le dit.',
    apply: 'Appliquer tout seul',
    applyAbout: 'Ce qu’une nuit trouve sert tout de suite, et peut être retiré ici. Désactivé — chaque élément attend « Accepter ».',
    onlySee: 'Seul quelqu’un qui peut changer les paramètres peut changer ceci.',
    // «Awaiting a decision»
    waitingTitle: (n: number) => `En attente de décision · ${n}`,
    waitingAbout: 'Tant que ce n’est pas accepté, Sense ne s’en sert pas.',
    accept: 'Accepter',
    reject: 'Refuser',
    acceptAll: 'Tout accepter',
    rejectAll: 'Tout refuser',
    // «In use»
    inUseTitle: 'En service',
    noneInUse: 'Rien pour l’instant : Sense décide comme le code le dit.',
    remove: 'Retirer',
    reset: 'Remettre comme avant',
    resetTitle: 'Remettre comme avant ?',
    resetText:
        'Tous les exemples et déplacements de seuils en service maintenant s’en vont, et Sense décide à nouveau comme le code le dit. Ce qui attend une décision reste.',
    resetOk: 'Remettre',
    // An example
    forSense: 'Sense',
    forWindow: 'Fenêtre de conversation',
    rights: {
        self: 'répondre seul',
        new: 'une nouvelle tâche à l’agent',
        work: 'au travail dont il s’agit',
        take: 'dit à la maison : prends',
    },
    whys: {
        undone: 'la tâche a été arrêtée tout de suite',
        moved: 'les mots ont été déplacés vers un autre travail',
        gave_away: 'la personne a donné la tâche elle-même',
        asked_agent: 'l’agent a été demandé',
        again: 'répété avec le mot de réveil',
    },
    // Thresholds
    thresholdsTitle: 'Seuils',
    thresholdsAbout:
        'Une nuit déplace un seuil d’au plus 0,05, et seulement après 20 décisions depuis son dernier déplacement : les mauvais choix au-dessus le montent, les réponses « seul » corrigées juste en dessous le descendent.',
    keys: {
        agent: 'Donner à l’agent',
        small: (lang: string) => `Petit modèle · ${lang}`,
        seat: (lang: string) => `Place de Sense · ${lang}`,
    },
    keyAbout: {
        agent: 'À quel point Sense doit être sûr pour donner seul une tâche à l’agent.',
        small: 'À quel point le petit modèle doit être sûr pour que sa réponse tienne.',
        seat: 'À quel point le modèle de la place de Sense doit être sûr pour que sa réponse tienne.',
    },
    value: (now: string, code: string, tuned: boolean) => (tuned ? `${now} · dans le code ${code}` : `${now}, comme dans le code`),
    bounds: (min: string, max: string) => `de ${min} à ${max}`,
    // A threshold's move: “Give to the agent: 0.85 → 0.87” (screens/set/sense-words.ts).
    move: (name: string, from: string, to: string) => `${name} : ${from} → ${to}`,
    moveWhy: (wrong: number, missed: number, decisions: number) =>
        `faux au-dessus du seuil : ${wrong}, corrigés en dessous : ${missed}, décisions : ${decisions}`,
    removeMove: (then: string) => `Retirer — retour à ${then}`,
    // «Last 7 days»
    weekTitle: '7 derniers jours',
    weekAbout: 'Depuis le journal des événements.',
    picks: 'Où sont allés les mots',
    by: {
        sense: 'Sense',
        face: 'La personne',
        reader: 'Lecture de la phrase',
        rules: 'Règles',
    },
    decisions: 'Décisions de Sense',
    corrections: 'Corrections',
    moved: 'Mots déplacés',
    receipts: 'A dit « fait » sans rien pour l’appuyer',
    offers: 'A proposé de donner à l’agent',
    offersLine: (yes: number, no: number, late: number) => `oui ${yes} · non ${no} · tard ${late}`,
    window: 'Fenêtre de conversation',
    windowLine: (taken: number, dropped: number, missed: number) => `pris ${taken} · pas pris ${dropped} · à tort ${missed}`,
};

export default fr;
