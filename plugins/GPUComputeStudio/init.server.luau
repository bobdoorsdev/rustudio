--!strict
-- Rustudio Built-in Suite: GPU Compute Studio.
-- Runs bounded element-wise kernels through Rustudio's wgpu compute bridge.

local Vide = require(script.Parent.Packages.Vide)
local StudioTheme = require(script.Parent.Packages.StudioTheme)

local create = Vide.create
local source = Vide.source
local changed = Vide.changed

local toolbar = plugin:CreateToolbar("gpu_compute")
local toggle = toolbar:CreateButton("gpu_compute", "Run vector operations on the GPU", "", "GPU Compute Studio")
toggle.ClickableWhenViewportHidden = true

local widget = plugin:CreateDockWidgetPluginGui(
	"RustudioGPUCompute",
	DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Right, false, false, 380, 500, 300, 320)
)
widget.Title = "GPU Compute Studio"
widget.Name = "RustudioGPUCompute"
widget.Enabled = false

local C_BG = StudioTheme.color(Enum.StudioStyleGuideColor.MainBackground)
local C_TEXT = StudioTheme.color(Enum.StudioStyleGuideColor.MainText)
local C_DIM = StudioTheme.color(Enum.StudioStyleGuideColor.DimmedText)
local C_INPUT = StudioTheme.color(Enum.StudioStyleGuideColor.InputFieldBackground)
local C_BORDER = StudioTheme.color(Enum.StudioStyleGuideColor.Border)
local C_BUTTON = StudioTheme.color(Enum.StudioStyleGuideColor.Button)
local C_ACCENT = StudioTheme.color(Enum.StudioStyleGuideColor.DialogMainButton)

local operation = source("multiply")
local valuesText = source("1, 2, 3, 4, 5, 6, 7, 8")
local scalarText = source("2")
local status = source("Ready")
local output = source("")

local function parseValues(text: string): { number }?
	local values = {}
	for token in string.gmatch(text, "[^,%s]+") do
		local number = tonumber(token)
		if number == nil or number ~= number or math.abs(number) > 3.4e38 then
			return nil
		end
		table.insert(values, number)
		if #values > 65536 then
			return nil
		end
	end
	if #values == 0 then
		return nil
	end
	return values
end

local function dispatch()
	local numbers = parseValues(valuesText())
	if not numbers then
		status("Input must be 1–65,536 finite numbers separated by commas.")
		output("")
		return
	end
	local scalar = tonumber(scalarText())
	if scalar == nil or scalar ~= scalar or math.abs(scalar) > 3.4e38 then
		status("Scalar must be a finite number.")
		output("")
		return
	end
	status("Dispatching compute workload…")
	local ok, result = pcall(function()
		return plugin:RunGpuCompute(string.lower(operation()), numbers, scalar)
	end)
	if not ok then
		status("GPU compute failed: " .. string.sub(tostring(result), 1, 220))
		output("")
		return
	end
	local parts = {}
	for i, value in ipairs(result) do
		parts[i] = string.format("%.6g", value)
	end
	output(table.concat(parts, ", "))
	status(string.format("GPU completed · %d values · operation: %s", #result, string.lower(operation())))
end

local function inputBox(name: string, value: string, height: number, onChange: (string) -> ())
	return create "TextBox" {
		Name = name,
		Size = UDim2.new(1, 0, 0, height),
		BackgroundColor3 = C_INPUT(),
		BorderSizePixel = 0,
		ClearTextOnFocus = false,
		MultiLine = height > 30,
		TextWrapped = height > 30,
		TextXAlignment = Enum.TextXAlignment.Left,
		TextYAlignment = if height > 30 then Enum.TextYAlignment.Top else Enum.TextYAlignment.Center,
		Font = Enum.Font.Code,
		TextSize = 13,
		TextColor3 = C_TEXT(),
		PlaceholderColor3 = C_DIM(),
		Text = value,
		changed("Text", onChange),
		{
			create "UICorner" { CornerRadius = UDim.new(0, 4) },
			create "UIStroke" { Color = C_BORDER(), Thickness = 1 },
		},
	}
end

local unmount = Vide.mount(function()
	return create "Frame" {
		Size = UDim2.fromScale(1, 1),
		BackgroundColor3 = C_BG(),
		BorderSizePixel = 0,
		{
			create "UIPadding" {
				PaddingTop = UDim.new(0, 12),
				PaddingBottom = UDim.new(0, 12),
				PaddingLeft = UDim.new(0, 12),
				PaddingRight = UDim.new(0, 12),
			},
			create "UIListLayout" {
				SortOrder = Enum.SortOrder.LayoutOrder,
				Padding = UDim.new(0, 7),
			},
			create "TextLabel" {
				LayoutOrder = 1,
				Size = UDim2.new(1, 0, 0, 24),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSansBold,
				TextSize = 18,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = "GPU Compute Studio",
			},
			create "TextLabel" {
				LayoutOrder = 2,
				Size = UDim2.new(1, 0, 0, 38),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextYAlignment = Enum.TextYAlignment.Top,
				TextColor3 = C_DIM(),
				Text = "Run validated element-wise compute kernels on the GPU. The same API is available to built-in and installed plugin scripts.",
			},
			create "TextLabel" {
				LayoutOrder = 3,
				Size = UDim2.new(1, 0, 0, 18),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSansBold,
				TextSize = 13,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = "Operation",
			},
			inputBox("Operation", operation(), 28, function(value) operation(value) end),
			create "TextLabel" {
				LayoutOrder = 5,
				Size = UDim2.new(1, 0, 0, 18),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSansBold,
				TextSize = 13,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = "Input values (comma-separated)",
			},
			inputBox("Values", valuesText(), 76, function(value) valuesText(value) end),
			create "TextLabel" {
				LayoutOrder = 7,
				Size = UDim2.new(1, 0, 0, 18),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSansBold,
				TextSize = 13,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = "Scalar (used by add/subtract/multiply/divide)",
			},
			inputBox("Scalar", scalarText(), 28, function(value) scalarText(value) end),
			create "TextButton" {
				LayoutOrder = 8,
				Size = UDim2.new(1, 0, 0, 36),
				BackgroundColor3 = C_ACCENT(),
				BorderSizePixel = 0,
				Font = Enum.Font.SourceSansBold,
				TextSize = 14,
				TextColor3 = Color3.new(1, 1, 1),
				Text = "Dispatch on GPU",
				Activated = dispatch,
				{ create "UICorner" { CornerRadius = UDim.new(0, 4) } },
			},
			create "TextLabel" {
				LayoutOrder = 9,
				Size = UDim2.new(1, 0, 0, 34),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = function() return status() end,
			},
			create "TextLabel" {
				LayoutOrder = 10,
				Size = UDim2.new(1, 0, 0, 84),
				BackgroundColor3 = C_INPUT(),
				BorderSizePixel = 0,
				Font = Enum.Font.Code,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextYAlignment = Enum.TextYAlignment.Top,
				TextColor3 = C_TEXT(),
				Text = function() return output() end,
			},
			create "TextLabel" {
				LayoutOrder = 11,
				Size = UDim2.new(1, 0, 0, 46),
				BackgroundTransparency = 1,
				Font = Enum.Font.Code,
				TextSize = 11,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextYAlignment = Enum.TextYAlignment.Top,
				TextColor3 = C_DIM(),
				Text = 'Script API: local result = plugin:RunGpuCompute("multiply", values, 2)',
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
