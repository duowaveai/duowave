// Whose key was pasted, by its look: one table for every place that takes a key for Thinking. The services that hear and
// speak bring their own beginnings from the hub (screens/cloud-services.ts).

/**
 * dw- is DuoWave, sk-ant- Anthropic, sk-or- OpenRouter, sk- with 32 hexadecimal digits DeepSeek, any other sk- OpenAI,
 * AIza and AQ. Gemini, gsk_ Groq, AQVN Yandex Cloud, 32 letters and digits Mistral. Not known: null, so that no key goes to a
 * service it does not belong to.
 */
export function keyService(raw: string): string | null {
    const key = raw.trim();
    if (/^dw-/.test(key)) return 'duowave';
    if (/^sk-ant-/.test(key)) return 'claude';
    if (/^sk-or-/.test(key)) return 'openrouter';
    if (/^sk-[0-9a-f]{32}$/.test(key)) return 'deepseek';
    if (/^sk-/.test(key)) return 'openai';
    if (/^(AIza|AQ\.)/.test(key)) return 'gemini';
    if (/^gsk_/.test(key)) return 'groq';
    if (/^AQVN/.test(key)) return 'yandexgpt';
    if (/^[A-Za-z0-9]{32}$/.test(key)) return 'mistral';
    return null;
}
