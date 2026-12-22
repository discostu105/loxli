- **`loxli firewall`** shows the Miniserver's application firewall (firmware 17.3.12.11 or newer): requests and failed
  logins per channel, the clients it knows and which of them it slows down or blocks
  - `loxli firewall unblock <address>` or `--all` lifts a block and `loxli firewall end-lockdown` ends a lockdown, after
    asking you. `end-lockdown` is not tested on a Miniserver yet
