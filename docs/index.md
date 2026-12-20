---
title: Home
layout: default
nav_order: 1
---

# loxli

loxli is an independent, open-source tool for an existing Loxone installation. Use it to control lights and blinds, read live values, and trace the logic behind a control. Run it from a script, open the terminal dashboard, or use the web interface.

[Try the web demo](https://loxli-demo.onrender.com/){: .btn .btn-primary }
[Try the terminal demo](https://loxli-demo.onrender.com/tui/){: .btn }
[Install and connect]({{ '/getting-started.html' | relative_url }}){: .btn }

Both demos run loxli with a simulated house. They don't connect to your Miniserver or require Loxone credentials. The web demo is read-only. The terminal demo works best with a keyboard. The demo server may take a moment to start after being idle.

## Where loxli fits

loxli runs on your computer or a server you manage and connects directly to your Miniserver. For a real installation you need network access and a Loxone account with the appropriate permissions. Your Miniserver still runs the house logic.

loxli isn't an official Loxone product, a cloud service, or a replacement for the Miniserver. It complements the Loxone app and Loxone Config with scripting, diagnostics, and a Git workflow for selected logic. It doesn't replace Loxone Config for setting up the whole installation.

Not every installation has been tested. Start with read-only commands and back up your configuration before making changes.

## What you can do

| Task | Where to start |
|:---|:---|
| Find controls by name, read their state, and operate lights, blinds, or heating from a script. | [Command reference]({{ '/commands/' | relative_url }}) |
| Browse rooms, watch live events and energy flow, or see what drives a control. | [Terminal UI]({{ '/guides/tui.html' | relative_url }}) |
| Inspect rooms, events, and the logic behind a control in a browser. | [Web UI]({{ '/guides/web.html' | relative_url }}) |
| Save Miniserver configuration to Git and see what changed. | [Config versioning]({{ '/guides/config-versioning.html' | relative_url }}) |
| Write selected logic as `.loxl` text and review it before deployment. | [Config as code]({{ '/guides/config-as-code.html' | relative_url }}) |
| Use JSON output in scripts, connect an MCP client, or export telemetry. | [AI agent integration]({{ '/guides/ai-agents.html' | relative_url }}) · [OpenTelemetry]({{ '/guides/opentelemetry.html' | relative_url }}) |

### Switching a light is not changing a rule

A command to turn on a light asks the Miniserver to switch it once. Changing when that light responds to movement means editing the configuration. You can review the change first. The Miniserver only runs the new rule after it loads the updated configuration.

[How the components fit together]({{ '/architecture.html' | relative_url }}) explains what runs in loxli and what runs on the Miniserver.

## First commands

After [installing and connecting]({{ '/getting-started.html' | relative_url }}), try these read-only commands:

```sh
loxli status
loxli ls
loxli energy flow
```

With no Miniserver, run `loxli tui --demo` locally or use either browser demo above.
