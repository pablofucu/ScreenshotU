#include "pch.h"
#include "CommonSharedConstants.h"
#include "LocalizationService.h"
#include "Logger.h"
#include "ScalingOptions.h"
#include "ScalingRuntime.h"
#include "StrHelper.h"
#include "Win32Helper.h"
#include <shellapi.h>

namespace fs = std::filesystem;

namespace {

constexpr UINT WM_APP_IPC = WM_APP + 1;
constexpr UINT WM_APP_PARENT_EXIT = WM_APP + 2;

struct IpcCommand {
	std::string cmd;
	uint64_t gen = 0;
	HWND hwnd = nullptr;
	bool force = true;
	bool windowed = false;
	Magpie::ScalingOptions options;
};

struct REPARSE_DATA_BUFFER_MOUNT {
	ULONG ReparseTag;
	USHORT ReparseDataLength;
	USHORT Reserved;
	USHORT SubstituteNameOffset;
	USHORT SubstituteNameLength;
	USHORT PrintNameOffset;
	USHORT PrintNameLength;
	WCHAR PathBuffer[1];
};

std::mutex g_writeMutex;
HANDLE g_pipe = INVALID_HANDLE_VALUE;
HANDLE g_stopEvent = nullptr;
std::mutex g_queueMutex;
std::queue<IpcCommand> g_cmdQueue;
std::atomic<uint64_t> g_currentGen{ 0 };
std::atomic<bool> g_forceDisableCaches{ false };

HANDLE GetWriteEvent() noexcept {
	thread_local wil::unique_handle t_writeEvent(CreateEventW(nullptr, TRUE, FALSE, nullptr));
	if (t_writeEvent) {
		ResetEvent(t_writeEvent.get());
	}
	return t_writeEvent.get();
}

void SendRawJsonLine(const std::string& line) noexcept {
	std::lock_guard lock(g_writeMutex);
	if (g_pipe == INVALID_HANDLE_VALUE) {
		return;
	}
	std::string payload = line;
	payload.push_back('\n');

	HANDLE writeEvent = GetWriteEvent();
	if (!writeEvent) {
		return;
	}

	OVERLAPPED ov{};
	ov.hEvent = writeEvent;
	DWORD written = 0;
	if (!WriteFile(g_pipe, payload.data(), static_cast<DWORD>(payload.size()), &written, &ov)) {
		if (GetLastError() == ERROR_IO_PENDING) {
			GetOverlappedResult(g_pipe, &ov, &written, TRUE);
		}
	}
}

void EmitReady(const fs::path& effectsDir, bool hasCunny, bool cacheEnabled) noexcept {
	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> w(sb);
	w.StartObject();
	w.Key("event"); w.String("ready");
	w.Key("version"); w.String("0.13.0");
	w.Key("effectsDir"); w.String(Magpie::StrHelper::UTF16ToUTF8(effectsDir.native()).c_str());
	w.Key("hasCunny"); w.Bool(hasCunny);
	w.Key("cacheEnabled"); w.Bool(cacheEnabled);
	w.EndObject();
	SendRawJsonLine(sb.GetString());
}

void EmitState(Magpie::ScalingState state) noexcept {
	const char* name = "idle";
	switch (state) {
	case Magpie::ScalingState::Idle: name = "idle"; break;
	case Magpie::ScalingState::Scaling: name = "scaling"; break;
	case Magpie::ScalingState::Waiting: name = "waiting"; break;
	}
	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> w(sb);
	w.StartObject();
	w.Key("event"); w.String("state");
	w.Key("gen"); w.Uint64(g_currentGen.load(std::memory_order_relaxed));
	w.Key("state"); w.String(name);
	w.EndObject();
	SendRawJsonLine(sb.GetString());
}

const char* ErrorCodeName(Magpie::ScalingError err) noexcept {
	using E = Magpie::ScalingError;
	switch (err) {
	case E::NoError: return "NoError";
	case E::InvalidScalingMode: return "InvalidScalingMode";
	case E::TouchSupport: return "TouchSupport";
	case E::Windowed3DGameMode: return "Windowed3DGameMode";
	case E::WindowedDesktopDuplication: return "WindowedDesktopDuplication";
	case E::InvalidSourceWindow: return "InvalidSourceWindow";
	case E::Maximized: return "Maximized";
	case E::LowIntegrityLevel: return "LowIntegrityLevel";
	case E::InvalidCropping: return "InvalidCropping";
	case E::BannedInWindowedMode: return "BannedInWindowedMode";
	case E::ScalingFailedGeneral: return "ScalingFailedGeneral";
	case E::CaptureFailed: return "CaptureFailed";
	case E::CreateFenceFailed: return "CreateFenceFailed";
	}
	return "ScalingFailedGeneral";
}

void EmitRect(const RECT& dest, const RECT& monitor) noexcept {
	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> w(sb);
	w.StartObject();
	w.Key("event"); w.String("rect");
	w.Key("gen"); w.Uint64(g_currentGen.load(std::memory_order_relaxed));
	w.Key("dest");
	w.StartObject();
	w.Key("left"); w.Int(dest.left);
	w.Key("top"); w.Int(dest.top);
	w.Key("right"); w.Int(dest.right);
	w.Key("bottom"); w.Int(dest.bottom);
	w.EndObject();
	w.Key("monitor");
	w.StartObject();
	w.Key("left"); w.Int(monitor.left);
	w.Key("top"); w.Int(monitor.top);
	w.Key("right"); w.Int(monitor.right);
	w.Key("bottom"); w.Int(monitor.bottom);
	w.EndObject();
	w.EndObject();
	SendRawJsonLine(sb.GetString());
}

void EmitError(uint64_t gen, const char* code, std::string_view message) noexcept {
	rapidjson::StringBuffer sb;
	rapidjson::Writer<rapidjson::StringBuffer> w(sb);
	w.StartObject();
	w.Key("event"); w.String("error");
	w.Key("gen"); w.Uint64(gen);
	w.Key("code"); w.String(code);
	w.Key("message"); w.String(message.data(), static_cast<rapidjson::SizeType>(message.size()));
	w.EndObject();
	SendRawJsonLine(sb.GetString());
}

void IncreaseTimerResolution() noexcept {
	PROCESS_POWER_THROTTLING_STATE powerThrottling{
		.Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION,
		.ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
		.StateMask = 0
	};
	SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &powerThrottling, sizeof(powerThrottling));
}

