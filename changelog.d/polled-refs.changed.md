- **`loxl compile`** draws the `InputRef` an HTTP command or a Modbus sensor needs before the Miniserver reads it. A plain
  wire from such an input is now enough: `warm = GreaterEqual(In1: vorlauf.Q, In2: 45)`. A project where the input
  stayed 0 gets the `InputRef` on the next compile. No other project changes
- **`InputRef(mirrors: …)`** also takes a digital Modbus sensor (`ModbusSensor`)
