// Texts: magicplace/* — the store of DuoWave (docs/plans/magicplace.md). In the panel it is «Catalog»; the name MagicPlace
// stays with the catalog's site (decision 3 of one-interface). Other stores' names never show: they are for the voice.
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/magicplace';

const en: Translation<typeof ru> = {
    downloadTitle: 'What downloads',
    title: 'Catalog',
    updateAll: 'Update all',
    kindCharacters: 'Characters',
    kindApps: 'Apps',
    kindThemes: 'Themes',
    kindAgents: 'Agents',
    kindWords: 'Words',
    // An agent's card (docs/plans/router-and-works.md, 7б)
    agentCardOnly: "Installing puts in only the card: you install the agent's program yourself; DuoWave neither downloads nor runs it.",
    agentInstall: (name: string) => `Install the program ${name} with this command in a terminal:`,
    agentSignin: (title: string) => `Sign in to ${title} in a terminal — the sign-in stays in the program itself.`,
    agentNoQuestions: "In this mode the agent does everything without asking: it does not ask about the work folder's allowed commands and may, say, push a branch.",
    agentViaDuowave: "The agent's model goes through DuoWave: its spending is counted exactly.",
    agentTerms: (title: string) => `${title}'s terms`,
    // A work system's card (docs/plans/work-systems.md, stage 4): what it can, before it is installed
    systemCan: (list: string) => `As a work system it can: ${list}.`,
    faceWidget: 'Widget',
    faceSkill: 'Skill',
    faceWindow: 'Window',
    faceSchedule: 'Schedule',
    placeGateway: 'In DuoWave',
    placeComputer: 'On the computer',
    placeStation: 'On the speaker',
    placeNetwork: 'Online',
    stateInstalled: 'Installed',
    stateNotInstalled: 'Not installed',
    stateUpdate: 'Has an update',
    nothingFound: 'Nothing found. Try another word or remove a filter.',
    resetFilters: 'Reset',
    blockedHide: 'Hide what will not work here',
    install: 'Install',
    open: 'Open',
    switchOn: 'Turn on',
    update: 'Update',
    mb: (n: number) => `${n} MB`,
    downloadInstall: (title: string, size: string) => `Downloads ${title} once — about ${size}.`,
    downloadFirstUse: (title: string, size: string) => `On first use, downloads ${title} — about ${size}.`,
    checkedAgo: (ago: string) => `The catalog was checked ${ago}.`,
    checkNow: 'Check now',
    checking: 'Checking…',
    widgetUpdates: (n: number) => `${n} ${plural(n, { one: 'update', other: 'updates' })}`,
    widgetNew: (title: string) => `New: ${title}`,
    widgetRecommended: (title: string) => `Recommended: ${title}`,
    widgetIdle: 'Apps, characters and themes',
    widgetOpen: 'Open the catalog',
    installed: 'Installed',
    charactersLink: 'More characters in the catalog',
    readingNote: 'The first time this can take up to a minute.',
};

export default en;
