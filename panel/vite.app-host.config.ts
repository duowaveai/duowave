import { readFileSync, readdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { defineConfig, type Plugin } from 'vite';
import preact from '@preact/preset-vite';

// The window of a package for a program of its own (src/app-host): static files that such a program keeps in its tree and
// gives as they are, `frame.html` with what it loads and `host.js` with `mountPackage` for the program's pages.
//
//     APP_HOST_OUT=<the program>/ui/frame pnpm --filter panel exec vite build -c vite.app-host.config.ts
//
// The names have no hashes: the files lie in another repository, and a program on this computer asks for them anew by
// their ETag.

const here = dirname(fileURLToPath(import.meta.url));

// The window takes the SDK by the import map of its page, out of public/sdk/.
const sdkShims: Plugin = {
    name: 'app-host-sdk',
    generateBundle() {
        const folder = resolve(here, 'public/sdk');
        for (const name of readdirSync(folder)) this.emitFile({ type: 'asset', fileName: `sdk/${name}`, source: readFileSync(resolve(folder, name)) });
    },
};

// Fonts are woff2 only, as in the panel (vite.config.ts).
const WOFF_FALLBACK = /,\s*url\([^)]*\.woff['"]?\s*\)\s*format\(\s*['"]?woff['"]?\s*\)/g;
const woff2Only: Plugin = {
    name: 'woff2-only',
    enforce: 'pre',
    transform(code, id) {
        if (!id.split('?')[0].endsWith('.css')) return null;
        const trimmed = code.replace(WOFF_FALLBACK, '');
        return trimmed === code ? null : { code: trimmed, map: null };
    },
};

// The 3D view of the SDK is `null` in such a program (src/app-host/frame.tsx), and its engine, 600 KB, is left out.
const ENGINE = '\0no-3d-engine';
const no3d: Plugin = {
    name: 'app-host-no-3d',
    enforce: 'pre',
    resolveId: (id) => (id.endsWith('/model3d-engine') ? ENGINE : null),
    load: (id) => (id === ENGINE ? 'export const mountModel = () => { throw new Error("no 3D here"); };' : null),
};

// The words of the whole panel come along with its parts, a megabyte of them in two languages. The window says a few of its
// own: these sections stay, the rest are empty, and the build stops when a part of the window uses one that is not here.
const WORDS = ['cards', 'core', 'frame', 'kit', 'media', 'sdk', 'ui'];
const used = new Map<string, string>();
const fewWords: Plugin = {
    name: 'app-host-few-words',
    enforce: 'pre',
    load(id) {
        const section = /\/i18n\/locales\/\w+\/(\w+)\.ts$/.exec(id)?.[1];
        return section && section !== 'index' && !WORDS.includes(section) ? 'export default {};' : null;
    },
    transform(code, id) {
        if (/\/src\/.*\.tsx?$/.test(id) && !id.includes('/src/i18n/')) for (const [, section] of code.matchAll(/\btr\.(\w+)/g)) used.set(section, id);
        return null;
    },
    buildEnd() {
        for (const [section, id] of used) if (!WORDS.includes(section)) this.error(`${id} says tr.${section}: add it to WORDS`);
    },
};

export default defineConfig({
    root: resolve(here, 'app-host'),
    base: './',
    publicDir: false,
    plugins: [preact(), sdkShims, woff2Only, no3d, fewWords],
    build: {
        outDir: process.env.APP_HOST_OUT ?? resolve(here, 'dist-app-host'),
        emptyOutDir: true,
        target: 'es2022',
        modulePreload: { polyfill: false },
        rollupOptions: {
            input: { frame: resolve(here, 'app-host/frame.html'), host: resolve(here, 'src/app-host/host.ts') },
            // `host.js` is loaded by its name: what it exports stays exported.
            preserveEntrySignatures: 'strict',
            output: { entryFileNames: '[name].js', chunkFileNames: 'assets/[name].js', assetFileNames: 'assets/[name][extname]' },
        },
    },
});
