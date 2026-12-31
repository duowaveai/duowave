// A speaker's room on its page, under «Своё на этом устройстве» (docs/plans/home-and-devices.md, «Комнаты», stage 2;
// docs/plans/one-interface.md, stage 8): rooms differ only by Alice's mode, the answer's volume and who answers there;
// memory, people and apps are the home's. The centre keeps them (`/api/v1/rooms`); «Как на всех устройствах» takes
// the room's own back.

import { useState } from 'preact/hooks';

import { api, can, problemOf } from '../api';
import type { CharactersView, HomeRoom, PanelMode } from '../api';
import { tr } from '../i18n';
import { ControlRow, Done } from '../kit/areas/set-home';
import { KCharacter, KUser } from '../kit/icons';
import { Button, Note, Row, Segments, Select, Tile } from '../kit/parts';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { Sheet } from '../ui/sheet';

export interface Room {
    /** What the room has of its own; null — still read. */
    room: HomeRoom | null;
    characters: CharactersView | null;
    busy: boolean;
    note: { ok: boolean; text: string } | null;
    /** `reconnects` — the speaker of the room reconnects after it (the mode): said so. */
    save: (change: Partial<Record<keyof HomeRoom, unknown>>, reconnects?: boolean) => Promise<void>;
}

/** The room of a speaker (`device`): read with the page and on the gateway's news. */
export function useRoom(device: string | undefined): Room {
    const panel = usePanel();
    const [room, setRoom] = useState<HomeRoom | null>(null);
    const [characters, setCharacters] = useState<CharactersView | null>(null);
    const [note, setNote] = useState<{ ok: boolean; text: string } | null>(null);
    const [busy, setBusy] = useState(false);
    usePoll({
        on: !!device && can('station.view'),
        deps: [device],
        version: panel.version,
        read: (signal) =>
            Promise.all([api.homeRooms(signal), api.characters()]).then(
                ([rooms, list]) => {
                    if (signal.aborted) return;
                    setRoom(rooms.rooms[device ?? ''] ?? {});
                    setCharacters(list);
                },
                (e) => !signal.aborted && setNote({ ok: false, text: problemOf(e) }),
            ),
    });
    const save = async (change: Partial<Record<keyof HomeRoom, unknown>>, reconnects = false): Promise<void> => {
        if (!device) return;
        setBusy(true);
        setNote(null);
        try {
            const answer = await api.setHomeRoom(device, change);
            setRoom({ mode: answer.mode, volume: answer.volume, character: answer.character });
            setNote({ ok: true, text: reconnects ? tr.devices.roomSaved : tr.setHome.volumeSaved });
        } catch (e) {
            setNote({ ok: false, text: problemOf(e) });
        } finally {
            setBusy(false);
        }
    };
    return { room, characters, busy, note, save };
}

/** Who answers in the rooms of all speakers at once (the scheme of the home): what each has of its own, and the characters. */
export interface Rooms {
    rooms: Record<string, HomeRoom>;
    characters: CharactersView;
}

export function useRooms(on: boolean): Rooms | null {
    const panel = usePanel();
    const [view, setView] = useState<Rooms | null>(null);
    usePoll({
        on: on && can('station.view'),
        every: 30_000,
        version: panel.version,
        read: (signal) =>
            Promise.all([api.homeRooms(signal), api.characters()]).then(
                ([{ rooms }, characters]) => {
                    if (!signal.aborted) setView({ rooms, characters });
                },
                () => undefined,
            ),
    });
    return view;
}

const MODES: PanelMode[] = ['relay', 'gateway', 'own'];

/** The three modes by the board's words: «Алиса · Вместе · Ваш ИИ». */
export const modeWord = (mode: PanelMode): string => ({ relay: tr.setHome.modeRelay, gateway: tr.setHome.modeGateway, own: tr.setHome.modeOwn })[mode];

/**
 * «Кто отвечает» of a speaker that hears for the hub: the mode of its room. The marked one is the room's own, else the
 * home's (`home`); «Как на всех устройствах» takes the room's own back. The speaker reconnects in the new mode.
 */
