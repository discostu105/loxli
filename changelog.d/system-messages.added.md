- **`loxli messages`** lists the Miniserver's open system messages (device offline, serial number differs, update
  ready, …), with severity, room and local time; `--all` adds confirmed and past ones
  - `loxli messages confirm <message>` confirms one after asking you. Any other action, such as "Stop monitoring this
    device", needs `loxli messages run` with its ID. `run` is not tested on a Miniserver yet
  - `loxli status` and `loxli health` show the number of open messages and the worst severity
  - MCP: `list_messages`, and `confirm_message` after you agree in the client
  - OpenTelemetry: the gauge `loxone.system.messages`, by severity
