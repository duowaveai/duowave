// The internet's voices in the short list of «Голос» → «Сменить» (onb/hearing-voice.tsx): plain logic, checked by panel-check.

/** OpenAI's voices for the short list: the one speaking now first, then the service's own order, four in all. */
export function cloudVoicesShown(all: string[], current?: string): string[] {
    const rest = all.filter((name) => name !== current);
    return (current ? [current, ...rest] : rest).slice(0, 4);
}

/** «marin» → «Marin»: a voice's name as people read it. */
export const voiceTitle = (name: string): string => name.charAt(0).toUpperCase() + name.slice(1);
