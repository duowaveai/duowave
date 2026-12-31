// Texts of the first-steps step «MagicPlace» (screens/onb/store.tsx).
import type { Translation } from '../../types';
import type ru from '../ru/onbStore';

const en: Translation<typeof ru> = {
    title1: 'Everything you can',
    title2: 'add to DuoWave',
    about: 'The store inside DuoWave: characters, voices, personalities and apps. Everything installs and uninstalls with one tap.',
    checkSigned: 'The catalog has only checked items. Each app shows what it can access and where it runs.',
    checkUpdates: 'Updates arrive by themselves; their count shows on “Apps”.',
    checkSources: 'Your own sources: other authors’ feeds are added by a link.',
    ownLine: 'Not in the catalog? Say what you need and DuoWave makes the app itself, like the snake on the previous step.',
    open: 'Open the catalog',
    tabsLabel: 'What to show',
    tabs: {
        apps: 'Apps',
        chars: 'Characters',
        voices: 'Voices',
        manners: 'Personalities',
    },
    abouts: {
        apps: 'Apps are widgets on the desk, voice skills and windows. Each shows where it runs: on the speaker, on the computer or online.',
        chars: 'A character is a personality and a voice together. Switching it changes who answers right away; the home memory stays shared.',
        voices: 'Voices can be installed on their own and given to any character. Tap to listen.',
        manners: 'A personality is how a character talks: manner, answer length, what it remembers. Examples to get the idea.',
    },
    install: 'Install',
    installing: 'Installing…',
    installed: 'Installed ✓',
    update: 'Update',
    switchOn: 'Turn on',
    make: 'Make',
    chipRecommended: 'recommended',
    wordLine: (word: string) => `Word: “${word}”`,
    chipSoon: 'soon',
    chipHave: 'available',
    chipExample: 'example',
    chipUpdate: 'update',
    chipBoth: 'on the speaker and computer',
    reading: 'Reading the catalog…',
    noApps: 'The catalog has no apps for this home yet — you can make your own: “Make your own”.',
    noChars: 'The catalog has no characters yet — add them by invitation or build your own in “Character”.',
    more: (count: number) => `${count} more in the catalog.`,
    examples: {
        own: { t: 'Make your own', s: 'Describe what you need: a widget, a skill or a window. The workshop makes it and shows it.' },
        vEn: { t: 'English voices', s: 'Voices for English: the character answers in the language you asked in.' },
        vOwn: { t: 'Your own voice', s: 'A voice from a sample, made in the voice lab on this computer.',
        s__mac: 'A voice from a sample, made in the voice lab on this Mac.' },
        mShort: { t: 'Short and to the point', s: 'One or two sentences, no preamble. “How long to work?” “22 minutes.”' },
        mNanny: { t: 'Nanny', s: 'Soft, simple and caring, for children: fairy tales, “why is the sky blue”.' },
        mTeacher: { t: 'English teacher', s: 'Answers and corrects along the way: “it is I went, not I goed”.' },
        mCook: { t: 'Cook', s: 'Recipes from what is at home, and remembers who does not eat what.' },
        mCoach: { t: 'Coach', s: 'Pushes you, counts sets and rest, praises when it is earned.' },
        mOwn: { t: 'Your own personality', s: 'Describe in words how the character should be, with any voice.' },
    },
};

export default en;
