// «Now» (screens/now.tsx): the main card of a speakerless computer's desk, and the same list on the whole screen.
import type { Translation } from '../../types';
import type ru from '../ru/now';

const en: Translation<typeof ru> = {
    title: 'Now',
    view: 'How to show it',
    desk: 'Desk',
    list: 'List',
    loading: 'Reading what is going on…',
    unavailable: 'The «Now» feed did not load.',
    nothing: 'Nothing is going on and nothing waits for you.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'work waits' : 'works wait'} for you, ${going} going on.`
            : going > 0
              ? `${going} ${going === 1 ? 'work is' : 'works are'} going on.`
              : 'Nothing is going on now.',
    all: 'The whole list',
    hintsLead: 'Say, for example:',
    toolsHint: 'Connect your AI tools and their works show up here. That is in “Mine”, behind the cube at the top right.',
    toolsOpen: 'Connect',
};

export default en;
