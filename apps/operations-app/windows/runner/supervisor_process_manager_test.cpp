#include "supervisor_process_manager.h"

#include <windows.h>

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <string>
#include <thread>
#include <vector>

namespace {

std::wstring GetEnv(const wchar_t* name) {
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

std::wstring SelfExePath() {
  std::vector<wchar_t> buffer(MAX_PATH);
  for (;;) {
    const DWORD len = ::GetModuleFileNameW(
        nullptr, buffer.data(), static_cast<DWORD>(buffer.size()));
    if (len < buffer.size()) {
      return std::wstring(buffer.data(), len);
    }
    buffer.resize(buffer.size() * 2);
  }
}

int RunStubGrandchildMode() {
  ::Sleep(30000);
  return 0;
}

int RunStubSpawnGrandchildMode() {
  const std::wstring marker_path = GetEnv(L"GPT_REMOTE_TEST_MARKER_FILE");
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"grandchild");

  STARTUPINFOW si{};
  si.cb = sizeof(si);
  PROCESS_INFORMATION pi{};
  const std::wstring self = SelfExePath();
  if (!::CreateProcessW(self.c_str(), nullptr, nullptr, nullptr, FALSE,
                        CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, nullptr,
                        nullptr, &si, &pi)) {
    return 2;
  }
  ::CloseHandle(pi.hThread);

  if (!marker_path.empty()) {
    std::ofstream out(marker_path.c_str(), std::ios::trunc);
    out << pi.dwProcessId << "\n";
    out.flush();
  }

  ::WaitForSingleObject(pi.hProcess, 30000);
  ::CloseHandle(pi.hProcess);
  return 0;
}

int RunStubPipeServerMode() {
  const std::wstring pipe_name = GetEnv(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE");
  if (pipe_name.empty()) {
    return 3;
  }

  const std::string instance_id = "test-preexisting-instance-1";
  for (int i = 0; i < 4; ++i) {
    HANDLE pipe = ::CreateNamedPipeW(
        pipe_name.c_str(), PIPE_ACCESS_DUPLEX,
        PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT, 4, 1024, 1024,
        0, nullptr);
    if (pipe == INVALID_HANDLE_VALUE) {
      return 4;
    }
    const BOOL connected = ::ConnectNamedPipe(pipe, nullptr) ||
                           ::GetLastError() == ERROR_PIPE_CONNECTED;
    if (!connected) {
      ::CloseHandle(pipe);
      return 5;
    }

    char buffer[1024]{};
    DWORD read_bytes = 0;
    if (!::ReadFile(pipe, buffer, sizeof(buffer) - 1, &read_bytes, nullptr)) {
      ::CloseHandle(pipe);
      continue;
    }
    const std::string req(buffer, read_bytes);

    std::string resp;
    bool should_exit = false;
    if (req.find("\"status\"") != std::string::npos) {
      resp = "{\"ok\":true,\"instanceId\":\"" + instance_id +
             "\",\"code\":\"status\"}\n";
    } else if (req.find("\"shutdown\"") != std::string::npos &&
               req.find(instance_id) != std::string::npos) {
      resp = "{\"ok\":true,\"instanceId\":\"" + instance_id +
             "\",\"code\":\"accepted\"}\n";
      should_exit = true;
    } else {
      resp = "{\"ok\":false,\"instanceId\":\"" + instance_id +
             "\",\"code\":\"invalid_request\"}\n";
    }

    DWORD written = 0;
    ::WriteFile(pipe, resp.data(), static_cast<DWORD>(resp.size()), &written,
                nullptr);
    ::FlushFileBuffers(pipe);
    ::DisconnectNamedPipe(pipe);
    ::CloseHandle(pipe);

    if (should_exit) {
      return 0;
    }
  }
  return 0;
}

bool TestSpawnAndCascadeTermination() {
  std::cout << "[TEST] TestSpawnAndCascadeTermination...\n";
  const std::wstring self = SelfExePath();
  const DWORD my_pid = ::GetCurrentProcessId();
  const std::wstring pipe_name =
      L"\\\\.\\pipe\\GPTRemoteOperations.test_spawn_" +
      std::to_wstring(my_pid) + L".supervisor-control";

  wchar_t temp_dir[MAX_PATH]{};
  ::GetTempPathW(MAX_PATH, temp_dir);
  const std::wstring marker_path =
      std::wstring(temp_dir) + L"gpt_remote_test_grandchild_" +
      std::to_wstring(my_pid) + L".txt";
  ::DeleteFileW(marker_path.c_str());

  ::SetEnvironmentVariableW(L"GPT_REMOTE_SUPERVISOR_EXE", self.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE",
                            pipe_name.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"spawn_grandchild");
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_MARKER_FILE",
                            marker_path.c_str());

  HANDLE child_handle = nullptr;
  HANDLE grandchild_handle = nullptr;
  DWORD grandchild_pid = 0;

  {
    SupervisorProcessManager manager;
    const SupervisorLaunchResult first = manager.EnsureStarted();
    if (!first.ok || first.already_running || first.pid == 0) {
      std::cerr << "EnsureStarted failed: " << first.error_code << " "
                << first.error_message << "\n";
      return false;
    }
    if (!manager.IsBoundProcessRunning()) {
      std::cerr << "IsBoundProcessRunning() returned false\n";
      return false;
    }

    const SupervisorLaunchResult second = manager.EnsureStarted();
    if (!second.ok || !second.already_running || second.pid != first.pid) {
      std::cerr << "Second EnsureStarted did not return already_running\n";
      return false;
    }

    child_handle = ::OpenProcess(SYNCHRONIZE, FALSE, first.pid);
    if (child_handle == nullptr) {
      std::cerr << "Failed to open child process handle\n";
      return false;
    }

    const auto deadline =
        std::chrono::steady_clock::now() + std::chrono::seconds(5);
    while (std::chrono::steady_clock::now() < deadline) {
      std::ifstream in(marker_path.c_str());
      if (in >> grandchild_pid && grandchild_pid != 0) {
        break;
      }
      std::this_thread::sleep_for(std::chrono::milliseconds(50));
    }
    if (grandchild_pid == 0) {
      std::cerr << "Grandchild PID was not written\n";
      ::CloseHandle(child_handle);
      return false;
    }
    grandchild_handle = ::OpenProcess(SYNCHRONIZE, FALSE, grandchild_pid);
    if (grandchild_handle == nullptr) {
      std::cerr << "Failed to open grandchild process handle\n";
      ::CloseHandle(child_handle);
      return false;
    }
  }  // Destroying SupervisorProcessManager closes Job Object handle!

  const DWORD child_wait = ::WaitForSingleObject(child_handle, 3000);
  const DWORD grandchild_wait = ::WaitForSingleObject(grandchild_handle, 3000);
  ::CloseHandle(child_handle);
  ::CloseHandle(grandchild_handle);
  ::DeleteFileW(marker_path.c_str());

  if (child_wait != WAIT_OBJECT_0 || grandchild_wait != WAIT_OBJECT_0) {
    std::cerr << "Cascade termination failed: child_wait=" << child_wait
              << " grandchild_wait=" << grandchild_wait << "\n";
    return false;
  }
  return true;
}

bool TestPreExistingSupervisorHandoff() {
  std::cout << "[TEST] TestPreExistingSupervisorHandoff...\n";
  const std::wstring self = SelfExePath();
  const DWORD my_pid = ::GetCurrentProcessId();
  const std::wstring pipe_name =
      L"\\\\.\\pipe\\GPTRemoteOperations.test_handoff_" +
      std::to_wstring(my_pid) + L".supervisor-control";

  ::SetEnvironmentVariableW(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE",
                            pipe_name.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"pipe_server");

  STARTUPINFOW si{};
  si.cb = sizeof(si);
  PROCESS_INFORMATION old_pi{};
  if (!::CreateProcessW(self.c_str(), nullptr, nullptr, nullptr, FALSE,
                        CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, nullptr,
                        nullptr, &si, &old_pi)) {
    std::cerr << "Failed to start pre-existing pipe server stub\n";
    return false;
  }
  ::CloseHandle(old_pi.hThread);

  // Wait for pipe server to be ready.
  const auto deadline =
      std::chrono::steady_clock::now() + std::chrono::seconds(3);
  while (std::chrono::steady_clock::now() < deadline) {
    if (::WaitNamedPipeW(pipe_name.c_str(), 100)) {
      break;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(25));
  }

  ::SetEnvironmentVariableW(L"GPT_REMOTE_SUPERVISOR_EXE", self.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"grandchild");

  bool ok = false;
  {
    SupervisorProcessManager manager;
    const SupervisorLaunchResult result = manager.EnsureStarted();
    const DWORD old_wait = ::WaitForSingleObject(old_pi.hProcess, 3000);
    if (!result.ok || result.pid == 0 || result.pid == old_pi.dwProcessId) {
      std::cerr << "Handoff spawn failed: " << result.error_code << " "
                << result.error_message << "\n";
    } else if (old_wait != WAIT_OBJECT_0) {
      std::cerr << "Pre-existing supervisor did not exit on shutdown\n";
    } else {
      ok = true;
    }
  }
  ::CloseHandle(old_pi.hProcess);
  return ok;
}

bool TestGracefulShutdownWithinTimeout() {
  std::cout << "[TEST] TestGracefulShutdownWithinTimeout...\n";
  const std::wstring self = SelfExePath();
  const DWORD my_pid = ::GetCurrentProcessId();
  const std::wstring pipe_name =
      L"\\\\.\\pipe\\GPTRemoteOperations.test_graceful_" +
      std::to_wstring(my_pid) + L".supervisor-control";

  ::SetEnvironmentVariableW(L"GPT_REMOTE_SUPERVISOR_EXE", self.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE",
                            pipe_name.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"pipe_server");

  SupervisorProcessManager manager;
  const SupervisorLaunchResult launch = manager.EnsureStarted();
  if (!launch.ok || launch.pid == 0) {
    std::cerr << "EnsureStarted failed: " << launch.error_code << " "
              << launch.error_message << "\n";
    return false;
  }

  HANDLE child_handle = ::OpenProcess(SYNCHRONIZE, FALSE, launch.pid);
  if (child_handle == nullptr) {
    std::cerr << "Failed to open child handle\n";
    return false;
  }

  const auto deadline =
      std::chrono::steady_clock::now() + std::chrono::seconds(3);
  while (std::chrono::steady_clock::now() < deadline) {
    if (::WaitNamedPipeW(pipe_name.c_str(), 100)) {
      break;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(25));
  }

  const SupervisorShutdownResult shutdown = manager.ShutdownAndClose(5000);
  const DWORD child_wait = ::WaitForSingleObject(child_handle, 2000);
  ::CloseHandle(child_handle);

  if (!shutdown.exited_gracefully || shutdown.forced_job_close ||
      manager.IsBoundProcessRunning() || child_wait != WAIT_OBJECT_0) {
    std::cerr << "Graceful shutdown failed: exited_gracefully="
              << shutdown.exited_gracefully
              << " forced_job_close=" << shutdown.forced_job_close
              << " child_wait=" << child_wait << "\n";
    return false;
  }
  return true;
}

bool TestForceTerminateOnTimeout() {
  std::cout << "[TEST] TestForceTerminateOnTimeout...\n";
  const std::wstring self = SelfExePath();
  const DWORD my_pid = ::GetCurrentProcessId();
  const std::wstring pipe_name =
      L"\\\\.\\pipe\\GPTRemoteOperations.test_timeout_" +
      std::to_wstring(my_pid) + L".supervisor-control";

  wchar_t temp_dir[MAX_PATH]{};
  ::GetTempPathW(MAX_PATH, temp_dir);
  const std::wstring marker_path =
      std::wstring(temp_dir) + L"gpt_remote_test_timeout_grandchild_" +
      std::to_wstring(my_pid) + L".txt";
  ::DeleteFileW(marker_path.c_str());

  ::SetEnvironmentVariableW(L"GPT_REMOTE_SUPERVISOR_EXE", self.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE",
                            pipe_name.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"spawn_grandchild");
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_MARKER_FILE",
                            marker_path.c_str());

