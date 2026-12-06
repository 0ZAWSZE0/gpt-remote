#include "supervisor_process_manager.h"

#include <sddl.h>

#include <algorithm>
#include <chrono>
#include <filesystem>
#include <thread>
#include <vector>

namespace {

constexpr wchar_t kSupervisorExeName[] = L"gpt-remote-service-supervisor.exe";
constexpr DWORD kPipeTimeoutMs = 2000;
constexpr DWORD kShutdownWaitMs = 5000;
constexpr DWORD kMaxControlFrameBytes = 1024;

std::wstring GetEnvVar(const wchar_t* name) {
  const DWORD required = ::GetEnvironmentVariableW(name, nullptr, 0);
  if (required == 0) {
    return L"";
  }
  std::vector<wchar_t> buffer(required);
  const DWORD copied = ::GetEnvironmentVariableW(name, buffer.data(), required);
  if (copied == 0 || copied >= required) {
    return L"";
  }
  return std::wstring(buffer.data(), copied);
}

bool FileExists(const std::filesystem::path& path) {
  const DWORD attrs = ::GetFileAttributesW(path.c_str());
  return attrs != INVALID_FILE_ATTRIBUTES &&
         (attrs & FILE_ATTRIBUTE_DIRECTORY) == 0;
}

std::wstring CurrentModuleDirectory() {
  std::vector<wchar_t> buffer(MAX_PATH);
  for (;;) {
    const DWORD len = ::GetModuleFileNameW(
        nullptr, buffer.data(), static_cast<DWORD>(buffer.size()));
    if (len == 0) {
      return L"";
    }
    if (len < buffer.size()) {
      std::filesystem::path module_path(std::wstring(buffer.data(), len));
      return module_path.parent_path().wstring();
    }
    buffer.resize(buffer.size() * 2);
  }
}

std::wstring CurrentUserSidString() {
  HANDLE token = nullptr;
  if (!::OpenProcessToken(::GetCurrentProcess(), TOKEN_QUERY, &token)) {
    return L"";
  }
  DWORD needed = 0;
  ::GetTokenInformation(token, TokenUser, nullptr, 0, &needed);
  if (needed == 0) {
    ::CloseHandle(token);
    return L"";
  }
  std::vector<BYTE> buffer(needed);
  if (!::GetTokenInformation(token, TokenUser, buffer.data(), needed,
                             &needed)) {
    ::CloseHandle(token);
    return L"";
  }
  ::CloseHandle(token);

  const auto* user = reinterpret_cast<const TOKEN_USER*>(buffer.data());
  LPWSTR raw_sid = nullptr;
  if (!::ConvertSidToStringSidW(user->User.Sid, &raw_sid) ||
      raw_sid == nullptr) {
    return L"";
  }
  std::wstring sid(raw_sid);
  ::LocalFree(raw_sid);
  std::replace(sid.begin(), sid.end(), L' ', L'_');
  return sid;
}

enum class PipeConnectStatus {
  kConnected,
  kNotFound,
  kError,
};

PipeConnectStatus ConnectControlPipe(const std::wstring& pipe_name,
                                     HANDLE* out_handle) {
  *out_handle = INVALID_HANDLE_VALUE;
  const auto deadline = std::chrono::steady_clock::now() +
                        std::chrono::milliseconds(kPipeTimeoutMs);
  for (;;) {
    HANDLE pipe = ::CreateFileW(pipe_name.c_str(), GENERIC_READ | GENERIC_WRITE,
                                0, nullptr, OPEN_EXISTING,
                                FILE_ATTRIBUTE_NORMAL, nullptr);
    if (pipe != INVALID_HANDLE_VALUE) {
      *out_handle = pipe;
      return PipeConnectStatus::kConnected;
    }
    const DWORD err = ::GetLastError();
    if (err == ERROR_FILE_NOT_FOUND) {
      return PipeConnectStatus::kNotFound;
    }
    if (err == ERROR_PIPE_BUSY) {
      const auto now = std::chrono::steady_clock::now();
      if (now >= deadline) {
        return PipeConnectStatus::kError;
      }
      const auto remaining_ms =
          std::chrono::duration_cast<std::chrono::milliseconds>(deadline - now)
              .count();
      ::WaitNamedPipeW(pipe_name.c_str(),
                       static_cast<DWORD>(std::max<long long>(remaining_ms, 1)));
      continue;
    }
    return PipeConnectStatus::kError;
  }
}

bool SendControlRequest(const std::wstring& pipe_name,
                        const std::string& payload, std::string* response_out,
                        bool* pipe_not_found) {
  *pipe_not_found = false;
  HANDLE pipe = INVALID_HANDLE_VALUE;
  const PipeConnectStatus status = ConnectControlPipe(pipe_name, &pipe);
  if (status == PipeConnectStatus::kNotFound) {
    *pipe_not_found = true;
    return false;
  }
  if (status != PipeConnectStatus::kConnected) {
    return false;
  }

  DWORD written = 0;
  const BOOL write_ok = ::WriteFile(
      pipe, payload.data(), static_cast<DWORD>(payload.size()), &written,
      nullptr);
  if (!write_ok || written != payload.size()) {
    ::CloseHandle(pipe);
    return false;
  }

  const auto deadline = std::chrono::steady_clock::now() +
                        std::chrono::milliseconds(kPipeTimeoutMs);
  for (;;) {
    DWORD available = 0;
    if (!::PeekNamedPipe(pipe, nullptr, 0, nullptr, &available, nullptr)) {
      ::CloseHandle(pipe);
      return false;
    }
    if (available > 0) {
      break;
    }
    if (std::chrono::steady_clock::now() >= deadline) {
      ::CloseHandle(pipe);
      return false;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(10));
  }

  std::vector<char> buffer(kMaxControlFrameBytes + 1, 0);
  DWORD read_bytes = 0;
  const BOOL read_ok = ::ReadFile(
      pipe, buffer.data(), static_cast<DWORD>(buffer.size() - 1), &read_bytes,
      nullptr);
  ::CloseHandle(pipe);
  if (!read_ok || read_bytes == 0) {
    return false;
  }
  response_out->assign(buffer.data(), read_bytes);
  return true;
}

std::string ExtractJsonStringField(const std::string& json,
                                   const std::string& field_name) {
  const std::string key = "\"" + field_name + "\"";
  const size_t key_pos = json.find(key);
  if (key_pos == std::string::npos) {
    return "";
  }
  const size_t colon_pos = json.find(':', key_pos + key.size());
  if (colon_pos == std::string::npos) {
    return "";
  }
  const size_t first_quote = json.find('"', colon_pos + 1);
  if (first_quote == std::string::npos) {
    return "";
  }
  const size_t second_quote = json.find('"', first_quote + 1);
  if (second_quote == std::string::npos) {
    return "";
  }
  return json.substr(first_quote + 1, second_quote - first_quote - 1);
}

bool RequestControlPipeShutdown(const std::wstring& pipe_name) {
  if (pipe_name.empty()) {
    return false;
  }

  std::string status_response;
  bool pipe_not_found = false;
  if (!SendControlRequest(pipe_name, "{\"type\":\"status\"}\n",
                          &status_response, &pipe_not_found)) {
    return false;
  }

  const std::string instance_id =
      ExtractJsonStringField(status_response, "instanceId");
  if (instance_id.empty()) {
    return false;
  }

  std::string shutdown_response;
  const std::string shutdown_payload =
      "{\"type\":\"shutdown\",\"instanceId\":\"" + instance_id + "\"}\n";
  if (SendControlRequest(pipe_name, shutdown_payload, &shutdown_response,
                         &pipe_not_found)) {
    return true;
  }
  if (pipe_not_found) {
    std::this_thread::sleep_for(std::chrono::milliseconds(25));
    return SendControlRequest(pipe_name, shutdown_payload, &shutdown_response,
                              &pipe_not_found);
  }
  return false;
}

void ShutdownPreExistingSupervisorIfRunning(const std::wstring& pipe_name) {
  if (!RequestControlPipeShutdown(pipe_name)) {
    return;
  }

  // Wait briefly for the pre-existing Service Supervisor to tear down its
  // control pipe and release its single-instance guard before spawning the new
  // bound child process.
  const auto deadline = std::chrono::steady_clock::now() +
                        std::chrono::milliseconds(kShutdownWaitMs);
  while (std::chrono::steady_clock::now() < deadline) {
    HANDLE probe = ::CreateFileW(pipe_name.c_str(), GENERIC_READ | GENERIC_WRITE,
                                 0, nullptr, OPEN_EXISTING,
                                 FILE_ATTRIBUTE_NORMAL, nullptr);
    if (probe != INVALID_HANDLE_VALUE) {
      ::CloseHandle(probe);
    } else if (::GetLastError() == ERROR_FILE_NOT_FOUND) {
      break;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(50));
  }
}

SupervisorLaunchResult MakeSuccessResult(bool already_running, DWORD pid) {
  SupervisorLaunchResult result;
  result.ok = true;
  result.already_running = already_running;
  result.pid = pid;
  return result;
}

SupervisorLaunchResult MakeErrorResult(std::string error_code,
                                       std::string error_message) {
  SupervisorLaunchResult result;
  result.ok = false;
  result.error_code = std::move(error_code);
  result.error_message = std::move(error_message);
  return result;
}

std::string FormatWin32Error(const char* prefix, DWORD error_code) {
  return std::string(prefix) + " (Win32 error " + std::to_string(error_code) +
         ")";
}

void CleanupFailedSpawn(PROCESS_INFORMATION& process_info) {
  ::TerminateProcess(process_info.hProcess, 1);
  ::CloseHandle(process_info.hThread);
  ::CloseHandle(process_info.hProcess);
}

}  // namespace

