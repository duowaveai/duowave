// Texts: media/* — the panel's one viewer and player (photos, videos, sound, 3D models) and the media engine's keys.

import type { Translation } from '../../types';
import type ru from '../ru/media';

const en: Translation<typeof ru> = {
    viewerLabel: 'Viewer',
    close: 'Close',
    previous: 'Back',
    next: 'Next',
    counter: (n: number, of: number) => `${n} of ${of}`,
    fullscreen: 'Full screen',
    share: 'Share',
    original: 'Download the original',
    opening: 'Opening…',
    notShown: 'The browser does not show this file, but you can download it.',
    notPlayed: 'The browser does not play this file, but you can download it.',
    failed: 'could not open it',
    noViewer: 'the panel’s viewer is not here',
    nothing: 'nothing to show',
    ownPath: 'a path to a file of its own folder is needed, for example episodes/01.mp4',
    draftNoFolder: 'a draft has no folder of its own',
    model3d: '3D model',
    model3dHint: 'Turn it with a finger or the mouse, zoom with two fingers or the wheel',
    model3dLoading: 'Loading the model…',
    model3dFailed: 'The model did not open',
    model3dTooBig: 'The model is over 20 MB: it cannot be turned here',
    model3dNoGl: '3D is not drawn here',
    model3dFile: 'This is a file for printing or another 3D program: you can download it.',
};

export default en;