bool CreateDirectoryJunction(const fs::path& linkPath, const fs::path& targetPath) noexcept {
	std::error_code ec;
	if (fs::exists(linkPath, ec)) {
		DWORD attrs = GetFileAttributesW(linkPath.c_str());
		if (attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_REPARSE_POINT)) {
			RemoveDirectoryW(linkPath.c_str());
		} else {
			return fs::is_directory(linkPath, ec);
		}
	}

	if (!CreateDirectoryW(linkPath.c_str(), nullptr) && GetLastError() != ERROR_ALREADY_EXISTS) {
		return false;
	}

	wil::unique_hfile hDir(CreateFileW(
		linkPath.c_str(),
		GENERIC_WRITE,
		0,
		nullptr,
		OPEN_EXISTING,
		FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
		nullptr
	));
	if (!hDir) {
		RemoveDirectoryW(linkPath.c_str());
		return false;
	}

	std::wstring absTarget = fs::weakly_canonical(targetPath, ec).native();
	if (absTarget.empty()) {
		absTarget = targetPath.native();
	}
	std::wstring substitute = L"\\??\\" + absTarget;
	const USHORT subBytes = static_cast<USHORT>(substitute.size() * sizeof(wchar_t));
	const USHORT printBytes = static_cast<USHORT>(absTarget.size() * sizeof(wchar_t));
	const size_t bufSize = offsetof(REPARSE_DATA_BUFFER_MOUNT, PathBuffer) + subBytes + printBytes + 2 * sizeof(wchar_t);

	std::vector<uint8_t> buf(bufSize, 0);
	auto* reparse = reinterpret_cast<REPARSE_DATA_BUFFER_MOUNT*>(buf.data());
	reparse->ReparseTag = IO_REPARSE_TAG_MOUNT_POINT;
	reparse->ReparseDataLength = static_cast<USHORT>(bufSize - 8);
	reparse->SubstituteNameOffset = 0;
	reparse->SubstituteNameLength = subBytes;
	reparse->PrintNameOffset = subBytes + sizeof(wchar_t);
	reparse->PrintNameLength = printBytes;
	memcpy(reparse->PathBuffer, substitute.data(), subBytes);
	memcpy(reinterpret_cast<uint8_t*>(reparse->PathBuffer) + reparse->PrintNameOffset, absTarget.data(), printBytes);

	DWORD returned = 0;
	BOOL ok = DeviceIoControl(
		hDir.get(),
		FSCTL_SET_REPARSE_POINT,
		reparse,
		static_cast<DWORD>(bufSize),
		nullptr,
		0,
		&returned,
		nullptr
	);
	if (!ok) {
		hDir.reset();
		RemoveDirectoryW(linkPath.c_str());
		return false;
	}
	return true;
}