  SupervisorProcessManager manager;
  const SupervisorLaunchResult launch = manager.EnsureStarted();
  if (!launch.ok || launch.pid == 0) {
    std::cerr << "EnsureStarted failed: " << launch.error_code << " "
              << launch.error_message << "\n";
    return false;
  }

  HANDLE child_handle = ::OpenProcess(SYNCHRONIZE, FALSE, launch.pid);
  DWORD grandchild_pid = 0;
  const auto deadline =
      std::chrono::steady_clock::now() + std::chrono::seconds(5);
  while (std::chrono::steady_clock::now() < deadline) {
    std::ifstream in(marker_path.c_str());
    if (in >> grandchild_pid && grandchild_pid != 0) {
      break;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(50));
  }
  HANDLE grandchild_handle =
      grandchild_pid != 0 ? ::OpenProcess(SYNCHRONIZE, FALSE, grandchild_pid)
                          : nullptr;
  if (child_handle == nullptr || grandchild_handle == nullptr) {
    std::cerr << "Missing child or grandchild handle\n";
    if (child_handle) ::CloseHandle(child_handle);
    if (grandchild_handle) ::CloseHandle(grandchild_handle);
    return false;
  }

  const SupervisorShutdownResult shutdown = manager.ShutdownAndClose(200);
  const DWORD child_wait = ::WaitForSingleObject(child_handle, 2000);
  const DWORD grandchild_wait = ::WaitForSingleObject(grandchild_handle, 2000);
  ::CloseHandle(child_handle);
  ::CloseHandle(grandchild_handle);
  ::DeleteFileW(marker_path.c_str());