SupervisorProcessManager::~SupervisorProcessManager() {
  std::lock_guard<std::mutex> lock(mutex_);
  CloseBoundProcessHandle();
  CloseJobHandleLocked();
}

bool SupervisorProcessManager::IsBoundProcessRunning() const {
  std::lock_guard<std::mutex> lock(mutex_);
  if (process_handle_ == nullptr) {
    return false;
  }
  return ::WaitForSingleObject(process_handle_, 0) == WAIT_TIMEOUT;
}

std::wstring SupervisorProcessManager::ResolveControlPipeName() {
  const std::wstring override_pipe =
      GetEnvVar(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE");
  if (!override_pipe.empty()) {
    return override_pipe;
  }
  const std::wstring sid = CurrentUserSidString();
  if (sid.empty()) {
    return L"";
  }
  return L"\\\\.\\pipe\\GPTRemoteOperations." + sid + L".supervisor-control";
}

std::wstring SupervisorProcessManager::ResolveSupervisorExecutablePath() {
  for (const wchar_t* env_name :
       {L"GPT_REMOTE_SUPERVISOR_EXE",
        L"GPT_REMOTE_OPERATIONS_SUPERVISOR_PATH"}) {
    const std::wstring env_path = GetEnvVar(env_name);
    if (!env_path.empty() && FileExists(env_path)) {
      return env_path;
    }
  }

  const std::wstring module_dir = CurrentModuleDirectory();
  if (module_dir.empty()) {
    return L"";
  }

  const std::filesystem::path exe_dir(module_dir);
  const std::filesystem::path sibling = exe_dir / kSupervisorExeName;
  if (FileExists(sibling)) {
    return sibling.wstring();
  }

  std::filesystem::path probe = exe_dir;
  for (int depth = 0; depth < 8; ++depth) {
#ifdef _DEBUG
    const std::filesystem::path primary =
        probe / L"apps" / L"service-supervisor" / L"target" / L"debug" /
        kSupervisorExeName;
    const std::filesystem::path secondary =
        probe / L"apps" / L"service-supervisor" / L"target" / L"release" /
        kSupervisorExeName;
#else
    const std::filesystem::path primary =
        probe / L"apps" / L"service-supervisor" / L"target" / L"release" /
        kSupervisorExeName;
    const std::filesystem::path secondary =
        probe / L"apps" / L"service-supervisor" / L"target" / L"debug" /
        kSupervisorExeName;
#endif
    if (FileExists(primary)) {
      return primary.wstring();
    }
    if (FileExists(secondary)) {
      return secondary.wstring();
    }
    if (!probe.has_parent_path() || probe.parent_path() == probe) {
      break;
    }
    probe = probe.parent_path();
  }

  return L"";
}

bool SupervisorProcessManager::EnsureJobObject(std::string* error_code,
                                               std::string* error_message) {
  if (job_handle_ != nullptr) {
    return true;
  }
  HANDLE job = ::CreateJobObjectW(nullptr, nullptr);
  if (job == nullptr) {
    *error_code = "job_object_create_failed";
    *error_message = FormatWin32Error(
        "Failed to create Windows Job Object", ::GetLastError());
    return false;
  }
  JOBOBJECT_EXTENDED_LIMIT_INFORMATION info{};
  info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
  if (!::SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info,
                                 sizeof(info))) {
    const DWORD err = ::GetLastError();
    ::CloseHandle(job);
    *error_code = "job_object_configure_failed";
    *error_message =
        FormatWin32Error("Failed to configure Windows Job Object", err);
    return false;
  }
  job_handle_ = job;
  return true;
}

