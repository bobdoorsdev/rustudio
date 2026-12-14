--!strict
-- Rustudio Built-in Suite: Script Performance Profiler.
-- This plugin reports source-level cost indicators and supplies a timing wrapper.
-- It does not claim to measure Luau VM execution time without instrumenting the code.

local Selection = game:GetService("Selection")
local Vide = require(script.Parent.Packages.Vide)
local StudioTheme = require(script.Parent.Packages.StudioTheme)

local create = Vide.create
local source = Vide.source
local changed = Vide.changed

local toolbar = plugin:CreateToolbar("script_profiler")
local toggle = toolbar:CreateButton("script_profiler", "Analyze selected scripts and generate profiling snippets", "", "Script Performance Profiler")
toggle.ClickableWhenViewportHidden = true

local widget = plugin:CreateDockWidgetPluginGui(
	"RustudioScriptPerformanceProfiler",
	DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Bottom, false, false, 520, 420, 360, 260)
)
widget.Title = "Script Performance Profiler"
widget.Name = "RustudioScriptPerformanceProfiler"
widget.Enabled = false

local C_BG = StudioTheme.color(Enum.StudioStyleGuideColor.MainBackground)
local C_TEXT = StudioTheme.color(Enum.StudioStyleGuideColor.MainText)
local C_DIM = StudioTheme.color(Enum.StudioStyleGuideColor.DimmedText)
local C_INPUT = StudioTheme.color(Enum.StudioStyleGuideColor.InputFieldBackground)
local C_BORDER = StudioTheme.color(Enum.StudioStyleGuideColor.Border)
local C_ACCENT = StudioTheme.color(Enum.StudioStyleGuideColor.DialogMainButton)

local report = source("Select one or more Script, LocalScript, or ModuleScript instances, then press Analyze.")
local summary = source("No analysis yet.")
local selectedName = source("")

local function countPattern(text: string, pattern: string): number
	local count = 0
	for _ in string.gmatch(text, pattern) do
		count += 1
	end
	return count
end

local function selectedScript(inst: Instance): boolean
	return inst:IsA("Script") or inst:IsA("LocalScript") or inst:IsA("ModuleScript")
end

local function analyze()
	local selected = Selection:Get()
	local rows = {}
	local totalLines = 0
	local totalDescendantScans = 0
	local totalAllocations = 0
	local totalLoops = 0
	local analyzed = 0

	for _, inst in ipairs(selected) do
		if selectedScript(inst) then
			local ok, code = pcall(function()
				return (inst :: LuaSourceContainer).Source
			end)
			if ok and type(code) == "string" then
				analyzed += 1
				local lines = if code == "" then 0 else countPattern(code, "\n") + 1
				local loops = countPattern(code, "%f[%a]for%f[%s]") + countPattern(code, "%f[%a]while%f[%s]")
				local descendantScans = countPattern(code, "GetDescendants%s*%(")
				local allocations = countPattern(code, "Instance%.new%s*%(")
				local waits = countPattern(code, "task%.wait%s*%(") + countPattern(code, "wait%s*%(")
				local connections = countPattern(code, ":Connect%s*%(")
				local remotes = countPattern(code, ":FireServer%s*%(") + countPattern(code, ":InvokeServer%s*%(")
				totalLines += lines
				totalLoops += loops
				totalDescendantScans += descendantScans
				totalAllocations += allocations

				local risk = "LOW"
				local notes = {}
				if descendantScans >= 3 then
					risk = "REVIEW"
					table.insert(notes, "repeated GetDescendants scans")
				end
				if allocations >= 10 then
					risk = "REVIEW"
					table.insert(notes, "many Instance.new calls")
				end
				if loops >= 12 then
					risk = "REVIEW"
					table.insert(notes, "many loop declarations")
				end
				if #notes == 0 then
					table.insert(notes, "no high-count source pattern detected")
				end
				table.insert(rows, string.format(
					"%s  [%s]\n  %d lines · %d loops · %d descendant scans · %d allocations\n  %d waits · %d connections · %d remote calls\n  %s",
					inst:GetFullName(),
					risk,
					lines,
					loops,
					descendantScans,
					allocations,
					waits,
					connections,
					remotes,
					table.concat(notes, "; ")
				))
			else
				table.insert(rows, inst:GetFullName() .. " — Source could not be read in this context.")
			end
		end
	end

	selectedName(table.concat((function()
		local names = {}
		for _, inst in ipairs(selected) do
			if selectedScript(inst) then
				table.insert(names, inst.Name)
			end
		end
		return names
	end)(), ", "))

	if analyzed == 0 then
		summary("No readable scripts selected.")
		report("Select Script, LocalScript, or ModuleScript instances in Explorer.")
		return
	end

	summary(string.format(
		"%d scripts · %d source lines · %d loops · %d GetDescendants calls · %d Instance.new calls",
		analyzed,
		totalLines,
		totalLoops,
		totalDescendantScans,
		totalAllocations
	))
	report(table.concat(rows, "\n\n") .. "\n\nSource analysis only: counts are indicators, not measured runtime CPU time or memory.")