fs::path GetExeDir() noexcept {
	std::wstring buf(MAX_PATH, L'\0');
	for (;;) {
		DWORD len = GetModuleFileNameW(nullptr, buf.data(), static_cast<DWORD>(buf.size()));
		if (len == 0) {
			return fs::current_path();
		}
		if (len < buf.size() - 1) {
			buf.resize(len);
			return fs::path(buf).parent_path();
		}
		buf.resize(buf.size() * 2);
	}
}

bool HasCunnyEffects(const fs::path& effectsDir) noexcept {
	static constexpr const wchar_t* kFiles[] = {
		L"CuNNy-8x32-NVL.hlsl",
		L"CuNNy-4x16-NVL.hlsl",
		L"CuNNy-fast-NVL.hlsl",
		L"CuNNy-3x12-NVL.hlsl"
	};
	std::error_code ec;
	for (const wchar_t* name : kFiles) {
		if (!fs::is_regular_file(effectsDir / L"CuNNy2" / name, ec)) {
			return false;
		}
	}
	return true;
}

void OnScalingToast(HWND, std::wstring_view, std::wstring_view) noexcept {}

void OnScalingError(HWND, Magpie::ScalingError err) noexcept {
	const char* code = ErrorCodeName(err);
	EmitError(g_currentGen.load(std::memory_order_relaxed), code, code);
}

void OnScalingSave(const Magpie::ScalingOptions&, HWND) noexcept {}

void OnDestRectChanged(const RECT& destRect, const RECT& rendererRect) noexcept {
	EmitRect(destRect, rendererRect);
}

Magpie::CaptureMethod ParseCaptureMethod(const char* s) noexcept {
	std::string_view v(s);
	if (v == "desktopDuplication") return Magpie::CaptureMethod::DesktopDuplication;
	if (v == "gdi") return Magpie::CaptureMethod::GDI;
	if (v == "dwmSharedSurface") return Magpie::CaptureMethod::DwmSharedSurface;
	return Magpie::CaptureMethod::GraphicsCapture;
}

Magpie::MultiMonitorUsage ParseMultiMonitor(const char* s) noexcept {
	std::string_view v(s);
	if (v == "intersected") return Magpie::MultiMonitorUsage::Intersected;
	if (v == "all") return Magpie::MultiMonitorUsage::All;
	return Magpie::MultiMonitorUsage::Closest;
}

Magpie::OutputAlignment ParseAlignment(const char* s) noexcept {
	using A = Magpie::OutputAlignment;
	std::string_view v(s);
	if (v == "leftTop") return A::LeftTop;
	if (v == "top") return A::Top;
	if (v == "rightTop") return A::RightTop;
	if (v == "left") return A::Left;
	if (v == "right") return A::Right;
	if (v == "leftBottom") return A::LeftBottom;
	if (v == "bottom") return A::Bottom;
	if (v == "rightBottom") return A::RightBottom;
	return A::Center;
}

Magpie::CursorInterpolationMode ParseCursorInterp(const char* s) noexcept {
	std::string_view v(s);
	if (v == "bilinear") return Magpie::CursorInterpolationMode::Bilinear;
	return Magpie::CursorInterpolationMode::NearestNeighbor;
}

Magpie::DuplicateFrameDetectionMode ParseDupFrame(const char* s) noexcept {
	std::string_view v(s);
	if (v == "always") return Magpie::DuplicateFrameDetectionMode::Always;
	if (v == "never") return Magpie::DuplicateFrameDetectionMode::Never;
	return Magpie::DuplicateFrameDetectionMode::Dynamic;
}

