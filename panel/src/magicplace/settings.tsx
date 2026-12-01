// Настройки каталога (шестерёнка рядом с поиском, docs/plans/magicplace.md): когда каталог читался и «Проверить сейчас»,
// «Свои источники» — свой репозиторий приложений по ссылке (только администратор; оттуда ставятся персонажи и темы, без
// кода, с пометкой «не проверен») — и «Не загружать каталог». Неофициальных лент по умолчанию нет: их добавляют здесь.
// Laid out with the kit (docs/plans/one-interface.md, stage 5).

import { useState } from 'preact/hooks';

import { api, can, problemOf, sessionStore } from '../api';
import { tr } from '../i18n';
import { Button, Note, Toggle } from '../kit/parts';
import { CatalogState, OwnSources } from '../screens/catalog';
import { timeAgo } from '../time';
import { Sheet, SkeletonRows, WinRow, WinSection } from '../ui/sheet';

const isAdmin = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

export function StoreSettings({ catalog, onClose }: { catalog: CatalogState; onClose: () => void }) {
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const view = catalog.view;

    const setCatalogOn = async (on: boolean) => {
        setBusy(true);
        setError(null);
        try {
            catalog.setView(await api.setPackagesCatalog(on));
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(false);
        }
    };

    return (
        <Sheet title={tr.apps.catalogSettings} about={tr.apps.settingsAbout} onClose={onClose}>
            {!view && !catalog.absent && !catalog.error && <SkeletonRows rows={2} />}
            {view?.configured && view.enabled && (
                <WinSection group>
                    <WinRow title={tr.apps.catalogChecked} sub={view.fetchedAt ? tr.magicplace.checkedAgo(timeAgo(view.fetchedAt)) : undefined}>
                        <Button size="sm" busy={catalog.refreshing} onClick={() => void catalog.reload(true)}>
                            {catalog.refreshing ? tr.magicplace.checking : tr.magicplace.checkNow}
                        </Button>
                    </WinRow>
                </WinSection>
            )}
            {isAdmin() && view?.configured && view.enabled && <OwnSources view={view} onView={catalog.setView} />}
            {view?.configured && can('settings.edit') && (
                <WinSection group>
                    <WinRow title={tr.catalog.noCatalogTitle} sub={tr.catalog.noCatalogNote}>
                        <Toggle checked={!view.enabled} label={tr.catalog.noCatalogTitle} busy={busy} onChange={(off) => void setCatalogOn(!off)} />
                    </WinRow>
                </WinSection>
            )}
            {error && <Note tone="danger">{error}</Note>}
        </Sheet>
    );
}
