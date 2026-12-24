// The button of a card in the catalog (docs/plans/app-windows.md, stage 4). A quiet app goes in from its card at once;
// anything with something to tell first opens its page, where the press is the «yes». While it goes the button says how
// far it is and opens the page; what did not go in says why under the card.

import type { CatalogEntry } from '../api';
import { inOneLine } from '../apppage/text';
import { rightNames } from '../bus/rights';
import { language, tr } from '../i18n';
import { KCheck } from '../kit/icons';
import { Button, type ButtonKind } from '../kit/parts';
import { NoteLine, PackageActions, canManage, isBlocked, isInstalled } from '../screens/catalog';
import { usePanel } from '../shell/context';
import { appPageOf } from '../shell/sections';
import { wordOf } from './called';
import { UpdateHub } from './newer';
import { BIG_MB, downloadMb, preparedFrom, runsCode } from './plan';
import { type Run, failNote, failTitle, forgetRun, startInstall, startUpdate } from './runs';

/** Nothing to tell before the press: it asks for nothing, downloads little and brings nothing with it. */
const quiet = (entry: CatalogEntry): boolean =>
    runsCode(entry) && !entry.own && !entry.companions?.length && !wordOf(entry) && !rightNames(entry.permissions ?? []) && downloadMb(entry) < BIG_MB;

/** «Подключено ✓», «Добавлено ✓»: the end of something done. */
export function Done({ text }: { text: string }) {
    return (
        <span class="k-apps-done">
            <KCheck size={14} />
            {text}
        </span>
    );
}

export function CardButton({
    entry,
    run,
    actions,
    kind = 'plain',
    onOpen,
    onChanged,
}: {
    entry: CatalogEntry;
    run: Run | null;
    actions: PackageActions;
    kind?: Extract<ButtonKind, 'plain' | 'dark' | 'outline'>;
    /** Opens its page over the catalog. */
    onOpen: (id: string) => void;
    onChanged: () => void;
}) {
    const panel = usePanel();
    const t = tr.magicplace;
    const { id, title } = entry;
    // A set is added, not installed (docs/plans/connections.md, decision 11): «Добавить», then «Добавлено ✓».
    const set = entry.kind === 'set';
    const manage = canManage(entry.kind);
    const open = () => onOpen(id);
    if (run?.state === 'run')
        return (
            <Button kind={kind === 'dark' ? 'outline' : kind} onClick={open}>
                {tr.appPage.cardGoing(run.percent)}
            </Button>
        );
    const failed = run?.state === 'failed';
    if (manage && entry.state === 'update')
        return (
            <Button kind={kind} onClick={failed ? open : () => startUpdate({ entry, on: entry.on !== false, onChanged })}>
                {t.update}
            </Button>
        );
    if (isInstalled(entry) || (run?.installed && !failed)) {
        if (set) return <Done text={t.added} />;
        const busy = actions.busy[id];
        const turnOn = () => {
            // What the last run came to stands under the card: this press has its own answer.
            if (run) forgetRun(run.key);
            void actions.switchOn(entry);
        };
        // Installed and switched off: it has neither a window nor a widget yet.
        if (entry.on === false && manage)
            return (
                <Button kind={kind} busy={busy === 'on'} disabled={!!busy} onClick={turnOn}>
                    {t.switchOn}
                </Button>
            );
        const own = appPageOf(id);
        return (
            <Button kind={kind} onClick={own ? () => panel.go(own.id) : open}>
                {t.open}
            </Button>
        );
    }
    if (isBlocked(entry)) return <UpdateHub needs={entry.needsGateway} kind={kind} />;
    if (!manage) return null;
    const label = set ? undefined : entry.kind === 'character' ? tr.apps.installCharacter(title) : tr.apps.installNamed(title);
    const install = () => (failed || !quiet(entry) ? open() : void startInstall({ prepared: preparedFrom(entry, [], null), onChanged }));
    return (
        <Button kind={kind} aria-label={label} onClick={install}>
            {set ? t.add : t.install}
        </Button>
    );
}

/** Under a card: what came of the last press, and why it did not go in. */
export function CardSaid({ entry, run, actions }: { entry: CatalogEntry; run: Run | null; actions: PackageActions }) {
    const t = tr.appPage;
    if (run?.state !== 'failed') return <NoteLine note={actions.notes[entry.id]} />;
    return <NoteLine note={{ error: inOneLine([failTitle(run), failNote(run)], language()) }} />;
}
