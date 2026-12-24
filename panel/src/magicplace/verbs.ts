// What a system of works can do, by the `system` block of its card, in the words of «Системы работ»: an agent's page
// says it before the install.

import type { SystemBlock } from '../api';
import { tr } from '../i18n';

export function systemVerbs(block: SystemBlock): string[] {
    return [
        ...(block.start ? [tr.router.canStart] : []),
        ...(block.list ? [tr.router.canList] : []),
        ...(block.tell ? [tr.router.canTell] : []),
        ...(block.stop ? [tr.router.canStop] : []),
        ...(block.open ? [tr.router.canOpen] : []),
        ...(block.places ? [tr.router.canPlaces] : []),
    ];
}
