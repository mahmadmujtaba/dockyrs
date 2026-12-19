# dockyrs — CLI & Scripting API

The `dockyrs` binary exposes dock control from the command line. Every command
is a short-lived invocation; the long-lived dock is started with `--dock`
(holds the single-instance lock, R-5).

## Global options

| Option | Effect |
|---|---|
| `--config <path>` | Use a specific config file instead of the per-OS default. |
| `--json` | Emit a machine-readable JSON snapshot of the dock state (scripting API). |
| `--version`, `-V` | Print the version, commit and target, e.g. `dockyrs 0.1.0 (a1b2c3d, 2025-01-01, x86_64-unknown-linux-gnu)`. |

## Apps (C-1)

```sh
dockyrs --launcher [query]      # search/list installed apps
dockyrs --launch <id-or-name>   # launch an app (enforces the 500ms budget)
dockyrs --inspect               # print backend capabilities, apps, windows, workspaces, tray
```

## Pinned apps (C-2)

```sh
dockyrs --pin <id-or-name>
dockyrs --unpin <id-or-name>
dockyrs --move-pinned <id-or-name> <index>
dockyrs --pinned
dockyrs --drag <id-or-name> <to-index>   # simulate a drag reorder (C-9)
```

## Windows & previews (C-3, C-6, C-7, N-2, N-3, N-4)

```sh
dockyrs --windows [app]         # expose all windows of an app
dockyrs --previews [app]        # hover -> 250ms -> build previews with thumbnails
dockyrs --switcher              # open the app switcher, cycle, confirm -> focus
```

## Workspaces (N-1)

```sh
dockyrs --workspaces
dockyrs --switch-workspace <id>
```

## Appearance & layout (C-4, C-5, U-1..U-4)

```sh
dockyrs --auto-hide <on|off>
dockyrs --position <bottom|top|left|right|bottom-left|bottom-right|top-left|top-right>
dockyrs --display-position <display> <position>
dockyrs --theme <id>            # default | light | midnight
dockyrs --icon-pack <id>        # system | monochrome
dockyrs --appearance [scale]    # resolved appearance, optionally at a DPI scale
dockyrs --magnify [hovered-index]
```

## System integration (S-1..S-4)

```sh
dockyrs --menu <app>            # right-click context menu (pin/unpin, new window, quit)
dockyrs --tray                  # list system tray items
dockyrs --widgets               # live battery / clock / quick toggles
```

## Keyboard, accessibility & onboarding (A-1..A-3)

```sh
dockyrs --shortcuts            # print the documented keyboard shortcuts
dockyrs --a11y                 # print accessible names/roles/descriptions
dockyrs --onboarding status    # show/skip/complete/restart onboarding
```

Keyboard shortcuts (A-1):

| Keys | Action |
|---|---|
| `Left` / `Right` | Move focus between dock items (wraps) |
| `Home` / `End` | Jump to first / last item |
| `Enter` / `Space` | Activate the focused item |
| `Context Menu` / `Shift+F10` | Open the focused item's menu |
| `Escape` | Close menus and overlays |

## Diagnostics (R-1, R-2)

```sh
dockyrs --stats                 # RSS memory + frame-rate trace
```

## Scripting example

`--json` emits the full state snapshot, so scripts can drive the dock:

```sh
# Pin the first app named Firefox, then inspect the pinned list as JSON.
dockyrs --pin firefox
dockyrs --json | jq '.pinned'
```

```sh
# Switch to workspace 2 and verify the current workspace.
dockyrs --switch-workspace 1
dockyrs --json | jq '.current_workspace'
```

Example JSON shape:

```json
{
  "pinned": ["firefox", "org.gnome.Calculator"],
  "apps": [{ "id": "firefox", "name": "Firefox" }],
  "windows": [{ "id": 123, "app": "firefox", "title": "Mozilla", "minimized": false, "focused": true }],
  "workspaces": [{ "id": 0, "name": "Workspace 1", "current": true }],
  "current_workspace": 0,
  "badges": { "mail": 2 },
  "position": "bottom",
  "auto_hide": false,
  "theme": "default"
}
```

## Config file (E-2)

The config is a human-editable TOML file (default: `$XDG_CONFIG_HOME/dockyrs/config.toml`
on Linux). Invalid config is reported and falls back to safe defaults; valid
edits are picked up by the running dock (hot-reload) via a file watcher.

## Plugins (E-1)

Drop a `.wasm` plugin into the plugins directory (config dir, or wherever
`PluginHost::load_dir` points). Plugins run sandboxed in wasmi, are granted
only the capabilities they declare, have a per-call fuel budget, and can be
enabled/disabled without a restart.
