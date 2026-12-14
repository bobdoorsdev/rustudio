# Rustudio Built-in Plugin Suite (`plugins/`)

Drop lightweight Luau/Vide built-in plugins here to run them directly inside Rustudio's `PluginHost` (at `BuiltInPlugin` security level, zero React-Lua / DeveloperFramework overhead).

## Folder layout

```text
plugins/
├── _packages/            # Shared Luau packages auto-mounted at script.Parent.Packages
│   ├── Vide.luau         # Fine-grained reactive UI (source, derive, effect, create, show, mount)
│   └── StudioTheme.luau  # Reactive settings().Studio.Theme color bindings
└── MyTool/               # Each subfolder with init.server.luau loads as `rustudio_MyTool`
    ├── init.server.luau  # Entry Script
    └── Helpers.luau      # Sibling .luau files become ModuleScripts
```

Single `.luau` / `.lua` / `.rbxm` / `.rbxmx` files directly inside `plugins/` are also supported.

## Minimal Vide plugin example

```lua
local Vide = require(script.Parent.Packages.Vide)
local StudioTheme = require(script.Parent.Packages.StudioTheme)

local toolbar = plugin:CreateToolbar("MyTool")
local button = toolbar:CreateButton("toggle", "My Tool", "")

local widget = plugin:CreateDockWidgetPluginGui(
    "MyToolWidget",
    DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Right, false, false, 260, 320, 180, 160)
)
widget.Title = "My Tool"

local count = Vide.source(0)
local unmount = Vide.mount(function()
    return Vide.create "Frame" {
        Size = UDim2.fromScale(1, 1),
        BackgroundColor3 = StudioTheme.color(Enum.StudioStyleGuideColor.MainBackground),
        {
            Vide.create "TextButton" {
                Size = UDim2.new(1, -16, 0, 32),
                Position = UDim2.fromOffset(8, 8),
                BackgroundColor3 = StudioTheme.color(Enum.StudioStyleGuideColor.Button),
                TextColor3 = StudioTheme.color(Enum.StudioStyleGuideColor.MainText),
                Text = function() return `Clicks: {count()}` end,
                Activated = function() count(count() + 1) end,
            },
        },
    }
end, widget)

button.Click:Connect(function()
    widget.Enabled = not widget.Enabled
    button:SetActive(widget.Enabled)
end)

plugin.Unloading:Connect(unmount)
```

Toggle or reload any plugin in this folder live via **Plugins → Manage Plugins → Built-in Suite**.

## Rustudio advanced tools

These are bundled add-ons in addition to the Roblox-inspired editor tools:

- **GPU Compute Studio** — dispatches bounded, allowlisted element-wise kernels through `plugin:RunGpuCompute(operation, values, scalar?)`. Supported operations: `add`, `subtract`, `multiply`, `divide`, `square`, `sqrt`, `abs`, `sin`, `cos`, and `clamp01`. Inputs are finite-number arrays with device-dependent size limits; arbitrary WGSL and raw GPU handles are not exposed. Native builds with compute support are required; the Web build reports the feature unavailable.
- **Script Performance Profiler** — source-level indicators for loops, descendant scans, allocations, waits, connections and remote calls, plus a timing-wrapper snippet. It does not claim to measure actual VM execution time.
- **Remote Event Inspector** — inventories remotes in ReplicatedStorage and records incoming client RemoteEvent payloads visible to its VM. It does not intercept outgoing calls or RemoteFunction invocation traffic.
- **Live Memory Explorer** — counts DataModel Instances and reads engine Stats memory tags when the active runtime exposes them. It cannot attribute exact GPU VRAM to individual Instances.
- **Deterministic Replay & Debugger** — records camera CFrame/FOV and input events, then replays the camera trace. It does not rewind physics, scripts, or the whole DataModel.

GPU script API example:

```lua
local result = plugin:RunGpuCompute("multiply", {1, 2, 3, 4}, 2)
-- {2, 4, 6, 8}
```
