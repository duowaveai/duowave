// «Разговор» (docs/plans/settings-simple.md): how to talk to DiVi, screens/talk-parts.tsx. The voice itself is on «ДиВи».

import { can } from '../../api';
import { TalkParts } from '../talk-parts';
import { SetPage } from './page';

export function TalkPage() {
    return <SetPage id="talk">{can('station.view') && <TalkParts />}</SetPage>;
}
