- **`loxli web`, `loxli logic`, `loxli hw replace`: put a new Intercom or 1-Wire device in the place of a broken one.**
  Its number is part of the program, so **Replace it** on the page of the device asks for the new number and changes the
  draft. In the source it is `door.MAC = "50:4F:94:00:00:01"`, `door.Addr` and `pool.ROMID`. loxli checks the number.
  `loxli hw replace` prints the lines to write. Not tried on a Miniserver yet.