bool ParseScalingOptions(const rapidjson::Value& obj, Magpie::ScalingOptions& out) noexcept {
	if (!obj.IsObject() || !obj.HasMember("effects") || !obj["effects"].IsArray()) {
		return false;
	}

	for (const auto& ef : obj["effects"].GetArray()) {
		if (!ef.IsObject() || !ef.HasMember("name") || !ef["name"].IsString()) {
			return false;
		}
		Magpie::EffectOption opt;
		opt.name = ef["name"].GetString();
		if (ef.HasMember("scalingType") && ef["scalingType"].IsInt()) {
			int st = ef["scalingType"].GetInt();
			if (st >= 0 && st <= 3) {
				opt.scalingType = static_cast<Magpie::ScalingType>(st);
			}
		}
		if (ef.HasMember("scale") && ef["scale"].IsObject()) {
			const auto& sc = ef["scale"];
			if (sc.HasMember("x") && sc["x"].IsNumber()) opt.scale.first = sc["x"].GetFloat();
			if (sc.HasMember("y") && sc["y"].IsNumber()) opt.scale.second = sc["y"].GetFloat();
		}
		if (ef.HasMember("parameters") && ef["parameters"].IsObject()) {
			for (auto it = ef["parameters"].MemberBegin(); it != ef["parameters"].MemberEnd(); ++it) {
				if (it->value.IsNumber()) {
					opt.parameters.emplace(it->name.GetString(), it->value.GetFloat());
				}
			}
		}
		out.effects.push_back(std::move(opt));
	}

	if (out.effects.empty()) {
		return false;
	}

	auto boolFlag = [&](const char* key, Magpie::ScalingFlags flag, bool defaultVal) {
		bool val = defaultVal;
		if (obj.HasMember(key) && obj[key].IsBool()) {
			val = obj[key].GetBool();
		}
		if (val) {
			out.flags |= flag;
		} else {
			out.flags &= ~flag;
		}
	};

	boolFlag("windowedMode", Magpie::ScalingFlags::WindowedMode, false);
	boolFlag("disableDirectFlip", Magpie::ScalingFlags::DisableDirectFlip, false);
	boolFlag("disableTopmost", Magpie::ScalingFlags::DisableTopmost, false);
	boolFlag("adjustCursorSpeed", Magpie::ScalingFlags::AdjustCursorSpeed, true);
	boolFlag("allowScalingMaximized", Magpie::ScalingFlags::AllowScalingMaximized, false);
	boolFlag("simulateExclusiveFullscreen", Magpie::ScalingFlags::SimulateExclusiveFullscreen, false);
	boolFlag("is3DGameMode", Magpie::ScalingFlags::Is3DGameMode, false);
	boolFlag("captureTitleBar", Magpie::ScalingFlags::CaptureTitleBar, false);
	boolFlag("disableFP16", Magpie::ScalingFlags::DisableFP16, false);

	if (g_forceDisableCaches.load(std::memory_order_relaxed)) {
		out.IsEffectCacheDisabled(true);
		out.IsFontCacheDisabled(true);
	}
	out.IsTouchSupportEnabled(false);

	if (obj.HasMember("captureMethod") && obj["captureMethod"].IsString()) {
		out.captureMethod = ParseCaptureMethod(obj["captureMethod"].GetString());
	}
	if (obj.HasMember("multiMonitorUsage") && obj["multiMonitorUsage"].IsString()) {
		out.multiMonitorUsage = ParseMultiMonitor(obj["multiMonitorUsage"].GetString());
	}
	if (obj.HasMember("outputAlignment") && obj["outputAlignment"].IsString()) {
		out.outputAlignment = ParseAlignment(obj["outputAlignment"].GetString());
	}
	if (obj.HasMember("cursorInterpolationMode") && obj["cursorInterpolationMode"].IsString()) {
		out.cursorInterpolationMode = ParseCursorInterp(obj["cursorInterpolationMode"].GetString());
	}
	if (obj.HasMember("duplicateFrameDetectionMode") && obj["duplicateFrameDetectionMode"].IsString()) {
		out.duplicateFrameDetectionMode = ParseDupFrame(obj["duplicateFrameDetectionMode"].GetString());
	}
	if (obj.HasMember("maxFrameRate") && obj["maxFrameRate"].IsNumber() && obj["maxFrameRate"].GetFloat() > 0.0f) {
		out.maxFrameRate = obj["maxFrameRate"].GetFloat();
	}
	if (obj.HasMember("cursorScaleFactor") && obj["cursorScaleFactor"].IsNumber() && obj["cursorScaleFactor"].GetFloat() >= 0.0f) {
		out.cursorScaleFactor = obj["cursorScaleFactor"].GetFloat();
	}
	if (obj.HasMember("initialWindowedScaleFactor") && obj["initialWindowedScaleFactor"].IsNumber() && obj["initialWindowedScaleFactor"].GetFloat() >= 0.0f) {
		out.initialWindowedScaleFactor = obj["initialWindowedScaleFactor"].GetFloat();
	}

	if (obj.HasMember("exemptHwnd") && obj["exemptHwnd"].IsUint64()) {
		out.exemptOverlayHwnd = reinterpret_cast<HWND>(static_cast<uintptr_t>(obj["exemptHwnd"].GetUint64()));
	}

	out.fullscreenInitialToolbarState = Magpie::ToolbarState::Off;
	out.windowedInitialToolbarState = Magpie::ToolbarState::Off;
	out.overlayOptions.scaleShortcut = "-";
	out.overlayOptions.windowedModeScaleShortcut = "-";
	out.overlayOptions.takeScreenshotShortcut = "-";
	out.showToast = &OnScalingToast;
	out.showError = &OnScalingError;
	out.save = &OnScalingSave;
	out.onDestRectChanged = &OnDestRectChanged;
	return true;
}

