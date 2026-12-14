--!strict
-- Rustudio Built-in Suite: Live Memory Explorer.
-- Shows live Instance counts and Roblox Stats memory tags where supported.
-- GPU/driver memory is not universally exposed by the engine and is not guessed.

local Stats = game:GetService("Stats")
local RunService = game:GetService("RunService")
local Vide = require(script.Parent.Packages.Vide)
local StudioTheme = require(script.Parent.Packages.StudioTheme)

local create = Vide.create
local source = Vide.source

local toolbar = plugin:CreateToolbar("memory_explorer")
local toggle = toolbar:CreateButton("memory_explorer", "Inspect live Instance counts and memory usage", "", "Live Memory Explorer")
toggle.ClickableWhenViewportHidden = true

local widget = plugin:CreateDockWidgetPluginGui(
	"RustudioLiveMemoryExplorer",
	DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Right, false, false, 390, 500, 300, 320)
)
widget.Title = "Live Memory Explorer"
widget.Name = "RustudioLiveMemoryExplorer"
widget.Enabled = false

local C_BG = StudioTheme.color(Enum.StudioStyleGuideColor.MainBackground)
local C_TEXT = StudioTheme.color(Enum.StudioStyleGuideColor.MainText)
local C_DIM = StudioTheme.color(Enum.StudioStyleGuideColor.DimmedText)
local C_INPUT = StudioTheme.color(Enum.StudioStyleGuideColor.InputFieldBackground)
local C_ACCENT = StudioTheme.color(Enum.StudioStyleGuideColor.DialogMainButton)

local summary = source("Press Refresh Snapshot.")
local details = source("")
local sampleCount = source(0)

local function memoryMb(): (number?, string)
	local ok, total = pcall(function()
		return Stats:GetTotalMemoryUsageMb()
	end)
	if not ok or type(total) ~= "number" then
		return nil, "Total memory API unavailable"
	end
	local rows = {}
	local wanted = { "LuaHeap", "Instances", "Signals", "GraphicsTexture", "GraphicsMeshParts", "PhysicsCollision" }
	for _, tagName in ipairs(wanted) do
		local enumOk, tag = pcall(function()
			return (Enum.DeveloperMemoryTag :: any)[tagName]
		end)
		if enumOk and tag then
			local readOk, value = pcall(function()
				return Stats:GetMemoryUsageMbForTag(tag)
			end)
			if readOk and type(value) == "number" then
				table.insert(rows, string.format("%-20s %7.1f MB", tagName, value))
			end
		end
	end
	return total, table.concat(rows, "\n")
end

local function snapshot()
	local counts = {
		Instances = 0,
		BaseParts = 0,
		MeshParts = 0,
		Models = 0,
		Scripts = 0,
		Images = 0,
		Sounds = 0,
		Constraints = 0,
	}
	local byClass: { [string]: number } = {}
	for _, inst in ipairs(game:GetDescendants()) do
		counts.Instances += 1
		local class = inst.ClassName
		byClass[class] = (byClass[class] or 0) + 1
		if inst:IsA("BasePart") then counts.BaseParts += 1 end
		if inst:IsA("MeshPart") then counts.MeshParts += 1 end
		if inst:IsA("Model") then counts.Models += 1 end
		if inst:IsA("Script") or inst:IsA("LocalScript") or inst:IsA("ModuleScript") then counts.Scripts += 1 end
		if inst:IsA("Decal") or inst:IsA("Texture") or inst:IsA("SurfaceAppearance") then counts.Images += 1 end
		if inst:IsA("Sound") then counts.Sounds += 1 end
		if inst:IsA("Constraint") then counts.Constraints += 1 end
	end

	local total, memoryRows = memoryMb()
	sampleCount(sampleCount() + 1)
	summary(string.format(
		"%d descendants · %d parts · %d mesh parts · %d scripts",
		counts.Instances,
		counts.BaseParts,
		counts.MeshParts,
		counts.Scripts
	))

	local rows = {
		string.format("Snapshot #%d", sampleCount()),
		string.format("Total memory: %s", if total then string.format("%.1f MB", total) else "unavailable"),
		"",
		string.format("Instances       %d", counts.Instances),
		string.format("BaseParts       %d", counts.BaseParts),
		string.format("MeshParts       %d", counts.MeshParts),
		string.format("Models          %d", counts.Models),
		string.format("Scripts         %d", counts.Scripts),
		string.format("Image objects   %d", counts.Images),
		string.format("Sounds          %d", counts.Sounds),
		string.format("Constraints     %d", counts.Constraints),
		"",
		"Memory by engine tag (when exposed):",
		memoryRows ~= "" and memoryRows or "Tag-level memory is unavailable in this context.",
		"",
		"Most common classes:",
	}
	local sorted = {}
	for class, count in pairs(byClass) do
		table.insert(sorted, { class = class, count = count })
	end
	table.sort(sorted, function(a, b)
		return a.count > b.count
	end)
	for i = 1, math.min(12, #sorted) do
		table.insert(rows, string.format("%-24s %d", sorted[i].class, sorted[i].count))
	end
	table.insert(rows, "")
	table.insert(rows, "Note: Instance counts are exact for the traversed DataModel. Memory tags are engine-reported; per-object GPU VRAM is not exposed here.")
	details(table.concat(rows, "\n"))
end

local elapsed = 0
local heartbeat = RunService.Heartbeat:Connect(function(dt)
	if not widget.Enabled then
		elapsed = 0
		return
	end
	elapsed += dt
	if elapsed >= 5 then
		elapsed = 0
		snapshot()
	end
end)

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
				Text = "Live Memory Explorer",
			},
			create "TextLabel" {
				LayoutOrder = 2,
				Size = UDim2.new(1, 0, 0, 34),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_DIM(),
				Text = function() return summary() end,
			},
			create "TextButton" {
				LayoutOrder = 3,
				Size = UDim2.new(1, 0, 0, 34),
				BackgroundColor3 = C_ACCENT(),
				BorderSizePixel = 0,
				Font = Enum.Font.SourceSansBold,
				TextSize = 14,
				TextColor3 = Color3.new(1, 1, 1),
				Text = "Refresh Snapshot",
				Activated = snapshot,
			},
			create "TextLabel" {
				LayoutOrder = 4,
				Size = UDim2.new(1, 1, 1, -112),
				BackgroundColor3 = C_INPUT(),
				BorderSizePixel = 0,
				Font = Enum.Font.Code,
				TextSize = 11,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextYAlignment = Enum.TextYAlignment.Top,
				TextColor3 = C_TEXT(),
				Text = function() return details() end,
			},
		},
	}
end, widget)

toggle.Click:Connect(function()
	widget.Enabled = not widget.Enabled
	toggle:SetActive(widget.Enabled)
	if widget.Enabled then
		snapshot()
	end
end)

plugin.Unloading:Connect(function()
	heartbeat:Disconnect()
	unmount()
end)
