# A stand-in for Dexter-1's server, by Dexter's own messages (its tests/interfaces/protocol_fakes.py): every instruction
# is answered with one press in the middle of the view. `model.py PORT`, in the environment of Dexter's client.
import sys

from vla_protocol import (
    ActionsMessage,
    CombineRule,
    CombineRuleName,
    ImageSchedule,
    MessageType,
    ObsAckMessage,
    ObsMessage,
    PlayNumbers,
    ServerConfigMessage,
    SessionMessage,
    SignalMessage,
    StepStatus,
    ViewMessage,
    ViewSetMessage,
    WarmupMessage,
    decode,
    encode,
)
from websockets.exceptions import ConnectionClosed
from websockets.sync.server import serve

CONFIG = ServerConfigMessage(
    30,
    ImageSchedule(request_stride=4, images_per_request=1, image_stride=1, image_on_every_capture=True),
    PlayNumbers(button_threshold=0.5, cursor_deadzone=0.001, scroll_threshold=0.05, scroll_gain=1.0),
    CombineRule(CombineRuleName.PLAY_STEPS, {}),
)
# X, Y, the left button, the right one, the wheel: there, down, up.
MIDDLE, DOWN = (0.5, 0.5, 0.0, 0.0, 0.0), (0.5, 0.5, 1.0, 0.0, 0.0)
PRESS = (MIDDLE,) * 4 + (DOWN,) * 3 + (MIDDLE,) * 6


def answer(client):
    asked = False

    def send(message):
        client.send(encode(message))

    try:
        decode(client.recv())
        send(CONFIG)
        for data in client:
            said = decode(data)
            if isinstance(said, ViewMessage):
                send(ViewSetMessage(said.wanted))
            elif isinstance(said, WarmupMessage):
                send(SignalMessage(MessageType.WARMUP_DONE))
            elif isinstance(said, SessionMessage) and said.type is MessageType.SESSION_BEGIN:
                asked = True
                send(SessionMessage(MessageType.SESSION_READY, said.session_id))
            elif isinstance(said, SessionMessage) and said.type is MessageType.SESSION_END:
                send(SessionMessage(MessageType.SESSION_ENDED, said.session_id))
            elif isinstance(said, ObsMessage):
                send(ObsAckMessage(said.session_id, said.frame_id))
                if asked and said.jpeg is not None:
                    asked = False
                    begins = said.frame_id + 2
                    send(ActionsMessage(said.session_id, PRESS, begins, said.frame_id, 5.0, StepStatus.NONE))
    except ConnectionClosed:
        pass


with serve(answer, "127.0.0.1", int(sys.argv[1]), compression=None, max_size=None) as server:
    server.serve_forever()
