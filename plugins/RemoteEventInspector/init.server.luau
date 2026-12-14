--!strict
-- Rustudio Built-in Suite: Remote Event Inspector.
-- Captures inbound RemoteEvent / UnreliableRemoteEvent payloads visible to this VM.
-- RemoteFunction requests and outgoing calls are inventoried but not intercepted.

local ReplicatedStorage = game:GetService("ReplicatedStorage")
local RunService = game:GetService("RunService")
local Vide = require(script.Parent.Packages.Vide)
local StudioTheme = require(script.Parent.Packages.StudioTheme)

local create = Vide.create
local source = Vide.source

local toolbar = plugin:CreateToolbar("remote_inspector")
local toggle = toolbar:CreateButton("remote_inspector", "Inspect remote instances and incoming remote-event traffic", "", "Remote Event Inspector")
toggle.ClickableWhenViewportHidden = true

local widget = plugin:CreateDockWidgetPluginGui(
	"RustudioRemoteEventInspector",
	DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Right, false, false, 420, 520, 300, 340)
)
widget.Title = "Remote Event Inspector"
widget.Name = "RustudioRemoteEventInspector"
widget.Enabled = false

local C_BG = StudioTheme.color(Enum.StudioStyleGuideColor.MainBackground)
local C_TEXT = StudioTheme.color(Enum.StudioStyleGuideColor.MainText)
local C_DIM = StudioTheme.color(Enum.StudioStyleGuideColor.DimmedText)
local C_INPUT = StudioTheme.color(Enum.StudioStyleGuideColor.InputFieldBackground)
local C_BORDER = StudioTheme.color(Enum.StudioStyleGuideColor.Border)
local C_ACCENT = StudioTheme.color(Enum.StudioStyleGuideColor.DialogMainButton)

local status = source("Press Scan to inventory remotes.")
local transcript = source("")
local remoteCount = source(0)
local connections: { RBXScriptConnection } = {}
local monitored = false
local history: { string } = {}

local function disconnectAll()
	for _, connection in ipairs(connections) do
		connection:Disconnect()
	end
	table.clear(connections)
	monitored = false
end

local function describe(value: any, depth: number?): string
	local kind = typeof(value)
	if kind == "Instance" then
		local inst = value :: Instance
		return string.format("%s (%s)", inst:GetFullName(), inst.ClassName)
	elseif kind == "string" then
		local text = value :: string
		return string.format("%q", string.sub(text, 1, 140))
	elseif kind == "table" then
		local level = depth or 0
		if level >= 2 then
			return "{…}"
		end
		local parts = {}
		local count = 0
		for key, item in pairs(value) do
			count += 1
			if count > 8 then
				table.insert(parts, "…")
				break
			end
			table.insert(parts, tostring(key) .. "=" .. describe(item, level + 1))
		end
		return "{" .. table.concat(parts, ", ") .. "}"
	elseif kind == "number" or kind == "boolean" or kind == "nil" then
		return tostring(value)
	end
	return string.sub(tostring(value), 1, 140)
end

local function append(line: string)
	table.insert(history, 1, line)
	while #history > 50 do
		table.remove(history)
	end
	transcript(table.concat(history, "\n"))
end

