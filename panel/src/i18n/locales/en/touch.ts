// Texts of Screen control (`touch` in the code; docs/plans/touch.md, touch-voice.md): Settings → Screen control with its
// switch, the sheet «What is allowed on the screen», the key window.
import { plural } from '../../format';
import type { Translation } from '../../types';
import type ru from '../ru/touch';

const steps = (n: number) => plural(n, { one: 'step', other: 'steps' });

const en: Translation<typeof ru> = {
    reading: 'Reading…',
    notHere: 'Screen control works in the DuoWave app on a Mac with Apple silicon.',

    // Model
    modelSection: 'Model',
    modelTitle: 'Dexter-1',
    phaseOff: 'Off',
    phaseMissing: 'Not downloaded',
    phaseInstalling: 'Downloading',
    phaseReady: 'Downloaded, asleep until a command',
    onDisk: (size: string) => `${size} on disk`,
    phaseStarting: 'Starting',
    phaseRunning: 'Running',
    sleepTitle: 'The model sleeps',
    sleepSub: 'A sleeping model gives back about 4.2 GB of memory; the first command after sleep waits for it to start, up to a minute.',
    sleepNeverSub: 'The model never sleeps and holds about 4.2 GB of memory, so commands start at once.',
    sleepAfter: (minutes: number) => (minutes < 60 ? `After ${minutes} min without commands` : `After ${minutes / 60} h without commands`),
    sleepNever: 'Never',
    phaseFailed: 'Did not start',
    download: (size: string) => `Download, ${size}`,
    phaseOutdated: 'A new version is out',
    update: (size: string) => `Update, ${size}`,
    updateNote: (size: string) => `A new version of Dexter is out. The model is already on disk: only its programs come down, ${size}.`,
    cancel: 'Cancel',
    retry: 'Try again',
    stepChecking: 'Checking the computer',
    stepServer: "Building the Dexter server's environment",
    stepClient: "Building the Dexter client's environment",
    stepModel: (got: string, total: string) => `Downloading the model: ${got} of ${total}`,
    stepVerifying: 'Checking the files',
    downloadNote: (size: string) =>
        `Only Dexter-1 and its environment come down, ${size}. The hearing, the voice and the thinking are the ones already chosen in DuoWave. While the model works it takes about 4.2 GB of memory; without commands it goes to sleep, when is chosen below.`,
    machine: (chip: string, memory: number) => `${chip}, ${memory} GB of memory`,
    machineChip: 'Mac',
    checkAgain: 'Check again',
    notThisMac: 'Not on this computer: screen control needs a Mac with Apple silicon.',
    lowMemory: 'Too little memory: it needs 8 GB or more.',
    tightOn: 'Turn on anyway',
    tightText: (memory: number) => `Memory is tight, ${memory} GB: screen control will start, but other programs will feel it.`,
    paused: 'The Dexter server fell three times in five minutes and waits.',
    remove: 'Remove the model',
    removeAsk: 'Remove the Dexter-1 model?',
    removeText: 'The model and its environment go. Only a new download brings them back.',

    // Permissions
    permissionsSection: 'macOS permissions',
    accessibility: 'Accessibility',
    accessibilitySub: 'Click and type in other programs.',
    screen: 'Screen Recording',
    screenSub: 'See the screen to know where to click.',
    allowed: 'Allowed',
    allow: 'Allow',
    permissionHint: 'If the system did not ask, turn DuoWave on in the System Settings that opened. Screen Recording may work only after DuoWave restarts.',

    // Shared with DuoWave
    sharedSection: 'Shared with DuoWave',
    thinkingTitle: 'Thinking for the screen',
    thinkingNone: 'No model chosen: choose one in «Model».',
    online: 'over the internet',
    noPictures: 'This model does not see pictures. Screen control needs a model that does.',
    hearingVoice: 'Hearing and the voice of answers',
    hearingVoiceSub: 'The same as in «Voice and hearing».',
    open: 'Open',

    // How to call it
    callSection: 'How to call it',
    keyTitle: 'Its own key',
    keySub: 'Hold it and speak: the phrase becomes a command for the screen at once.',
    keyChange: 'Change',
    keyTaken: 'Another program holds this key: choose another one.',
    keyUnreadable: 'This does not read as a key: choose another one.',
    voiceTitle: 'By voice',
    voiceSub: 'Begin with «On the computer»: «On the computer, open Notes». Or press «Control by voice»: every phrase becomes a command until you say «enough».',
    listen: 'Control by voice',
    listeningTitle: 'Listening for commands',
    listeningSub: 'Every phrase is a command for the screen. Say «enough» or press the button to finish.',
    listenStop: 'Enough',
    // A command by voice keeps listening; the screen answers aloud or shows it (docs/plans/continuous-talk.md, А2, А5).
    listenOnTitle: 'Keep listening after a command',
    listenOnSub: 'After a command by voice the microphone stays on. While the screen works, you can correct it, ask «what are you doing?» or say «then …». Say «enough» to finish.',
    aloudTitle: 'Answer aloud',
    aloudSub: 'The screen says its answers aloud. Turned off, they show on the island, and a notification tells you when the work ends.',
    commandTitle: 'Or write it',
    commandPlaceholder: 'For example: open Notes and create a note «Buy bread»',
    commandGo: 'Do it',
    commandTry: 'Try without pressing',
    commandTryHint: 'One step on the real screen: what the model would press is marked on it, nothing is pressed',

    // Safety
    safetySection: 'Safety',
    mayTitle: 'What is allowed on the screen',
    maySub: 'Sending, buying or deleting: only with your yes.',
    whoTitle: 'Who may call it by voice',
    whoValue: 'Only you',
    whoStations: "You and the home's speakers",
    whoSub: 'From this Mac: its own key, the button and the words «On the computer …». Not from speakers.',
    whoStationsSub: "From this Mac and the home's speakers: «Alice, on the computer …».",
    whoStationsWarn: 'Voices are not told apart yet: anyone near a speaker could give the screen a command.',
    phonesTitle: 'Phones',
    phonesSub: "Voice commands to the screen from the home's phones, at home and away. Sending, buying or deleting only on this Mac.",

    // A work acts
    actingTitle: 'DuoWave is controlling the screen',
    actingLine: (line: string, done: number) => (done > 0 ? `${line} · ${done} ${steps(done)} done` : line),
    actingStarted: 'Starting',
    stop: 'Stop',
    escapeHint: 'Escape or your own mouse stops it too.',

    // The rights sheet
    rightAct: 'Click and type',
    rightActSub: 'In the apps that have no rule of their own below.',
    rightOpen: 'Open apps',
    rightDangerous: 'Send, buy, delete',
    rightDangerousSub: 'Only with your «yes» in the DuoWave window: never by voice, never in the pill.',
    rightOnline: 'Show the screen to a model over the internet',
    rightOnlineSub: 'When the thinking runs away from this Mac, the screenshots go there.',
    passwords: 'Passwords and card details',
    passwordsSub: 'Only you type them.',
    never: 'Never',
    appsTitle: 'Apps',
    appsNone: 'A rule appears here after you answer «Always» to the question «Click and type in …?». The question comes when «Click and type» is «Ask».',
    appRemove: 'Remove',
    neverApps: 'DuoWave, Keychain Access and Passwords: never, whatever the sheet says.',
    limitsTitle: 'Limits',
    steps: 'Steps of one command',
    minutes: 'Minutes of one command',

    // The key
    keyWindow: 'The key of screen control',
    keyRecord: 'Record',
    keyPress: 'Press the combination',
    keyCancel: 'Cancel',
    keyNeedsModifier: 'It needs a combination with ⌃, ⌥ or ⌘.',
    keyUnknown: 'This key cannot be taken.',
    keyDefault: (label: string) => `As before: ${label}`,
    keyHint: 'Hold it while you speak. Let go, and DuoWave begins.',

    // The switch
    onTitle: 'Screen control on this Mac',
    onSub: 'DuoWave clicks and types on the screen at your command. The Dexter-1 model runs on this Mac.',
    experimental: 'Experimental feature',
    // Steps and notes (docs/plans/touch-ux.md)
    trailTitle: 'Steps of the command',
    notesTitle: 'Notes for apps',
    notesSub: 'Hints DuoWave reads while it works in an app.',
    notesHint: 'Each line is a note, up to five per app. Notes never replace the questions of «What is allowed on the screen».',
    notesNoApps: 'Apps appear here once DuoWave has worked in them and you answered «Always».',
    notesPlaceholder: 'For example: reply only in private chats',
    notesSave: 'Save',
    notesCancel: 'Cancel',
    notesDelete: 'Delete the notes',
    notesWith: 'With notes',
    notesAdd: 'Add an app',
    notesPick: 'Choose an app',
    // The layer over the screen: the question in place
};

export default en;
