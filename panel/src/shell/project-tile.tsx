// A project's letter on a colour of the theme's data series, the same colour for the same project every time.

/** The colour of a project, for `--tile`. */
export function tileOf(id: string): string {
    let hash = 0;
    for (const char of id) hash = (hash * 31 + char.charCodeAt(0)) | 0;
    return `var(--k-series-${(Math.abs(hash) % 6) + 1})`;
}

/** `size`: a small one inside a line of words; none: the ☰ list's own. */
export function ProjectTile({ id, title, size }: { id: string; title: string; size?: number }) {
    const letter = [...title.trim()][0]?.toLocaleUpperCase() ?? '·';
    return (
        <span class={size ? 'k-tk-tile' : 'k-side-tile'} style={{ '--tile': tileOf(id), ...(size ? { '--s': `${size}px` } : {}) }} aria-hidden="true">
            {letter}
        </span>
    );
}
