// A model's id as people read it (owner 19.12, variant Б of «Мышление»): `claude-sonnet-5-5` → «Claude Sonnet 5.5»,
// `qwen3:8b` → «Qwen3 8B», `google/gemini-flash` → «Gemini Flash». The id itself stays in the gateway and in the fine
// settings; an id the rules cannot read well still comes out readable, word by word.

/** Words with their own spelling; any other word gets a capital first letter. */
const SPELLED: Record<string, string> = {
    gpt: 'GPT',
    glm: 'GLM',
    deepseek: 'DeepSeek',
    openai: 'OpenAI',
    llama: 'Llama',
    qwen: 'Qwen',
    phi: 'Phi',
    kimi: 'Kimi',
    grok: 'Grok',
    it: 'IT',
    oss: 'OSS',
    vl: 'VL',
    moe: 'MoE',
};

const sized = /^\d+(\.\d+)?[bmk]$/i;

function word(part: string): string {
    const low = part.toLowerCase();
    if (SPELLED[low]) return SPELLED[low];
    // `8b`, `70b`, `1.5b`: a model's size reads in capitals.
    if (sized.test(part)) return part.toUpperCase();
    // `v3` is a version: «V3». `o3` keeps its small letter, as the service writes it.
    if (/^v\d/.test(low)) return `V${low.slice(1)}`;
    if (/\d/.test(part) && /^[a-z]\d/.test(low)) return low;
    const known = Object.keys(SPELLED).find((name) => low.startsWith(name) && /^\d/.test(low.slice(name.length)));
    if (known) return SPELLED[known] + low.slice(known.length);
    return part.charAt(0).toUpperCase() + part.slice(1);
}

export function modelName(id: string): string {
    const bare = id.includes('/') ? id.slice(id.lastIndexOf('/') + 1) : id;
    // A date at the end (`-20250514`) and the word `latest` say nothing to people.
    const parts = bare
        .split(/[-_:\s]+/)
        .filter((part) => part && part.toLowerCase() !== 'latest' && !/^\d{8}$/.test(part));
    if (parts.length === 0) return id;
    const out: string[] = [];
    for (const part of parts) {
        const last = out[out.length - 1];
        // `5-5` is the version 5.5: two short numbers in a row join with a dot.
        if (last !== undefined && /^\d{1,2}$/.test(part) && /^\d{1,2}(\.\d+)?$/.test(last)) out[out.length - 1] = `${last}.${part}`;
        else out.push(part);
    }
    // `GPT 5` reads as «GPT-5»: the name and its number stay together, as the service writes them.
    const words = out.map(word);
    if (words[0] === 'GPT' && words.length > 1 && /^\d/.test(words[1])) words.splice(0, 2, `GPT-${words[1]}`);
    return words.join(' ');
}
