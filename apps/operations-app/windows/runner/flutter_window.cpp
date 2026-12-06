#include "flutter_window.h"

#include <flutter/method_result_functions.h>
#include <flutter/standard_method_codec.h>
#include <shellapi.h>
#include <windows.h>

#include <cstdint>
#include <optional>
#include <string>
#include <variant>
#include <vector>

#include "flutter/generated_plugin_registrant.h"

namespace {

constexpr UINT kMsgSupervisorEnsureStartedDone = WM_APP + 1;
constexpr UINT kMsgSupervisorShutdownDone = WM_APP + 2;

struct PendingSupervisorEnsureStarted {
  std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result;
  SupervisorLaunchResult launch;
};

struct PendingSupervisorShutdown {
  std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result;
  SupervisorShutdownResult shutdown;
};

}  // namespace

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  // The size here must match the window dimensions to avoid unnecessary surface
  // creation / destruction in the startup path.
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  // Ensure that basic setup of the controller was successful.
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());
  window_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(), "gpt_remote/window",
          &flutter::StandardMethodCodec::GetInstance());
  window_channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                 result) {
        const std::string& method = call.method_name();
        if (method == "openSupervisorLog") {
          const DWORD required =
              GetEnvironmentVariableW(L"LOCALAPPDATA", nullptr, 0);
          if (required == 0) {
            result->Error("log_path_unavailable",
                          "LOCALAPPDATA is unavailable.");
            return;
          }
          std::vector<wchar_t> local_app_data(required);
          const DWORD copied = GetEnvironmentVariableW(
              L"LOCALAPPDATA", local_app_data.data(), required);
          if (copied == 0 || copied >= required) {
            result->Error("log_path_unavailable",
                          "LOCALAPPDATA could not be read.");
            return;
          }
          std::wstring log_path(local_app_data.data(), copied);
          log_path += L"\\GPT Remote Operations\\logs\\supervisor.log";
          if (GetFileAttributesW(log_path.c_str()) ==
              INVALID_FILE_ATTRIBUTES) {
            result->Error(
                "supervisor_log_missing",
                "The fixed Supervisor log does not exist yet. Start the "
                "Service Supervisor and retry.");
            return;
          }
          const HINSTANCE open_result = ShellExecuteW(
              nullptr, L"open", log_path.c_str(), nullptr, nullptr,
              SW_SHOWNORMAL);
          if (reinterpret_cast<INT_PTR>(open_result) <= 32) {
            result->Error("supervisor_log_open_failed",
                          "The Supervisor log could not be opened.");
            return;
          }
          result->Success(flutter::EncodableValue("opened"));
          return;
        }
        HWND window = GetHandle();
        if (window == nullptr) {
          result->Error("window_unavailable",
                        "The application window is unavailable.");
          return;
        }
        if (method == "beginDrag") {
          ::ReleaseCapture();
          ::SendMessageW(window, WM_NCLBUTTONDOWN, HTCAPTION, 0);
          result->Success(flutter::EncodableValue());
          return;
        }
        if (method == "minimize") {
          ::ShowWindow(window, SW_MINIMIZE);
          result->Success(flutter::EncodableValue());
          return;
        }
        if (method == "toggleMaximize") {
          ::ShowWindow(window, ::IsZoomed(window) ? SW_RESTORE : SW_MAXIMIZE);
          result->Success(flutter::EncodableValue());
          return;
        }
        if (method == "close") {
          if (!::PostMessageW(window, WM_CLOSE, 0, 0)) {
            result->Error("window_close_failed",
                          "The application window could not be closed.");
            return;
          }
          result->Success(flutter::EncodableValue());
          return;
        }
        if (method == "openWebUi") {
          const auto* arguments =
              std::get_if<flutter::EncodableMap>(call.arguments());
          if (arguments == nullptr) {
            result->Error("invalid_web_ui_target",
                          "The WebUI target must be a port.");
            return;
          }
          const auto port_it =
              arguments->find(flutter::EncodableValue("port"));
          if (port_it == arguments->end()) {
            result->Error("invalid_web_ui_target",
                          "The WebUI target must include a port.");
            return;
          }
          int64_t port = 0;
          if (const auto* int_value =
                  std::get_if<int32_t>(&port_it->second)) {
            port = *int_value;
          } else if (const auto* wide_value =
                         std::get_if<int64_t>(&port_it->second)) {
            port = *wide_value;
          }
          if (port < 1 || port > 65535) {
            result->Error("invalid_web_ui_target",
                          "The WebUI port must be between 1 and 65535.");
            return;
          }
          const std::wstring url =
              L"http://127.0.0.1:" + std::to_wstring(port) + L"/";
          const HINSTANCE open_result = ShellExecuteW(
              nullptr, L"open", url.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
          if (reinterpret_cast<INT_PTR>(open_result) <= 32) {
            result->Error("web_ui_open_failed",
                          "The local WebUI could not be opened.");
            return;
          }
          result->Success(flutter::EncodableValue());
          return;
        }
        result->NotImplemented();
      });
  SetChildContent(flutter_controller_->view()->GetNativeWindow());
  supervisor_process_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(),
          "gpt_remote/supervisor_process",
          &flutter::StandardMethodCodec::GetInstance());
  supervisor_process_channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                 result) {
        HWND window = GetHandle();
        if (window == nullptr) {
          result->Error("window_unavailable",
                        "The application window is unavailable.");
          return;
        }
        if (call.method_name() == "ensureStarted" ||
            call.method_name() == "restartSupervisor") {
          const bool is_restart = call.method_name() == "restartSupervisor";
          if (supervisor_worker_thread_.joinable()) {
            supervisor_worker_thread_.join();
          }
          auto* raw_result = result.release();
          supervisor_worker_thread_ =
              std::thread([this, window, raw_result, is_restart]() {
                std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                    owned_result(raw_result);
                SupervisorLaunchResult launch =
                    is_restart
                        ? supervisor_process_manager_.RestartSupervisor(8000)
                        : supervisor_process_manager_.EnsureStarted();
                auto* payload = new PendingSupervisorEnsureStarted{
                    std::move(owned_result),
                    std::move(launch),
                };
                if (!::PostMessageW(window, kMsgSupervisorEnsureStartedDone, 0,
                                    reinterpret_cast<LPARAM>(payload))) {
                  delete payload;
                }
              });
          return;
        }
        if (call.method_name() == "shutdownSupervisorAndExit") {
          closing_ = true;
          if (supervisor_shutdown_thread_.joinable()) {
            supervisor_shutdown_thread_.join();
          }
          auto* raw_result = result.release();
          supervisor_shutdown_thread_ =
              std::thread([this, window, raw_result]() {
                std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                    owned_result(raw_result);
                SupervisorShutdownResult shutdown =
                    supervisor_process_manager_.ShutdownAndClose(8000);
                auto* payload = new PendingSupervisorShutdown{
                    std::move(owned_result),
                    shutdown,
                };
                if (!::PostMessageW(window, kMsgSupervisorShutdownDone, 0,
                                    reinterpret_cast<LPARAM>(payload))) {
                  delete payload;
                }
              });
          return;
        }
        result->NotImplemented();
      });

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  if (supervisor_worker_thread_.joinable()) {
    supervisor_worker_thread_.join();
  }
  if (supervisor_shutdown_thread_.joinable()) {
    supervisor_shutdown_thread_.join();
  }
  if (supervisor_process_channel_) {
    supervisor_process_channel_->SetMethodCallHandler(nullptr);
    supervisor_process_channel_ = nullptr;
  }
  if (window_channel_) {
    window_channel_->SetMethodCallHandler(nullptr);
    window_channel_ = nullptr;
  }
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  // Give Flutter, including plugins, an opportunity to handle window messages.
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_CLOSE: {
      if (force_close_ready_) {
        break;
      }
      if (closing_) {
        return 0;
      }
      if (!window_channel_) {
        break;
      }
      closing_ = true;
      auto result_handler = std::make_unique<
          flutter::MethodResultFunctions<flutter::EncodableValue>>(
          [this](const flutter::EncodableValue* success_value) {
            if (success_value != nullptr) {
              if (const auto* should_close = std::get_if<bool>(success_value);
                  should_close != nullptr && !*should_close) {
                closing_ = false;
              }
            }
          },
          [this, hwnd](const std::string& /*error_code*/,
                       const std::string& /*error_message*/,
                       const flutter::EncodableValue* /*error_details*/) {
            closing_ = false;
            force_close_ready_ = true;
            ::PostMessageW(hwnd, WM_CLOSE, 0, 0);
          },
          [this, hwnd]() {
            closing_ = false;
            force_close_ready_ = true;
            ::PostMessageW(hwnd, WM_CLOSE, 0, 0);
          });
      window_channel_->InvokeMethod("onCloseRequested", nullptr,
                                    std::move(result_handler));
      return 0;
    }
    case kMsgSupervisorEnsureStartedDone: {
      std::unique_ptr<PendingSupervisorEnsureStarted> payload(
          reinterpret_cast<PendingSupervisorEnsureStarted*>(lparam));
      if (payload && payload->result) {
        if (payload->launch.ok) {
          flutter::EncodableMap response;
          response[flutter::EncodableValue("status")] =
              flutter::EncodableValue(payload->launch.already_running
                                          ? "already_running"
                                          : "started");
          response[flutter::EncodableValue("pid")] =
              flutter::EncodableValue(static_cast<int64_t>(payload->launch.pid));
          payload->result->Success(flutter::EncodableValue(response));
        } else {
          payload->result->Error(payload->launch.error_code,
                                 payload->launch.error_message);
        }
      }
      return 0;
    }
    case kMsgSupervisorShutdownDone: {
      std::unique_ptr<PendingSupervisorShutdown> payload(
          reinterpret_cast<PendingSupervisorShutdown*>(lparam));
      if (payload && payload->result) {
        flutter::EncodableMap response;
        response[flutter::EncodableValue("exitedGracefully")] =
            flutter::EncodableValue(payload->shutdown.exited_gracefully);
        response[flutter::EncodableValue("forcedJobClose")] =
            flutter::EncodableValue(payload->shutdown.forced_job_close);
        payload->result->Success(flutter::EncodableValue(response));
      }
      force_close_ready_ = true;
      ::DestroyWindow(hwnd);
      return 0;
    }
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