bool ParseJsonLine(std::string_view line, IpcCommand& out) noexcept {
	rapidjson::Document doc;
	doc.Parse(line.data(), line.size());
	if (doc.HasParseError() || !doc.IsObject() || !doc.HasMember("cmd") || !doc["cmd"].IsString()) {
		return false;
	}
	out.cmd = doc["cmd"].GetString();
	if (doc.HasMember("gen") && doc["gen"].IsUint64()) {
		out.gen = doc["gen"].GetUint64();
	}
	if (out.cmd == "start") {
		if (!doc.HasMember("hwnd") || !doc["hwnd"].IsUint64() || !doc.HasMember("options")) {
			return false;
		}
		out.hwnd = reinterpret_cast<HWND>(static_cast<uintptr_t>(doc["hwnd"].GetUint64()));
		if (doc.HasMember("force") && doc["force"].IsBool()) {
			out.force = doc["force"].GetBool();
		}
		return ParseScalingOptions(doc["options"], out.options);
	}
	if (out.cmd == "toggle" && doc.HasMember("windowed") && doc["windowed"].IsBool()) {
		out.windowed = doc["windowed"].GetBool();
	}
	if (out.cmd == "setExemptHwnd") {
		if (!doc.HasMember("hwnd") || !doc["hwnd"].IsUint64()) {
			return false;
		}
		out.hwnd = reinterpret_cast<HWND>(static_cast<uintptr_t>(doc["hwnd"].GetUint64()));
		return true;
	}
	return out.cmd == "stop" || out.cmd == "toggle" || out.cmd == "shutdown";
}

