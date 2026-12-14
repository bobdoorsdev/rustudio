--!strict
-- Rustudio Built-in Suite: Deterministic Replay & Debugger.
-- Records a bounded camera path and input-event timeline, then replays the
-- camera path. This is a view/input trace, not a full physics-state rollback.

local RunService = game:GetService("RunService")
local UserInputService = game:GetService("UserInputService")
local Vide = require(script.Parent.Packages.Vide)
local StudioTheme = require(script.Parent.Packages.StudioTheme)

local create = Vide.create
local source = Vide.source

local toolbar = plugin:CreateToolbar("session_replay")
local toggle = toolbar:CreateButton("session_replay", "Record and replay camera and input traces", "", "Deterministic Replay & Debugger")
toggle.ClickableWhenViewportHidden = true

local widget = plugin:CreateDockWidgetPluginGui(
	"RustudioSessionReplayDebugger",
	DockWidgetPluginGuiInfo.new(Enum.InitialDockState.Bottom, false, false, 520, 440, 360, 280)
)
widget.Title = "Deterministic Replay & Debugger"
widget.Name = "RustudioSessionReplayDebugger"
widget.Enabled = false

local C_BG = StudioTheme.color(Enum.StudioStyleGuideColor.MainBackground)
local C_TEXT = StudioTheme.color(Enum.StudioStyleGuideColor.MainText)
local C_DIM = StudioTheme.color(Enum.StudioStyleGuideColor.DimmedText)
local C_INPUT = StudioTheme.color(Enum.StudioStyleGuideColor.InputFieldBackground)
local C_ACCENT = StudioTheme.color(Enum.StudioStyleGuideColor.DialogMainButton)

type CameraSample = {
	t: number,
	cframe: CFrame,
	fov: number,
}

local frames: { CameraSample } = {}
local events: { string } = {}
local status = source("Ready · records up to 60 seconds of camera motion.")
local details = source("No trace captured.")
local recording = false
local playing = false
local recordStart = 0
local sampleAccumulator = 0
local playbackStart = 0
local playbackIndex = 1
local playElapsed = 0
local oldCameraType: Enum.CameraType? = nil
local oldCameraSubject: Instance? = nil
local oldCFrame: CFrame? = nil
local oldFov: number? = nil

local MAX_FRAMES = 1800
local MAX_EVENTS = 300
local SAMPLE_PERIOD = 1 / 30

local function currentCamera(): Camera?
	return workspace.CurrentCamera
end

local function pushEvent(text: string)
	table.insert(events, string.format("[%.3f] %s", os.clock() - recordStart, text))
	while #events > MAX_EVENTS do
		table.remove(events, 1)
	end
end

local function stopPlayback()
	playing = false
	local camera = currentCamera()
	if camera then
		if oldCameraType then camera.CameraType = oldCameraType end
		if oldCameraSubject then camera.CameraSubject = oldCameraSubject end
		if oldCFrame then camera.CFrame = oldCFrame end
		if oldFov then camera.FieldOfView = oldFov end
	end
	oldCameraType = nil
	oldCameraSubject = nil
	oldCFrame = nil
	oldFov = nil
	status("Replay stopped; camera state restored.")
end

local function startRecording()
	stopPlayback()
	table.clear(frames)
	table.clear(events)
	recordStart = os.clock()
	sampleAccumulator = 0
	recording = true
	status("Recording camera at 30 samples/second and collecting input events…")
	details("Recording started.")
end