local function scan()
	disconnectAll()
	table.clear(history)
	local remotes = {}
	local eventCount = 0
	local function visit(inst: Instance)
		if inst:IsA("RemoteEvent") or inst:IsA("UnreliableRemoteEvent") or inst:IsA("RemoteFunction") then
			table.insert(remotes, inst)
			if inst:IsA("RemoteEvent") or inst:IsA("UnreliableRemoteEvent") then
				eventCount += 1
			end
		end
	end
	for _, inst in ipairs(ReplicatedStorage:GetDescendants()) do
		visit(inst)
	end
	table.sort(remotes, function(a, b)
		return a:GetFullName() < b:GetFullName()
	end)
	remoteCount(#remotes)

	for _, remote in ipairs(remotes) do
		if remote:IsA("RemoteEvent") or remote:IsA("UnreliableRemoteEvent") then
			local ok, signal = pcall(function()
				return (remote :: RemoteEvent).OnClientEvent
			end)
			if ok and signal then
				local connection = signal:Connect(function(...)
					local args = table.pack(...)
					local parts = {}
					for i = 1, math.min(args.n, 8) do
						parts[i] = describe(args[i])
					end
					append(string.format(
						"[%0.2f] %s  (%d args)  %s",
						os.clock(),
						remote:GetFullName(),
						args.n,
						table.concat(parts, ", ")
					))
				end)
				table.insert(connections, connection)
			end
		end
	end
	monitored = true
	status(string.format(
		"Inventory: %d remotes (%d event remotes). Subscribed to incoming client events. RemoteFunction calls and outgoing calls are not intercepted.",
		#remotes,
		eventCount
	))
	append("Scan complete · " .. #remotes .. " remotes in ReplicatedStorage")
end

local function clearLog()
	table.clear(history)
	transcript("")
	status(if monitored then "Monitoring continues; history cleared." else "History cleared.")
end

local function toggleMonitor()
	if monitored then
		disconnectAll()
		status("Monitoring stopped.")
	else
		scan()
	end
end

local function refresh()
	scan()
end

local function formatTime()
	if RunService:IsStudio() then
		return "Studio session"
	end
	return if RunService:IsClient() then "Client VM" else "Server VM"
end

local unmount = Vide.mount(function()
	return create "Frame" {
		Size = UDim2.fromScale(1, 1),
		BackgroundColor3 = C_BG(),
		BorderSizePixel = 0,
		{
			create "UIPadding" {
				PaddingTop = UDim.new(0, 10),
				PaddingBottom = UDim.new(0, 10),
				PaddingLeft = UDim.new(0, 10),
				PaddingRight = UDim.new(0, 10),
			},
			create "UIListLayout" { SortOrder = Enum.SortOrder.LayoutOrder, Padding = UDim.new(0, 6) },
			create "TextLabel" {
				LayoutOrder = 1,
				Size = UDim2.new(1, 0, 0, 24),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSansBold,
				TextSize = 18,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = "Remote Event Inspector",
			},
			create "TextLabel" {
				LayoutOrder = 2,
				Size = UDim2.new(1, 0, 0, 36),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_DIM(),
				Text = function()
					return string.format("%s · %d remote instances", formatTime(), remoteCount())
				end,
			},
			create "Frame" {
				LayoutOrder = 3,
				Size = UDim2.new(1, 0, 0, 32),
				BackgroundTransparency = 1,
				{
					create "UIListLayout" { FillDirection = Enum.FillDirection.Horizontal, Padding = UDim.new(0, 6) },
					create "TextButton" {
						Size = UDim2.new(0.34, -4, 1, 0),
						BackgroundColor3 = C_ACCENT(),
						BorderSizePixel = 0,
						Font = Enum.Font.SourceSansBold,
						TextSize = 13,
						TextColor3 = Color3.new(1, 1, 1),
						Text = "Scan / Start",
						Activated = refresh,
					},
					create "TextButton" {
						Size = UDim2.new(0.33, -4, 1, 0),
						BackgroundColor3 = C_INPUT(),
						BorderSizePixel = 0,
						Font = Enum.Font.SourceSans,
						TextSize = 13,
						TextColor3 = C_TEXT(),
						Text = "Stop",
						Activated = function()
							disconnectAll()
							status("Monitoring stopped.")
						end,
					},
					create "TextButton" {
						Size = UDim2.new(0.33, -4, 1, 0),
						BackgroundColor3 = C_INPUT(),
						BorderSizePixel = 0,
						Font = Enum.Font.SourceSans,
						TextSize = 13,
						TextColor3 = C_TEXT(),
						Text = "Clear",
						Activated = clearLog,
					},
				},
			},
			create "TextLabel" {
				LayoutOrder = 4,
				Size = UDim2.new(1, 0, 0, 48),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = function() return status() end,
			},
			create "TextLabel" {
				LayoutOrder = 5,
				Size = UDim2.new(1, 1, 1, -170),
				BackgroundColor3 = C_INPUT(),
				BorderSizePixel = 0,
				Font = Enum.Font.Code,
				TextSize = 11,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextYAlignment = Enum.TextYAlignment.Top,
				TextColor3 = C_TEXT(),
				Text = function() return transcript() end,
			},
		},
	}
end, widget)

toggle.Click:Connect(function()
	widget.Enabled = not widget.Enabled
	toggle:SetActive(widget.Enabled)
end)

plugin.Unloading:Connect(function()
	disconnectAll()
	unmount()
end)
