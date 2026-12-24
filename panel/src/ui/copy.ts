// Copying words. The clipboard needs HTTPS (a phone on the home's address has none): there the words are copied from a
// field of the page, the way browsers had before it.

export async function copyText(text: string): Promise<boolean> {
    try {
        await navigator.clipboard.writeText(text);
        return true;
    } catch {
        const field = document.createElement('textarea');
        field.value = text;
        field.readOnly = true;
        field.style.cssText = 'position:fixed;top:0;left:0;opacity:0';
        const focused = document.activeElement as HTMLElement | null;
        document.body.append(field);
        field.select();
        const done = document.execCommand('copy');
        field.remove();
        focused?.focus?.();
        return done;
    }
}