  if (shutdown.exited_gracefully || !shutdown.forced_job_close ||
      manager.IsBoundProcessRunning() || child_wait != WAIT_OBJECT_0 ||
      grandchild_wait != WAIT_OBJECT_0) {
    std::cerr << "Timeout force-terminate failed: exited_gracefully="
              << shutdown.exited_gracefully
              << " forced_job_close=" << shutdown.forced_job_close
              << " child_wait=" << child_wait
              << " grandchild_wait=" << grandchild_wait << "\n";
    return false;
  }
  return true;
}

bool TestRestartSupervisorRebindsJobObject() {
  std::cout << "[TEST] TestRestartSupervisorRebindsJobObject...\n";
  const std::wstring self = SelfExePath();
  const DWORD my_pid = ::GetCurrentProcessId();
  const std::wstring pipe_name =
      L"\\\\.\\pipe\\GPTRemoteOperations.test_restart_" +
      std::to_wstring(my_pid) + L".supervisor-control";

  ::SetEnvironmentVariableW(L"GPT_REMOTE_SUPERVISOR_EXE", self.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_OPERATIONS_CONTROL_PIPE",
                            pipe_name.c_str());
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_STUB_MODE", L"grandchild");
  ::SetEnvironmentVariableW(L"GPT_REMOTE_TEST_MARKER_FILE", nullptr);

  SupervisorProcessManager manager;
  const SupervisorLaunchResult first = manager.EnsureStarted();
  if (!first.ok || first.already_running || first.pid == 0) {
    std::cerr << "Initial EnsureStarted failed: " << first.error_code << " "
              << first.error_message << "\n";
    return false;
  }

  HANDLE first_handle = ::OpenProcess(SYNCHRONIZE, FALSE, first.pid);
  if (first_handle == nullptr) {
    std::cerr << "Failed to open first child process handle\n";
    return false;
  }

  const SupervisorLaunchResult restarted = manager.RestartSupervisor(200);
  const DWORD first_wait = ::WaitForSingleObject(first_handle, 2000);
  ::CloseHandle(first_handle);

  if (!restarted.ok || restarted.already_running || restarted.pid == 0 ||
      restarted.pid == first.pid) {
    std::cerr << "RestartSupervisor failed: ok=" << restarted.ok
              << " already_running=" << restarted.already_running
              << " first_pid=" << first.pid
              << " new_pid=" << restarted.pid
              << " err=" << restarted.error_code << " "
              << restarted.error_message << "\n";
    return false;
  }
  if (first_wait != WAIT_OBJECT_0) {
    std::cerr << "Old child process did not exit on RestartSupervisor\n";
    return false;
  }
  if (!manager.IsBoundProcessRunning() || manager.job_handle() == nullptr) {
    std::cerr << "New child process is not running or has no Job Object\n";
    return false;
  }

  HANDLE second_handle = ::OpenProcess(
      PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, restarted.pid);
  if (second_handle == nullptr) {
    std::cerr << "Failed to open restarted child process handle\n";
    return false;
  }
  BOOL in_job = FALSE;
  const BOOL query_ok =
      ::IsProcessInJob(second_handle, manager.job_handle(), &in_job);
  if (!query_ok || !in_job) {
    ::CloseHandle(second_handle);
    std::cerr << "Restarted child process is not in the new Job Object\n";
    return false;
  }

  const SupervisorShutdownResult shutdown = manager.ShutdownAndClose(200);
  const DWORD second_wait = ::WaitForSingleObject(second_handle, 2000);
  ::CloseHandle(second_handle);
  if (!shutdown.forced_job_close || second_wait != WAIT_OBJECT_0 ||
      manager.IsBoundProcessRunning()) {
    std::cerr << "ShutdownAndClose after restart failed\n";
    return false;
  }
  return true;
}

}  // namespace

int main() {
  const std::wstring stub_mode = GetEnv(L"GPT_REMOTE_TEST_STUB_MODE");
  if (stub_mode == L"grandchild") {
    return RunStubGrandchildMode();
  }
  if (stub_mode == L"spawn_grandchild") {
    return RunStubSpawnGrandchildMode();
  }
  if (stub_mode == L"pipe_server") {
    return RunStubPipeServerMode();
  }

  if (!TestSpawnAndCascadeTermination()) {
    return 1;
  }
  if (!TestPreExistingSupervisorHandoff()) {
    return 1;
  }
  if (!TestGracefulShutdownWithinTimeout()) {
    return 1;
  }
  if (!TestForceTerminateOnTimeout()) {
    return 1;
  }
  if (!TestRestartSupervisorRebindsJobObject()) {
    return 1;
  }
  std::cout << "All SupervisorProcessManager C++ tests passed!\n";
  return 0;
}
