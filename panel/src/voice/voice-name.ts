// The name of a computer's voice for a person. No DOM and no texts: scripts/panel-check.ts checks it in node.

/**
 * A word out of the pair a voice server knows a voice by, as the hub reads it (`voice_name`, helpers/home_voice.rs):
 * «silero/baya» is «Baya», «piper/ru_RU-irina-medium» is «Irina». An id of a voice made at home is no name: null.
 */
export function voiceWord(pair: string | null | undefined): string | null {
    const voice = pair?.split('/').pop()?.trim() ?? '';
    const parts = voice.split('-');
    const word = parts.length === 3 && parts[0].includes('_') ? parts[1] : parts.length === 1 ? parts[0] : '';
    if (!/^[\p{L}_]{2,24}$/u.test(word)) return null;
    const plain = word.replaceAll('_', ' ');
    return plain.charAt(0).toUpperCase() + plain.slice(1);
}