void SupervisorProcessManager::CloseBoundProcessHandle() {
  if (process_handle_ != nullptr) {
    ::CloseHandle(process_handle_);
    process_handle_ = nullptr;
  }
  process_id_ = 0;
}

void SupervisorProcessManager::CloseJobHandleLocked() {
  if (job_handle_ != nullptr) {
    ::CloseHandle(job_handle_);
    job_handle_ = nullptr;
  }
}

SupervisorLaunchResult SupervisorProcessManager::EnsureStarted() {
  std::lock_guard<std::mutex> lock(mutex_);

  if (process_handle_ != nullptr) {
    if (::WaitForSingleObject(process_handle_, 0) == WAIT_TIMEOUT) {
      return MakeSuccessResult(true, process_id_);
    }
    CloseBoundProcessHandle();
  }

  return SpawnBoundSupervisorLocked();
}

SupervisorLaunchResult SupervisorProcessManager::RestartSupervisor(
    DWORD timeout_ms) {
  std::lock_guard<std::mutex> lock(mutex_);
  ShutdownAndCloseLocked(timeout_ms);
  return SpawnBoundSupervisorLocked();
}

SupervisorLaunchResult SupervisorProcessManager::SpawnBoundSupervisorLocked() {
  ShutdownPreExistingSupervisorIfRunning(ResolveControlPipeName());

  const std::wstring exe_path = ResolveSupervisorExecutablePath();
  if (exe_path.empty()) {
    return MakeErrorResult(
        "supervisor_binary_not_found",
        "Could not locate gpt-remote-service-supervisor.exe.");
  }

  std::string error_code;
  std::string error_message;
  if (!EnsureJobObject(&error_code, &error_message)) {
    return MakeErrorResult(std::move(error_code), std::move(error_message));
  }

  const std::wstring working_dir =
      std::filesystem::path(exe_path).parent_path().wstring();
  STARTUPINFOW startup_info{};
  startup_info.cb = sizeof(startup_info);
  PROCESS_INFORMATION process_info{};

  const BOOL created = ::CreateProcessW(
      exe_path.c_str(), nullptr, nullptr, nullptr, FALSE,
      CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, nullptr,
      working_dir.empty() ? nullptr : working_dir.c_str(), &startup_info,
      &process_info);
  if (!created) {
    return MakeErrorResult(
        "supervisor_spawn_failed",
        FormatWin32Error("Failed to spawn gpt-remote-service-supervisor.exe",
                         ::GetLastError()));
  }

  if (!::AssignProcessToJobObject(job_handle_, process_info.hProcess)) {
    const DWORD err = ::GetLastError();
    CleanupFailedSpawn(process_info);
    return MakeErrorResult(
        "supervisor_job_assign_failed",
        FormatWin32Error(
            "Failed to assign Service Supervisor to Windows Job Object", err));
  }

  BOOL in_job = FALSE;
  if (!::IsProcessInJob(process_info.hProcess, job_handle_, &in_job) ||
      !in_job) {
    CleanupFailedSpawn(process_info);
    return MakeErrorResult(
        "supervisor_job_verify_failed",
        "Service Supervisor did not join the Operations App Job Object.");
  }

  if (::ResumeThread(process_info.hThread) == static_cast<DWORD>(-1)) {
    const DWORD err = ::GetLastError();
    CleanupFailedSpawn(process_info);
    return MakeErrorResult(
        "supervisor_resume_failed",
        FormatWin32Error("Failed to resume Service Supervisor", err));
  }

  ::CloseHandle(process_info.hThread);
  process_handle_ = process_info.hProcess;
  process_id_ = process_info.dwProcessId;

  return MakeSuccessResult(false, process_id_);
}

SupervisorShutdownResult SupervisorProcessManager::ShutdownAndClose(
    DWORD timeout_ms) {
  std::lock_guard<std::mutex> lock(mutex_);
  return ShutdownAndCloseLocked(timeout_ms);
}

SupervisorShutdownResult SupervisorProcessManager::ShutdownAndCloseLocked(
    DWORD timeout_ms) {
  SupervisorShutdownResult result;

  if (process_handle_ == nullptr) {
    result.exited_gracefully = true;
    CloseJobHandleLocked();
    return result;
  }

  if (::WaitForSingleObject(process_handle_, 0) == WAIT_OBJECT_0) {
    result.exited_gracefully = true;
    CloseBoundProcessHandle();
    CloseJobHandleLocked();
    return result;
  }

  RequestControlPipeShutdown(ResolveControlPipeName());

  if (::WaitForSingleObject(process_handle_, timeout_ms) == WAIT_OBJECT_0) {
    result.exited_gracefully = true;
  } else {
    result.forced_job_close = true;
    CloseJobHandleLocked();
    ::WaitForSingleObject(process_handle_, 2000);
  }

  CloseBoundProcessHandle();
  CloseJobHandleLocked();
  return result;
}
