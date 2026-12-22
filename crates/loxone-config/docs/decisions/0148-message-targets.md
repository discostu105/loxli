# D148: Message targets from source, and a removal that leaves no reference

Status: accepted (2026-12-22), amends [D51](0051-push-notifications.md)

## Context

With D51 a source said what a push notification says and who gets it, but the notification itself had to exist. The
other targets of the *Messages* folder (mail, log file, tracker, system message, phone call) could not be used from
source at all.

A removed block left references behind (#495): rights on it, and its UUID in the lists of central blocks and alarms.
With notifications created and removed from source, that would happen more often.

## Decision

- **Five targets are declared like an operating mode:** `Notification`, `Tracker`, `Mailer`, `Logger` and `CSysM`. A new
  one goes to the end of the *Messages* folder in the shape a save gives it. Names follow the panes, `Severity:` is a
  word.
- **A new `Mailer` is a LOXONE Cloud Mailer.** One with a server of its own holds a password, which does not belong in a
  source file. It can be adopted: the server and the password stay in the config, and neither the source nor the lock
  shows them.
- **A `Caller` stays an extern.** It brings ten key inputs of its own, and every project has seven.
- **`OutputRefLM` sends to all six.** The type of the target picks the attribute that names it. Only a notification has
  `NL="1"`.
- **Bulk adopt leaves targets in the config**, as it does rooms and modes. `adopt --uuid` takes one over.
- **A removal takes the references along**, as deleting the block in Loxone Config does: `<PRM>` of users and groups,
  `rec=` of central blocks, `Objects=` of alarms.
- **A target still in use is not removed.** Loxone Config would keep the page object without a target, and the message
  would be lost without a word. The compile names the objects that still send to it.
- **The drift fingerprint v21 compares the new settings**, and the messages in the `<IoData>` of an input, an output or a
  block. It had not been released. It has a tag of its own, unlike v14 to v20: with a shared one, the first setting only
  v21 compares would read as in sync.

## Not decided

- The messages an input or a block sends by itself (its own `<LoggerMailer>`). An `OutputRefLM` does the same with a
  wire.
- The app's entry of a tracker. No catalogue with one made from an object of its own was at hand, so a push reports it.
- `Caller` settings and the SIA DC-09 receiver.

## Evidence

Oracle session 129 ([oracle-sessions.md](../oracle-sessions.md)), *Message targets* in
[loxone-format.md](../loxone-format.md), `tests/messages.rs`.
