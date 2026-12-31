// Which of two versions is newer. Without DOM: panel-check takes it as it is.

/**
 * Whether a version is at least another one, by semver: 0.42.0 comes after 0.42.0-beta.1. One that does not read as a
 * version is not.
 */
export function notOlder(version: string, than: string): boolean {
    const read = (text: string) => /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?(?:\+.*)?$/.exec(text.trim());
    const [mine, asked] = [read(version), read(than)];
    if (!mine || !asked) return false;
    for (const at of [1, 2, 3]) {
        const ahead = Number(mine[at]) - Number(asked[at]);
        if (ahead !== 0) return ahead > 0;
    }
    if (!mine[4] || !asked[4]) return !mine[4];
    return mine[4].localeCompare(asked[4], 'en', { numeric: true }) >= 0;
}
