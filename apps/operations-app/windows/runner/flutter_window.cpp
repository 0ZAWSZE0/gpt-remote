#include "flutter_window.h"

#include <flutter/standard_method_codec.h>
#include <shellapi.h>
#include <windows.h>

#include <optional>
#include <string>
#include <variant>
#include <vector>

#include "flutter/generated_plugin_registrant.h"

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
  recovery_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(), "gpt_remote/recovery",
          &flutter::StandardMethodCodec::GetInstance());
  recovery_channel_->SetMethodCallHandler(
      [](const flutter::MethodCall<flutter::EncodableValue>& call,
         std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
             result) {
        if (call.method_name() == "openSupervisorLog") {
          const DWORD required = GetEnvironmentVariableW(
              L"LOCALAPPDATA", nullptr, 0);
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
        if (call.method_name() != "launch") {
          result->NotImplemented();
          return;
        }
        const auto* uri = std::get_if<std::string>(call.arguments());
        if (uri == nullptr) {
          result->Error("invalid_recovery_uri", "Recovery URI must be a string.");
          return;
        }
        if (*uri != "gptremote-recovery://start" &&
            *uri != "gptremote-recovery://restart") {
          result->Error("invalid_recovery_uri",
                        "Only fixed recovery actions are allowed.");
          return;
        }

        const int wide_length = MultiByteToWideChar(
            CP_UTF8, MB_ERR_INVALID_CHARS, uri->c_str(), -1, nullptr, 0);
        if (wide_length == 0) {
          result->Error("invalid_recovery_uri",
                        "Recovery URI is not valid UTF-8.");
          return;
        }
        std::vector<wchar_t> wide_uri(static_cast<size_t>(wide_length));
        MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, uri->c_str(), -1,
                            wide_uri.data(), wide_length);
        const HINSTANCE launch_result =
            ShellExecuteW(nullptr, L"open", wide_uri.data(), nullptr, nullptr,
                          SW_SHOWNORMAL);
        if (reinterpret_cast<INT_PTR>(launch_result) <= 32) {
          result->Error("recovery_launch_failed",
                        "The fixed recovery URI handler is not registered.");
          return;
        }
        result->Success(flutter::EncodableValue("launched"));
      });
  SetChildContent(flutter_controller_->view()->GetNativeWindow());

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
  if (recovery_channel_) {
    recovery_channel_->SetMethodCallHandler(nullptr);
    recovery_channel_ = nullptr;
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
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
