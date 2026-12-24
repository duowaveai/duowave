// Opening a folder of «Папки» from wherever it stands (a project's menu and side, a sent file, the desk): the place it
// was opened from is kept, so «Назад» leads back there and not to the list of all folders (the owner's word of 24.12).

import { usePanel } from '../shell/context';
import type { CameFrom } from '../chat/open';

let from: (CameFrom & { address: string }) | null = null;

/** `title`: the name of the place the person stands in now, for «Назад». */
export function useOpenFolder(title: string): (address: string) => void {
    const panel = usePanel();
    return (address) => {
        from = { place: panel.link, title, address };
        panel.go('folders', address);
    };
}

/** Where this folder was opened from; none: from the list or by its address. */
export const cameToFolder = (address: string): CameFrom | null => (from?.address === address ? from : null);

export const forgetWayBack = (): void => void (from = null);