void IpcReaderProc(DWORD mainThreadId) noexcept {
	wil::unique_handle readEvent(CreateEventW(nullptr, TRUE, FALSE, nullptr));
	if (!readEvent) {
		PostThreadMessageW(mainThreadId, WM_APP_PARENT_EXIT, 0, 0);
		return;
	}

	std::string pending;
	char buf[4096];
	HANDLE waits[2] = { readEvent.get(), g_stopEvent };

	for (;;) {
		ResetEvent(readEvent.get());
		OVERLAPPED ov{};
		ov.hEvent = readEvent.get();
		DWORD readBytes = 0;
		BOOL ok = ReadFile(g_pipe, buf, sizeof(buf), &readBytes, &ov);
		if (!ok) {
			DWORD err = GetLastError();
			if (err == ERROR_IO_PENDING) {
				DWORD waitRes = WaitForMultipleObjects(2, waits, FALSE, INFINITE);
				if (waitRes != WAIT_OBJECT_0) {
					break;
				}
				if (!GetOverlappedResult(g_pipe, &ov, &readBytes, FALSE)) {
					break;
				}
			} else {
				break;
			}
		}

		if (readBytes == 0) {
			break;
		}
		pending.append(buf, readBytes);

		size_t pos = 0;
		while ((pos = pending.find('\n')) != std::string::npos) {
			std::string line = pending.substr(0, pos);
			pending.erase(0, pos + 1);
			if (!line.empty() && line.back() == '\r') {
				line.pop_back();
			}
			if (line.empty()) {
				continue;
			}
			IpcCommand cmd;
			if (ParseJsonLine(line, cmd)) {
				{
					std::lock_guard lock(g_queueMutex);
					g_cmdQueue.push(std::move(cmd));
				}
				PostThreadMessageW(mainThreadId, WM_APP_IPC, 0, 0);
			} else {
				EmitError(g_currentGen.load(std::memory_order_relaxed), "InvalidCommand", "Invalid IPC command JSON");
			}
		}
	}

	PostThreadMessageW(mainThreadId, WM_APP_PARENT_EXIT, 0, 0);
}

void ParentWatcherProc(DWORD parentPid, DWORD mainThreadId) noexcept {
	wil::unique_process_handle hParent(OpenProcess(SYNCHRONIZE, FALSE, parentPid));
	if (!hParent) {
		PostThreadMessageW(mainThreadId, WM_APP_PARENT_EXIT, 0, 0);
		return;
	}
	HANDLE waits[2] = { hParent.get(), g_stopEvent };
	DWORD waitRes = WaitForMultipleObjects(2, waits, FALSE, INFINITE);
	if (waitRes == WAIT_OBJECT_0) {
		PostThreadMessageW(mainThreadId, WM_APP_PARENT_EXIT, 0, 0);
	}
}

struct CliArgs {
	std::wstring pipeName;
	fs::path cacheDir;
	fs::path logsDir;
	DWORD parentPid = 0;
};

CliArgs ParseCli() noexcept {
	CliArgs args;
	int argc = 0;
	LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
	if (!argv) {
		return args;
	}
	for (int i = 1; i + 1 < argc; ++i) {
		std::wstring_view key(argv[i]);
		if (key == L"--pipe") {
			args.pipeName = argv[++i];
		} else if (key == L"--cache-dir") {
			args.cacheDir = argv[++i];
		} else if (key == L"--logs-dir") {
			args.logsDir = argv[++i];
		} else if (key == L"--parent-pid") {
			args.parentPid = static_cast<DWORD>(_wtoi(argv[++i]));
		}
	}
	LocalFree(argv);
	return args;
}

HANDLE ConnectPipe(const std::wstring& pipeName) noexcept {
	for (int attempt = 0; attempt < 20; ++attempt) {
		HANDLE h = CreateFileW(
			pipeName.c_str(),
			GENERIC_READ | GENERIC_WRITE,
			0,
			nullptr,
			OPEN_EXISTING,
			FILE_FLAG_OVERLAPPED,
			nullptr
		);
		if (h != INVALID_HANDLE_VALUE) {
			return h;
		}
		if (GetLastError() == ERROR_PIPE_BUSY) {
			WaitNamedPipeW(pipeName.c_str(), 1000);
		} else {
			Sleep(100);
		}
	}
	return INVALID_HANDLE_VALUE;
}

} // namespace

