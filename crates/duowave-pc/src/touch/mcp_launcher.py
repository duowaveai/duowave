# «Управление экраном»'s launcher of Dexter's MCP (session.rs, `Session::open`; docs/plans/touch-ux.md, «A»): DuoWave's
# own windows stay out of Dexter's frames, then the MCP runs as `python -m dexter_mcp` would. Dexter's Mac adapter can
# leave one application out of its ScreenCaptureKit filter (`MacAdapter(hidden_app_pid=…)`), but its MCP builds the
# adapter without it: here the adapter's default becomes DuoWave's process, given in DUOWAVE_HIDDEN_PID. So the pill,
# the border and the layer never reach the planner, which can neither read nor press them. A file of its own, as the
# server's launcher.py.
import os
import runpy
import sys

_pid = os.environ.get("DUOWAVE_HIDDEN_PID", "")
if sys.platform == "darwin" and _pid.isdigit():
    import dexter_adapter_mac

    _init = dexter_adapter_mac.MacAdapter.__init__

    def _hiding(self, hidden_app_pid=None):
        _init(self, int(_pid) if hidden_app_pid is None else hidden_app_pid)

    dexter_adapter_mac.MacAdapter.__init__ = _hiding

sys.argv[0] = "dexter_mcp"
runpy.run_module("dexter_mcp", run_name="__main__", alter_sys=True)
