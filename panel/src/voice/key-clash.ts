// The talk key and the dictation key are never one key (owner, 19.12): with both on one combination the system gives
// it to whichever took it first, and the other one says «занята». Each choice refuses the other's key, and dictation
// switched on over the talk key takes a spare combination instead of its usual one.

import { defaultKey, keyFromPress, sameKey, type DictationOs } from './dictation-model.ts';
import { isLone, type TalkKey } from './talk-key-model.ts';

/** The talk key spelled as dictation keys are («Alt+Shift+Space»); none for a key dictation cannot hold. */
function talkKeyText(key: TalkKey): string | null {
    if (isLone(key)) return key.code;
    const pressed = keyFromPress({ code: key.code, ctrlKey: key.ctrl, altKey: key.alt, shiftKey: key.shift, metaKey: key.meta });
    return pressed && 'key' in pressed ? pressed.key : null;
}

/** Whether the talk key and the dictation key are one key. */
export function keysClash(talk: TalkKey, dictationKey: string): boolean {
    const text = talkKeyText(talk);
    return !!text && sameKey(text, dictationKey);
}

/** Combinations that need no permission to be heard, the usual one first. */
function spareKeys(os: DictationOs): string[] {
    const usual = defaultKey(os);
    const rest = os === 'mac' ? ['Alt+Shift+Space', 'Control+Shift+Space', 'Control+Alt+Space'] : ['Control+Alt+Space', 'Alt+Shift+Space'];
    return [usual, ...rest.filter((key) => !sameKey(key, usual))];
}

/** The dictation key to switch on with: the one chosen, unless the talk key holds it, then the first spare one. */
export function freeDictationKey(talk: TalkKey, chosen: string, os: DictationOs): string {
    if (!keysClash(talk, chosen)) return chosen;
    return spareKeys(os).find((key) => !keysClash(talk, key)) ?? chosen;
}
