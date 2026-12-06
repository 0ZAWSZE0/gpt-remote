#ifndef RUNNER_SUPERVISOR_PROCESS_MANAGER_H_
#define RUNNER_SUPERVISOR_PROCESS_MANAGER_H_

#include <windows.h>

#include <mutex>
#include <string>

struct SupervisorLaunchResult {
  bool ok = false;
  bool already_running = false;
  DWORD pid = 0;
  std::string error_code;
  std::string error_message;
};

struct SupervisorShutdownResult {
  bool exited_gracefully = false;
  bool forced_job_close = false;
};

// Manages the bound gpt-remote-service-supervisor.exe child process and its
// Windows Job Object (configured with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE).
class SupervisorProcessManager {
 public:
  SupervisorProcessManager() = default;
  ~SupervisorProcessManager();

  SupervisorProcessManager(const SupervisorProcessManager&) = delete;
  SupervisorProcessManager& operator=(const SupervisorProcessManager&) = delete;

  // Ensures a bound Service Supervisor child process is running in the Job
  // Object. If a pre-existing Service Supervisor is listening on the local
  // control pipe, it is asked to shut down cleanly first.
  SupervisorLaunchResult EnsureStarted();

  // Cleanly shuts down any bound Service Supervisor child process (waiting up
  // to |timeout_ms| and force-closing the Job Object handle on timeout), then
  // spawns a fresh Service Supervisor child process in a new Job Object.
  SupervisorLaunchResult RestartSupervisor(DWORD timeout_ms = 8000);

  // Sends a graceful shutdown request over the control pipe and waits up to
  // |timeout_ms| (default 8000 ms) for the bound Service Supervisor process to
  // exit. If it does not exit in time, closes the Windows Job Object handle to
  // force-terminate the entire process tree.
  SupervisorShutdownResult ShutdownAndClose(DWORD timeout_ms = 8000);

  bool IsBoundProcessRunning() const;
  DWORD process_id() const { return process_id_; }
  HANDLE job_handle() const { return job_handle_; }

  static std::wstring ResolveSupervisorExecutablePath();
  static std::wstring ResolveControlPipeName();

 private:
  SupervisorLaunchResult SpawnBoundSupervisorLocked();
  SupervisorShutdownResult ShutdownAndCloseLocked(DWORD timeout_ms);
  bool EnsureJobObject(std::string* error_code, std::string* error_message);
  void CloseBoundProcessHandle();
  void CloseJobHandleLocked();

  mutable std::mutex mutex_;
  HANDLE job_handle_ = nullptr;
  HANDLE process_handle_ = nullptr;
  DWORD process_id_ = 0;
};

#endif  // RUNNER_SUPERVISOR_PROCESS_MANAGER_H_