int APIENTRY wWinMain(HINSTANCE, HINSTANCE, LPWSTR, int) {
	IncreaseTimerResolution();

	const CliArgs cli = ParseCli();
	if (cli.pipeName.empty()) {
		return 2;
	}

	const fs::path exeDir = GetExeDir();
	const fs::path effectsDir = exeDir / Magpie::CommonSharedConstants::EFFECTS_DIR;
	const fs::path cacheBase = cli.cacheDir.empty() ? (exeDir / L"runtime") : cli.cacheDir;
	const fs::path logsBase = cli.logsDir.empty() ? (cacheBase / Magpie::CommonSharedConstants::LOGS_DIR) : cli.logsDir;

	std::error_code ec;
	fs::create_directories(cacheBase / Magpie::CommonSharedConstants::CACHE_DIR, ec);
	fs::create_directories(logsBase, ec);

	if (CreateDirectoryJunction(cacheBase / Magpie::CommonSharedConstants::EFFECTS_DIR, effectsDir)) {
		SetCurrentDirectoryW(cacheBase.c_str());
	} else {
		SetCurrentDirectoryW(exeDir.c_str());
		g_forceDisableCaches.store(true, std::memory_order_relaxed);
	}

	Magpie::Logger::Get().Initialize(
		spdlog::level::info,
		(logsBase / L"visor-magpie.log").native(),
		262144,
		2
	);
	if (g_forceDisableCaches.load(std::memory_order_relaxed)) {
		Magpie::Logger::Get().Warn("CreateDirectoryJunction fallo: caches de efectos y fuentes desactivadas");
	}

	winrt::init_apartment(winrt::apartment_type::single_threaded);

	g_pipe = ConnectPipe(cli.pipeName);
	if (g_pipe == INVALID_HANDLE_VALUE) {
		Magpie::Logger::Get().Win32Error("ConnectPipe failed");
		Magpie::Logger::Get().Flush();
		return 3;
	}

	wil::unique_handle stopEvent(CreateEventW(nullptr, TRUE, FALSE, nullptr));
	if (!stopEvent) {
		CloseHandle(g_pipe);
		return 4;
	}
	g_stopEvent = stopEvent.get();

	// Ensure message queue exists before spawning worker threads.
	MSG msg{};
	PeekMessageW(&msg, nullptr, WM_USER, WM_USER, PM_NOREMOVE);
	const DWORD mainThreadId = GetCurrentThreadId();

	Magpie::ScalingRuntime runtime;
	runtime.StateChanged([](Magpie::ScalingState s) {
		EmitState(s);
	});

	std::thread ipcThread(IpcReaderProc, mainThreadId);
	std::thread parentThread;
	if (cli.parentPid != 0) {
		parentThread = std::thread(ParentWatcherProc, cli.parentPid, mainThreadId);
	}

	EmitReady(effectsDir, HasCunnyEffects(effectsDir), !g_forceDisableCaches.load(std::memory_order_relaxed));

	while (GetMessageW(&msg, nullptr, 0, 0) > 0) {
		if (msg.message == WM_APP_PARENT_EXIT) {
			runtime.Stop();
			PostQuitMessage(0);
			continue;
		}
		if (msg.message == WM_APP_IPC) {
			std::queue<IpcCommand> batch;
			{
				std::lock_guard lock(g_queueMutex);
				std::swap(batch, g_cmdQueue);
			}
			while (!batch.empty()) {
				IpcCommand cmd = std::move(batch.front());
				batch.pop();
				if (cmd.cmd == "start") {
					if (cmd.gen != 0) {
						g_currentGen.store(cmd.gen, std::memory_order_relaxed);
					}
					if (!IsWindow(cmd.hwnd)) {
						EmitError(g_currentGen.load(std::memory_order_relaxed), "InvalidSourceWindow", "Invalid source HWND");
					} else {
						runtime.Start(cmd.hwnd, std::move(cmd.options), cmd.force);
					}
				} else if (cmd.cmd == "stop") {
					if (cmd.gen != 0) {
						g_currentGen.store(cmd.gen, std::memory_order_relaxed);
					}
					runtime.Stop();
				} else if (cmd.cmd == "toggle") {
					runtime.ToggleScaling(cmd.windowed);
				} else if (cmd.cmd == "setExemptHwnd") {
					runtime.SetExemptOverlayHwnd(cmd.hwnd);
				} else if (cmd.cmd == "shutdown") {
					runtime.Stop();
					PostQuitMessage(0);
				}
			}
			continue;
		}
		TranslateMessage(&msg);
		DispatchMessageW(&msg);
	}

	SetEvent(stopEvent.get());
	{
		std::lock_guard lock(g_writeMutex);
		if (g_pipe != INVALID_HANDLE_VALUE) {
			CancelIoEx(g_pipe, nullptr);
			CloseHandle(g_pipe);
			g_pipe = INVALID_HANDLE_VALUE;
		}
	}
	if (ipcThread.joinable()) {
		ipcThread.join();
	}
	if (parentThread.joinable()) {
		parentThread.join();
	}

	Magpie::Logger::Get().Flush();
	return 0;
}
