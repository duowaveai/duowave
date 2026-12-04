// «Связать заново» (issue #11): the station's panel password and name, in «Дом»'s sheet and in the station window's
// refusal card alike.

import { tr } from '../i18n';
import { Field, Input } from '../kit/parts';

/** Пароль администратора пульта колонки и имя в нём (если людей несколько): компьютер войдёт один раз и возьмёт ключ пары. */
export function RelinkFields({
    name,
    password,
    onName,
    onPassword,
}: {
    name: string;
    password: string;
    onName: (name: string) => void;
    onPassword: (password: string) => void;
}) {
    const t = tr.placement;
    return (
        <>
            <Field label={t.panelPassword} note={t.panelPasswordHint}>
                {(id) => (
                    <Input id={id} type="password" value={password} autocomplete="off" data-autofocus onInput={(event) => onPassword(event.currentTarget.value)} />
                )}
            </Field>
            <Field label={t.nameInPanel} note={t.nameHint}>
                {(id) => <Input id={id} value={name} autocomplete="off" spellcheck={false} onInput={(event) => onName(event.currentTarget.value)} />}
            </Field>
        </>
    );
}
