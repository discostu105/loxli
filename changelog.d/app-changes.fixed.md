- **`loxl compile`** gives a new `DayTimer` and a new room controller their days, on all day, as Loxone Config does. Until
  now they had none, and setting times in the app may have restarted the Miniserver. A timer from an earlier version gets
  the days with your next push and stays off until you set times
- **`loxli config push`** drops loxli's cached list of controls, so `loxli get` and `loxli ls` see new blocks at once
- **`loxli config push`** keeps names, rooms and ratings from the app in the app's list of controls. The app showed the
  old ones again after a merge and a push
