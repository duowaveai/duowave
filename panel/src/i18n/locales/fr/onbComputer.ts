// French: a draft by scripts/i18n/draft-panel.mjs from en/onbComputer.ts (a person who checked it writes «// checked» here).
// AI tools.
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbComputer';

const words: PartialTranslation<typeof ru> = {
    mic: {
        check: 'Vérifier',
        stop: 'Arrêter',
        idle: 'Appuyez sur Vérifier et dites quelques mots.',
        listening: 'Je vous entends. Dites quelque chose. La barre montre la qualité d’écoute.',
        heard: 'Vous êtes bien entendu. Rien n’est enregistré nulle part.',
        level: 'Niveau sonore',
        unavailable: 'Le microphone n’est pas disponible ici.',
        output: 'Enceintes',
        outputSystem: 'Comme dans le système',
        listen: 'Écouter',
        chimed: 'Pas de signal ? Choisissez d’autres enceintes.',
    },
    hello: {
        listening: 'J’écoute…',
        keyOwn: 'Perso',
        keyPress: 'Appuyez sur les touches…',
        atTalk: 'pour parler',
        atDictation: 'pour la dictée',
        atTalkHint: 'Cette touche est utilisée pour parler',
        atDictationHint: 'Cette touche est utilisée pour la dictée',
        heard: 'Entendu',
        thought: 'Pensé',
        said: 'Dit',
        pendingHeard: 'Je reconnais…',
        pendingThought: 'Je réfléchis…',
        pendingSaid: 'Je donne la réponse à voix haute…',
        seconds: (ms: number) => `${(ms / 1000).toFixed(1)} s`,
        allGood: 'Tout fonctionne. Dites autre chose ou regardez les exemples.',
        textOnly: 'La réponse est arrivée en texte : la voix n’est pas encore prête.',
        notReady: 'Pendant que ça se prépare, vous pouvez continuer.',
    },
    tools: {
        looking: 'Recherche d’outils sur cet ordinateur…',
        looking__mac: 'Recherche d’outils sur ce Mac…',
        pluginRun: 'Les exécuter',
        pluginCancel: 'Pas maintenant',
        pluginRunning: 'Exécution…',
        pluginByHand: 'Exécutez-les vous-même dans un terminal :',
        pluginMoves: 'Claude Code est actuellement connecté à un autre DuoWave sur cet ordinateur. Les commandes ci-dessous le connectent ici.',
        pluginMoves__mac: 'Claude Code est actuellement connecté à un autre DuoWave sur ce Mac. Les commandes ci-dessous le connectent ici.',
        copy: 'Copier',
        copied: 'Copié',
    },
};

export default words;