end

local function profilingSnippet()
	return [[
local function Profile(label, callback, ...)
	local started = os.clock()
	local results = table.pack(callback(...))
	local elapsedMs = (os.clock() - started) * 1000
	print(string.format("[PROFILE] %s: %.3f ms", label, elapsedMs))
	return table.unpack(results, 1, results.n)
end

-- Example:
-- local total = Profile("BuildPath", function()
--     return BuildPath(startPart, endPart)
-- end)
]]
end

local function copySnippet()
	local ok = pcall(function()
		game:GetService("StudioService"):CopyToClipboard(profilingSnippet())
	end)
	summary(if ok then "Profiling snippet copied." else "Clipboard API is unavailable in this context; use the snippet below.")
	report(profilingSnippet())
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
				Text = "Script Performance Profiler",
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
				Text = "Static source indicators for loops, descendant scans, allocations, waits, connections, and remote calls.",
			},
			create "TextButton" {
				LayoutOrder = 3,
				Size = UDim2.new(1, 0, 0, 34),
				BackgroundColor3 = C_ACCENT(),
				BorderSizePixel = 0,
				Font = Enum.Font.SourceSansBold,
				TextSize = 14,
				TextColor3 = Color3.new(1, 1, 1),
				Text = "Analyze Selection",
				Activated = analyze,
				{ create "UICorner" { CornerRadius = UDim.new(0, 4) } },
			},
			create "TextButton" {
				LayoutOrder = 4,
				Size = UDim2.new(1, 0, 0, 30),
				BackgroundColor3 = C_INPUT(),
				BorderSizePixel = 0,
				Font = Enum.Font.SourceSans,
				TextSize = 13,
				TextColor3 = C_TEXT(),
				Text = "Show / copy timing wrapper",
				Activated = copySnippet,
				{ create "UICorner" { CornerRadius = UDim.new(0, 4) } },
			},
			create "TextLabel" {
				LayoutOrder = 5,
				Size = UDim2.new(1, 0, 0, 38),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = function() return summary() end,
			},
			create "TextLabel" {
				LayoutOrder = 6,
				Size = UDim2.new(1, 1, 1, -184),
				BackgroundColor3 = C_INPUT(),
				BorderSizePixel = 0,
				Font = Enum.Font.Code,
				TextSize = 11,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextYAlignment = Enum.TextYAlignment.Top,
				TextColor3 = C_TEXT(),
				Text = function() return report() end,
			},
		},
	}
end, widget)

toggle.Click:Connect(function()
	widget.Enabled = not widget.Enabled
	toggle:SetActive(widget.Enabled)
end)

plugin.Unloading:Connect(function()
	unmount()
end)
