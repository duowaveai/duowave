// A result's pictures for an `<img>` (ui/blob.ts): the gateway's small one of a version, and its file as it is.

import { fetchResultBytes, fetchResultSmall, type ResultView } from '../api';
import { useBlob } from '../ui/blob';

/** A version of a result, and when it was made: a run writes its own version anew, and that is another picture. */
type Of = Pick<ResultView, 'id' | 'at'> | null;

/** The gateway's small picture of a version, `size` px at its longer side; `of` null: nothing is asked. */
export const useSmallPicture = (of: Of, version: number, size: number) =>
    useBlob(of && `s/${of.id}/${version}/${of.at}/${size}`, () => fetchResultSmall(of!.id, version, size, of!.at));

/** A version's file as it is. */
export const useWholePicture = (of: Of, version: number) => useBlob(of && `b/${of.id}/${version}/${of.at}`, () => fetchResultBytes(of!.id, version));
