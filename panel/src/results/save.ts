// «Сохранить» a result (docs/plans/task-threads.md, section 6): on a computer a copy goes to the home's «Документы», on
// a phone the file goes to the phone itself.

import { api, fetchResultFile, type ResultView } from '../api';
import { onPhone } from '../chat/state';
import { tr } from '../i18n';
import { inPhoneApp } from '../phone-app';
import { giveFile } from '../ui/give-file';

/** What to say once it is saved; null: the phone's own window said it. */
export async function saveResult({ id, version }: ResultView): Promise<string | null> {
    if (onPhone() || inPhoneApp()) return giveFile(`result/${id}/${version}`, () => fetchResultFile(id, version));
    const { name } = await api.resultSave(id, version);
    return tr.results.saved(name);
}
