- **`loxli config pull`, `sync`, `merge`, `push` and `download`** read the program the Miniserver runs after a
  firmware update. A new firmware saves the program on its first start as a bare `sps_*.LoxCC` and runs that
  file; loxli only looked at the ZIPs and took the program from before the update for the live one.
