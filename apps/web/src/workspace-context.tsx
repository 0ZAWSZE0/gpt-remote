import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import type { HostSummary } from "@gpt-remote/protocol";
import { useGateway } from "./gateway-context";
import { getCachedThreads } from "./api";
import { dedupeThreads } from "./project-groups";
import type {
  ModelListResponse,
  ModelOption,
  Project,
  ProjectListResponse,
  ThreadListResponse,
  ThreadRecord,
} from "./types";

interface WorkspaceContextValue {
  hosts: HostSummary[];
  selectedHostId: string | null;
  selectedHost: HostSummary | null;
  setSelectedHostId(hostId: string): void;
  preferredProjectId: string | null;
  setPreferredProjectId(projectId: string | null): void;
  projects: Project[];
  models: ModelOption[];
  threads: ThreadRecord[];
  projectsLoading: boolean;
  modelsLoading: boolean;
  threadsLoading: boolean;
  projectsError: Error | null;
  threadsError: Error | null;
  refreshThreads(): Promise<void>;
  openSidebar(): void;
  closeSidebar(): void;
  sidebarOpen: boolean;
}

const WorkspaceContext = createContext<WorkspaceContextValue | null>(null);

export function useWorkspace(): WorkspaceContextValue {
  const value = useContext(WorkspaceContext);
  if (!value)
    throw new Error("useWorkspace must be used inside WorkspaceProvider");
  return value;
}

function asError(value: unknown): Error | null {
  return value instanceof Error ? value : null;
}

export function WorkspaceProvider({ children }: { children: ReactNode }) {
  const { hosts, connectionState, request, notifications } = useGateway();
  const queryClient = useQueryClient();
  const [selectedHostId, setSelectedHostIdState] = useState<string | null>(
    null
  );
  const [preferredProjectId, setPreferredProjectId] = useState<string | null>(
    null
  );
  const [sidebarOpen, setSidebarOpen] = useState(false);

  useEffect(() => {
    if (hosts.length === 0) {
      setSelectedHostIdState(null);
      return;
    }
    if (!selectedHostId || !hosts.some((host) => host.id === selectedHostId)) {
      const preferred =
        hosts.find((host) => host.status === "online") ?? hosts[0];
      setSelectedHostIdState(preferred?.id ?? null);
    }
  }, [hosts, selectedHostId]);

  const selectedHost = hosts.find((host) => host.id === selectedHostId) ?? null;
  const online =
    selectedHost?.status === "online" && connectionState === "connected";

  const projectsQuery = useQuery({
    queryKey: ["projects", selectedHostId],
    queryFn: async () =>
      (await request(selectedHostId!, "project/list", {
        limit: 100,
      })) as ProjectListResponse,
    enabled: Boolean(selectedHostId && online),
    retry: false,
  });
  const modelsQuery = useQuery({
    queryKey: ["models", selectedHostId],
    queryFn: async () =>
      (await request(selectedHostId!, "model/list", {})) as ModelListResponse,
    enabled: Boolean(selectedHostId && online),
    retry: false,
  });
  const threadsQuery = useQuery({
    queryKey: ["threads", selectedHostId],
    queryFn: async () =>
      (await request(selectedHostId!, "thread/list", {
        limit: 100,
      })) as ThreadListResponse,
    enabled: Boolean(selectedHostId && online),
    refetchInterval: 10_000,
    retry: false,
  });
  const cachedThreadsQuery = useQuery({
    queryKey: ["cached-threads", selectedHostId],
    queryFn: async () => getCachedThreads(selectedHostId!),
    enabled: Boolean(selectedHostId && !online),
    retry: false,
  });

  useEffect(() => {
    if (!selectedHostId) return;
    const latest = notifications.at(-1);
    if (!latest) return;
    if (
      [
        "thread/started",
        "thread/name/updated",
        "thread/archived",
        "thread/unarchived",
        "turn/started",
        "turn/completed",
        "turn/interrupted",
      ].includes(latest.method)
    ) {
      void queryClient.invalidateQueries({
        queryKey: ["threads", selectedHostId],
      });
      void queryClient.invalidateQueries({
        queryKey: ["cached-threads", selectedHostId],
      });
    }
  }, [notifications, queryClient, selectedHostId]);

  const refreshThreads = useCallback(async () => {
    if (!selectedHostId) return;
    await queryClient.invalidateQueries({
      queryKey: ["threads", selectedHostId],
    });
    await queryClient.invalidateQueries({
      queryKey: ["cached-threads", selectedHostId],
    });
  }, [queryClient, selectedHostId]);

  const threads = useMemo(() => {
    if (online) return dedupeThreads(threadsQuery.data?.data ?? []);
    return dedupeThreads(
      cachedThreadsQuery.data?.map((thread) => ({
        id: thread.threadId,
        name: thread.title,
        preview: thread.preview,
        projectId: thread.projectId,
        cwd: "",
        model: null,
        reasoningEffort: null,
        status: thread.status,
        createdAt: thread.updatedAt,
        updatedAt: thread.updatedAt,
        recencyAt: thread.updatedAt,
      })) ?? []
    );
  }, [cachedThreadsQuery.data, online, threadsQuery.data?.data]);

  const value = useMemo<WorkspaceContextValue>(
    () => ({
      hosts,
      selectedHostId,
      selectedHost,
      setSelectedHostId: (hostId) => {
        setSelectedHostIdState(hostId);
        setPreferredProjectId(null);
      },
      preferredProjectId,
      setPreferredProjectId,
      projects: projectsQuery.data?.data ?? [],
      models: modelsQuery.data?.data ?? [],
      threads,
      projectsLoading: projectsQuery.isLoading,
      modelsLoading: modelsQuery.isLoading,
      threadsLoading: online
        ? threadsQuery.isLoading
        : cachedThreadsQuery.isLoading,
      projectsError: asError(projectsQuery.error),
      threadsError: asError(threadsQuery.error ?? cachedThreadsQuery.error),
      refreshThreads,
      openSidebar: () => setSidebarOpen(true),
      closeSidebar: () => setSidebarOpen(false),
      sidebarOpen,
    }),
    [
      hosts,
      selectedHostId,
      selectedHost,
      preferredProjectId,
      projectsQuery.data?.data,
      modelsQuery.data?.data,
      threads,
      projectsQuery.isLoading,
      modelsQuery.isLoading,
      threadsQuery.isLoading,
      cachedThreadsQuery.isLoading,
      projectsQuery.error,
      threadsQuery.error,
      cachedThreadsQuery.error,
      refreshThreads,
      sidebarOpen,
    ]
  );

  return (
    <WorkspaceContext.Provider value={value}>
      {children}
    </WorkspaceContext.Provider>
  );
}
