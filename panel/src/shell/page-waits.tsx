// A page of an app that is still on its way (docs/plans/app-places.md): a quiet turning mark in the middle of its place.
// The same one while the app itself comes (app-rows.tsx) and while its page loads (frame/host.tsx).

import { tr } from '../i18n';

export function PageWaits() {
    return (
        <div class="k-page-comes" role="status" aria-label={tr.appPlaces.pageComes}>
            <span class="k-spinner" aria-hidden="true" />
        </div>
    );
}
