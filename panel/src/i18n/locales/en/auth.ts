// Texts: screens/auth.tsx, the first setup and the sign-in, and ui/first-password.tsx.

import type { Translation } from '../../types';
import type ru from '../ru/auth';

const en: Translation<typeof ru> = {
    passwordShort: 'The password needs at least 8 characters.',
    passwordsDiffer: 'The passwords do not match.',
    codeNeeded: 'Enter the setup code: the installer or the DuoWave log showed it.',
    nameNeeded: 'Enter your name.',
    welcome: 'Welcome to DuoWave',
    panel: 'Panel',
    setupSteps: 'First set the administrator password: whoever sets it first manages the panel. Then you choose where DuoWave will run and what it will do.',
    loginNamed: 'Enter the name and password the administrator gave you.',
    loginPassword: 'Enter the administrator password.',
    setupCode: 'Setup code',
    setupCodeHint: 'Find the “first panel setup” line in the DuoWave log. On a Mac it is in logs/duowave.log, in Docker docker compose logs gateway shows it.',
    setupCodeHintStation: (address: string) =>
        `The installer showed it at the end of installing on the speaker. If the code is lost, run this in the computer's Terminal: ssh -p 2222 root@${address} "grep 'первая настройка' /data/opt/duowave/gateway/gateway.log | tail -n 1"`,
    name: 'Name',
    adminPassword: 'Administrator password',
    password: 'Password',
    passwordPlaceholder: '8 characters or more',
    passwordAgain: 'Password again',
    wait: 'One moment…',
    saveAndEnter: 'Save and sign in',
    enter: 'Sign in',
    setupNoteCode: 'You are setting up from a computer other than the one running DuoWave, so a code is needed. The password is stored in DuoWave’s database as a hash.',
    setupNote: 'The password is stored in DuoWave’s database as a hash. You can add people and their rights later: “Settings” → “People and access”.',
    loginNote: 'The panel will remember this device for a month.',
    windowOnly: 'There is no password for signing in from a browser yet. Open the DuoWave app on the computer where it is installed.',
    windowOnlyHow: 'The password is set in the app: Settings → Devices → Add a device. With it you can sign in from a phone too.',
    firstPasswordLead: 'Set a password. With it you can sign in to the panel from a phone and other devices.',
    firstPasswordNew: 'New password, at least 8 characters',
    firstPasswordRepeat: 'Once more',
    firstPasswordSave: 'Set the password',
    firstPasswordSaving: 'Setting it…',
    firstPasswordNote: 'Then DuoWave starts listening on the home network. The app window reconnects by itself.',
    firstPasswordSpeaker: 'Set a password before the speaker. With it the speaker, a phone and another computer find this home.',
};

export default en;
