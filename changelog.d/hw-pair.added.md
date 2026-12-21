- **`loxli hw pair <serial>`** pairs a new Tree or Air device with a name, a room and whatever else the device
  offers. **`loxli hw replace <old> <new>`** puts a new device in the place of a paired one. Both follow the Loxone
  App and are untested on a Miniserver.
- **`loxli hw search`** names each device's capabilities (`81 (place, autoconfig, room)`) and also searches the other
  technologies the Miniserver offers, which is untested
- **`loxli config push`** names a device that was paired but is missing in the program, also when the change belongs to
  its Air base or Tree extension