local function stopRecording()
	recording = false
	status(string.format(
		"Captured %d camera samples and %d input events (%.1f seconds).",
		#frames,
		#events,
		frames[#frames] and frames[#frames].t or 0
	))
	local rows = {}
	for i = math.max(1, #events - 24), #events do
		table.insert(rows, events[i])
	end
	details(string.format(
		"Trace duration: %.1f s\nCamera samples: %d\nInput events: %d\n\nRecent input events:\n%s",
		frames[#frames] and frames[#frames].t or 0,
		#frames,
		#events,
		#rows > 0 and table.concat(rows, "\n") or "No input events captured."
	))
end

local function startPlayback()
	if #frames < 2 then
		status("Record a camera trace with at least two samples first.")
		return
	end
	if recording then
		stopRecording()
	end
	local camera = currentCamera()
	if not camera then
		status("CurrentCamera is not available.")
		return
	end
	oldCameraType = camera.CameraType
	oldCameraSubject = camera.CameraSubject
	oldCFrame = camera.CFrame
	oldFov = camera.FieldOfView
	camera.CameraType = Enum.CameraType.Scriptable
	playbackIndex = 1
	playElapsed = 0
	playbackStart = os.clock()
	playing = true
	status(string.format("Replaying %d camera samples…", #frames))
end

local function clearTrace()
	if recording then
		stopRecording()
	end
	if playing then
		stopPlayback()
	end
	table.clear(frames)
	table.clear(events)
	details("Trace cleared.")
	status("Ready · records up to 60 seconds of camera motion.")
end

local heartbeat = RunService.Heartbeat:Connect(function(dt)
	if recording then
		sampleAccumulator += dt
		while sampleAccumulator >= SAMPLE_PERIOD and #frames < MAX_FRAMES do
			sampleAccumulator -= SAMPLE_PERIOD
			local camera = currentCamera()
			if camera then
				table.insert(frames, {
					t = os.clock() - recordStart,
					cframe = camera.CFrame,
					fov = camera.FieldOfView,
				})
			end
		end
		if #frames >= MAX_FRAMES then
			stopRecording()
		end
	elseif playing then
		playElapsed = os.clock() - playbackStart
		while playbackIndex <= #frames and frames[playbackIndex].t <= playElapsed do
			local sample = frames[playbackIndex]
			local camera = currentCamera()
			if camera then
				camera.CFrame = sample.cframe
				camera.FieldOfView = sample.fov
			end
			playbackIndex += 1
		end
		if playbackIndex > #frames then
			stopPlayback()
		end
	end
end)

local inputBegan = UserInputService.InputBegan:Connect(function(input, gameProcessed)
	if not recording or gameProcessed then
		return
	end
	local position = input.Position
	local suffix = ""
	if input.UserInputType == Enum.UserInputType.Touch or input.UserInputType == Enum.UserInputType.MouseMovement then
		suffix = string.format(" @ %.0f, %.0f", position.X, position.Y)
	end
	pushEvent("BEGIN " .. input.UserInputType.Name .. " / " .. input.KeyCode.Name .. suffix)
end)

local inputEnded = UserInputService.InputEnded:Connect(function(input, gameProcessed)
	if not recording or gameProcessed then
		return
	end
	pushEvent("END   " .. input.UserInputType.Name .. " / " .. input.KeyCode.Name)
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
				Text = "Deterministic Replay & Debugger",
			},
			create "TextLabel" {
				LayoutOrder = 2,
				Size = UDim2.new(1, 0, 0, 38),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_DIM(),
				Text = "Records camera CFrame/FOV at 30 Hz and input events. Replay drives the camera only; physics and scripts are not rolled back.",
			},
			create "Frame" {
				LayoutOrder = 3,
				Size = UDim2.new(1, 0, 0, 34),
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
						Text = "Record",
						Activated = startRecording,
					},
					create "TextButton" {
						Size = UDim2.new(0.33, -4, 1, 0),
						BackgroundColor3 = C_INPUT(),
						BorderSizePixel = 0,
						Font = Enum.Font.SourceSans,
						TextSize = 13,
						TextColor3 = C_TEXT(),
						Text = "Stop / Finish",
						Activated = function()
							if recording then stopRecording() elseif playing then stopPlayback() end
						end,
					},
					create "TextButton" {
						Size = UDim2.new(0.33, -4, 1, 0),
						BackgroundColor3 = C_INPUT(),
						BorderSizePixel = 0,
						Font = Enum.Font.SourceSans,
						TextSize = 13,
						TextColor3 = C_TEXT(),
						Text = "Replay",
						Activated = startPlayback,
					},
				},
			},
			create "TextButton" {
				LayoutOrder = 4,
				Size = UDim2.new(1, 0, 0, 28),
				BackgroundColor3 = C_INPUT(),
				BorderSizePixel = 0,
				Font = Enum.Font.SourceSans,
				TextSize = 13,
				TextColor3 = C_TEXT(),
				Text = "Clear Trace",
				Activated = clearTrace,
			},
			create "TextLabel" {
				LayoutOrder = 5,
				Size = UDim2.new(1, 0, 0, 30),
				BackgroundTransparency = 1,
				Font = Enum.Font.SourceSans,
				TextSize = 12,
				TextWrapped = true,
				TextXAlignment = Enum.TextXAlignment.Left,
				TextColor3 = C_TEXT(),
				Text = function() return status() end,
			},
			create "TextLabel" {
				LayoutOrder = 6,
				Size = UDim2.new(1, 1, 1, -172),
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
end)

plugin.Unloading:Connect(function()
	if recording then stopRecording() end
	if playing then stopPlayback() end
	heartbeat:Disconnect()
	inputBegan:Disconnect()
	inputEnded:Disconnect()
	unmount()
end)
