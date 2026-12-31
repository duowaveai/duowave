// French: a draft by scripts/i18n/draft-panel.mjs from en/onbStore.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/onbStore';

const words: PartialTranslation<typeof ru> = {
    title1: 'Tout ce que vous pouvez',
    title2: 'ajouter à DuoWave',
    about: 'Le magasin dans DuoWave : personnages, voix, caractères et applications. Tout s’installe et se supprime en un geste.',
    checkSigned: 'Le catalogue ne contient que des éléments vérifiés. Chaque application indique à quoi elle accède et où elle fonctionne.',
    checkUpdates: 'Les mises à jour arrivent toutes seules ; leur nombre s’affiche sur « Applications ».',
    checkSources: 'Ajoutez vos propres sources : les flux d’autres auteurs s’ajoutent par un lien.',
    ownLine: 'Pas dans le catalogue ? Dites ce qu’il vous faut et DuoWave crée l’application lui-même, comme le serpent à l’étape précédente.',
    open: 'Ouvrir le catalogue',
    tabsLabel: 'Que montrer',
    tabs: {
        apps: 'Applications',
        chars: 'Personnages',
        voices: 'Voix',
        manners: 'Caractères',
    },
    abouts: {
        apps: 'Des widgets sur le Desk, des compétences vocales et des fenêtres. Chacune indique où il fonctionne : sur l’enceinte, sur l’ordinateur ou en ligne.',
        chars: 'Un personnage, c’est un caractère et une voix ensemble. En changer change tout de suite qui répond ; la mémoire de la maison reste partagée.',
        voices: 'Les voix s’installent seules et se donnent à n’importe quel personnage. Touchez pour écouter.',
        manners: 'Un caractère, c’est la façon de parler d’un personnage : le ton, la longueur des réponses, ce qu’il retient. Des exemples ci-dessous pour vous faire une idée.',
    },
    install: 'Installer',
    installing: 'Installation…',
    installed: 'Installé ✓',
    update: 'Mettre à jour',
    switchOn: 'Activer',
    make: 'Créer',
    chipRecommended: 'recommandé',
    wordLine: (word: string) => `Mot : « ${word} »`,
    chipSoon: 'bientôt',
    chipHave: 'disponible',
    chipExample: 'exemple',
    chipUpdate: 'mise à jour',
    chipBoth: 'sur l’enceinte et l’ordinateur',
    reading: 'Lecture du catalogue…',
    noApps: 'Le catalogue n’a pas encore d’applications pour cette maison — vous pouvez créer la vôtre : « Créer la vôtre ».',
    noChars: 'Le catalogue n’a pas encore de personnages — ajoutez-les par invitation ou créez le vôtre dans « Personnage ».',
    more: (count: number) => `${count} autres dans le catalogue.`,
    examples: {
        own: { t: 'Créer la vôtre', s: 'Décrivez ce qu’il vous faut : un widget, une compétence ou une fenêtre. L’atelier la crée et la montre.' },
        vEn: { t: 'Voix anglaises', s: 'Des voix pour l’anglais : le personnage répond dans la langue de votre demande.' },
        vOwn: { t: 'Votre propre voix', s: 'Une voix faite à partir d’un enregistrement, créée dans le laboratoire de voix de cet ordinateur.',
        s__mac: 'Une voix faite à partir d’un enregistrement, créée dans le laboratoire de voix de ce Mac.' },
        mShort: { t: 'Court et direct', s: 'Une ou deux phrases, sans préambule. « Combien de temps pour aller au travail ? » — « 22 minutes. »' },
        mNanny: { t: 'Nounou', s: 'Douce, simple et attentionnée, pour les enfants : contes, « pourquoi le ciel est bleu ».' },
        mTeacher: { t: 'Professeur d’anglais', s: 'Répond et corrige au passage : « it is I went, not I goed ».' },
        mCook: { t: 'Cuisinier', s: 'Des recettes avec ce qu’il y a à la maison, et se souvient de qui ne mange pas quoi.' },
        mCoach: { t: 'Coach', s: 'Vous pousse, compte les séries et le repos, félicite quand c’est mérité.' },
        mOwn: { t: 'Votre propre caractère', s: 'Décrivez en mots comment doit être le personnage, avec n’importe quelle voix.' },
    },
};

export default words;
