// «Вид» and «Язык» (docs/plans/simpler-hub.md, decision 19): two pages. «Вид» holds the theme with light and dark (the
// switch of the former account menu, H2), the desk and the first steps again; «Язык» the panel's and the home's.

import { Language, LookSections } from '../settings';
import { SetPage } from './page';

export function LookSetPage() {
    return (
        <SetPage id="look">
            <LookSections />
        </SetPage>
    );
}

export function LanguageSetPage() {
    return (
        <SetPage id="language">
            <Language />
        </SetPage>
    );
}
