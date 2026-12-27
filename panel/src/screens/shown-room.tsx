// The place of what was shown in the chat (docs/plans/show-in-chat.md, section 6), on the filter «Из чата» itself:
// «Занято 1,2 из 2 ГБ». Whoever runs the hub opens the choice by a press; a smaller size says first how much will go.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type ShownRoomView } from '../api';
import { noteTalkChange } from '../chat/state';
import { tr } from '../i18n';
import { KChevron } from '../kit/icons';
import { sizeWords } from '../kit/file-thumb';
import { Button, ChoiceCard, Choices } from '../kit/parts';
import { Sheet } from '../ui/sheet';

const GB = 1024 ** 3;

export function ShownRoom({ version }: { version: number }) {
    const t = tr.results;
    const [room, setRoom] = useState<ShownRoomView | null>(null);
    const [open, setOpen] = useState(false);
    useEffect(() => {
        const stop = new AbortController();
        api.shownRoom(stop.signal)
            .then((found) => !stop.signal.aborted && setRoom(found))
            // A hub on a speaker keeps no copies and says nothing of their place.
            .catch(() => !stop.signal.aborted && setRoom(null));
        return () => stop.abort();
    }, [version]);
    if (!room) return null;
    const words = t.room(sizeWords(room.bytes), sizeWords(room.gb * GB));
    if (!room.change) return <p class="k-rs-room">{words}</p>;
    return (
        <>
            <button type="button" class="k-rs-room" aria-haspopup="dialog" onClick={() => setOpen(true)}>
                {words}
                <KChevron size={14} />
            </button>
            {open && <RoomSheet room={room} onRoom={setRoom} onClose={() => setOpen(false)} />}
        </>
    );
}

function RoomSheet({ room, onRoom, onClose }: { room: ShownRoomView; onRoom: (room: ShownRoomView) => void; onClose: () => void }) {
    const t = tr.results;
    const [chosen, setChosen] = useState(room.gb);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const goes = room.sizes.find((size) => size.gb === chosen)?.goes ?? 0;
    const save = () => {
        setBusy(true);
        setProblem(null);
        api.setShownRoom(chosen)
            .then((next) => {
                onRoom(next);
                noteTalkChange('talk.changed');
                onClose();
            })
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <Sheet
            title={t.roomTitle}
            onClose={onClose}
            footer={
                chosen !== room.gb && (
                    <Button kind="dark" busy={busy} onClick={save}>
                        {goes > 0 ? t.roomLess(sizeWords(goes)) : tr.chat.save}
                    </Button>
                )
            }
        >
            <p>{t.roomAbout}</p>
            <Choices label={t.roomTitle}>
                {room.sizes.map(({ gb, goes: gone }) => (
                    <ChoiceCard key={gb} selected={gb === chosen} title={sizeWords(gb * GB)} sub={gone > 0 ? t.roomGoes(sizeWords(gone)) : undefined} onClick={() => setChosen(gb)} />
                ))}
            </Choices>
            {problem && <p role="alert">{problem}</p>}
        </Sheet>
    );
}