export function RoomModeRow({ room, home }: { room: Room; home: PanelMode | undefined }) {
    const t = tr.setHome;
    const edit = can('settings.edit');
    const own = room.room?.mode ?? null;
    const shown = own ?? home ?? 'gateway';
    return (
        <ControlRow icon={<Tile><KUser size={16} /></Tile>} title={t.whoAnswers} sub={own ? t.modeOwnRoom : t.modeAsHome}>
            <Segments<PanelMode>
                role="group"
                label={t.whoAnswers}
                value={shown}
                items={MODES.map((mode) => ({ id: mode, label: modeWord(mode), disabled: !edit || room.busy || !room.room }))}
                onChange={(mode) => mode !== own && void room.save({ mode }, true)}
            />
            {own && edit && (
                <Button kind="ghost" size="sm" disabled={room.busy} onClick={() => void room.save({ mode: null }, true)}>
                    {tr.devices.roomModeHome}
                </Button>
            )}
        </ControlRow>
    );
}

/** «Персонаж» of the room: the home's one, or another character here; the voice and the memory stay the home's. */
export function RoomCharacterRow({ room }: { room: Room }) {
    const t = tr.devices;
    const edit = can('settings.edit');
    const activeId = room.characters?.active?.id;
    const home = room.characters?.characters.find((character) => character.id === activeId)?.title;
    return (
        <ControlRow icon={<Tile><KCharacter size={16} /></Tile>} title={tr.setHome.characterRow} sub={t.roomWhoAbout}>
            <Select
                aria-label={t.roomWho}
                disabled={!edit || room.busy || !room.room}
                value={room.room?.character ?? ''}
                onChange={(event) => void room.save({ character: (event.currentTarget as HTMLSelectElement).value || null })}
            >
                <option value="">{home ? t.roomWhoHome(home) : t.roomWhoHomePlain}</option>
                {(room.characters?.characters ?? []).map((character) => (
                    <option key={character.id} value={character.id}>
                        {character.title}
                    </option>
                ))}
            </Select>
        </ControlRow>
    );
}

/** «Громкость ответа» of the room: as in the whole home, or 0–10 of its own, in a window. */
export function RoomVolumeRow({ room }: { room: Room }) {
    const t = tr.setHome;
    const [open, setOpen] = useState(false);
    const level = room.room?.volume;
    return (
        <>
            <Row title={t.volumeRow} value={room.room ? (level == null ? t.volumeHome : t.volumeOf(level)) : undefined} onClick={() => setOpen(true)} />
            {open && <VolumeWindow room={room} onClose={() => setOpen(false)} />}
        </>
    );
}

function VolumeWindow({ room, onClose }: { room: Room; onClose: () => void }) {
    const t = tr.setHome;
    const edit = can('settings.edit');
    const saved = room.room?.volume;
    /** The level while the slider moves; saved when it is let go. */
    const [moving, setMoving] = useState<number | null>(null);
    const level = moving ?? saved ?? 5;
    return (
        <Sheet title={t.volumeRow} about={t.volumeLead} onClose={onClose}>
            <div class="k-group">
                <Row title={saved == null && moving === null ? t.volumeHome : t.volumeOf(level)} />
                <div class="k-set-home-block">
                    <input
                        type="range"
                        class="k-set-home-range"
                        min={0}
                        max={10}
                        step={1}
                        value={level}
                        aria-label={t.volumeLabel}
                        aria-valuetext={t.volumeOf(level)}
                        disabled={!edit || room.busy || !room.room}
                        data-autofocus
                        onInput={(event) => setMoving(Number((event.currentTarget as HTMLInputElement).value))}
                        onChange={(event) => {
                            const next = Number((event.currentTarget as HTMLInputElement).value);
                            void room.save({ volume: next }).then(() => setMoving(null));
                        }}
                    />
                </div>
            </div>
            {saved != null && edit && (
                <div>
                    <Button disabled={room.busy} onClick={() => void room.save({ volume: null })}>
                        {tr.devices.roomModeHome}
                    </Button>
                </div>
            )}
            <RoomNote room={room} />
        </Sheet>
    );
}

/** What the last change of the room ended with. */
export function RoomNote({ room }: { room: Room }) {
    if (!room.note) return null;
    return room.note.ok ? <Done>{room.note.text}</Done> : <Note tone="danger">{room.note.text}</Note>;
}
