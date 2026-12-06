import type { Project, ThreadRecord } from "./types";

export const OTHER_PROJECT_ID = "__other";

export interface SidebarProjectGroup {
  id: string;
  name: string;
  rootPath: string | null;
  rows: ThreadRecord[];
  isOther: boolean;
}

function threadTimestamp(thread: ThreadRecord): number {
  return thread.recencyAt ?? thread.updatedAt;
}

function normalizePath(value: string | null | undefined): string {
  return (value ?? "")
    .trim()
    .replace(/\//g, "\\")
    .replace(/\\+$/g, "")
    .toLocaleLowerCase();
}

function pathContains(rootPath: string, cwd: string): boolean {
  const root = normalizePath(rootPath);
  const candidate = normalizePath(cwd);
  if (!root || !candidate) return false;
  return candidate === root || candidate.startsWith(`${root}\\`);
}

function matchesThread(thread: ThreadRecord, needle: string): boolean {
  if (!needle) return true;
  return `${thread.name ?? ""} ${thread.preview} ${thread.cwd}`
    .toLocaleLowerCase()
    .includes(needle);
}

export function dedupeThreads(threads: ThreadRecord[]): ThreadRecord[] {
  const byId = new Map<string, ThreadRecord>();
  for (const thread of threads) {
    const existing = byId.get(thread.id);
    if (!existing || threadTimestamp(thread) > threadTimestamp(existing)) {
      byId.set(thread.id, thread);
    }
  }
  return [...byId.values()];
}

function compareThreads(
  left: ThreadRecord,
  right: ThreadRecord,
  pinnedIds?: ReadonlySet<string>
): number {
  if (pinnedIds) {
    const leftPinned = pinnedIds.has(left.id) ? 1 : 0;
    const rightPinned = pinnedIds.has(right.id) ? 1 : 0;
    if (leftPinned !== rightPinned) return rightPinned - leftPinned;
  }
  return threadTimestamp(right) - threadTimestamp(left);
}

export function buildProjectGroups(
  projects: Project[],
  threads: ThreadRecord[],
  query = "",
  pinnedIds?: ReadonlySet<string>
): SidebarProjectGroup[] {
  const uniqueThreads = dedupeThreads(threads);
  const needle = query.trim().toLocaleLowerCase();
  const projectsByKey = new Map<string, Project[]>();
  for (const project of projects) {
    const rootPath = project.roots[0]?.path ?? "";
    const key = normalizePath(rootPath) || `id:${project.id}`;
    projectsByKey.set(key, [...(projectsByKey.get(key) ?? []), project]);
  }

  const canonicalProjects = [...projectsByKey.values()]
    .map((candidates) => {
      return [...candidates].sort(
        (left, right) => right.updatedAt - left.updatedAt
      )[0]!;
    })
    .sort((left, right) => right.updatedAt - left.updatedAt);
  const canonicalByKey = new Map(
    canonicalProjects.map((project) => {
      const rootPath = project.roots[0]?.path ?? "";
      return [normalizePath(rootPath) || `id:${project.id}`, project] as const;
    })
  );
  const projectIdAliases = new Map<string, string>();
  for (const project of projects) {
    const rootPath = project.roots[0]?.path ?? "";
    const key = normalizePath(rootPath) || `id:${project.id}`;
    const canonical = canonicalByKey.get(key);
    projectIdAliases.set(project.id, canonical?.id ?? project.id);
  }

  const canonicalById = new Map(
    canonicalProjects.map((project) => [project.id, project])
  );
  const rowsByProject = new Map<string, ThreadRecord[]>();
  const otherRows: ThreadRecord[] = [];

  for (const thread of uniqueThreads) {
    let projectId = thread.projectId
      ? projectIdAliases.get(thread.projectId)
      : null;

    if (!projectId && thread.cwd) {
      let bestMatch: { id: string; length: number } | null = null;
      for (const project of canonicalProjects) {
        for (const root of project.roots) {
          if (!pathContains(root.path, thread.cwd)) continue;
          const length = normalizePath(root.path).length;
          if (!bestMatch || length > bestMatch.length) {
            bestMatch = { id: project.id, length };
          }
        }
      }
      projectId = bestMatch?.id ?? null;
    }

    if (projectId && canonicalById.has(projectId)) {
      rowsByProject.set(projectId, [
        ...(rowsByProject.get(projectId) ?? []),
        thread,
      ]);
    } else {
      otherRows.push(thread);
    }
  }

  const groups: SidebarProjectGroup[] = [];
  for (const project of canonicalProjects) {
    const allRows = (rowsByProject.get(project.id) ?? []).sort((left, right) =>
      compareThreads(left, right, pinnedIds)
    );
    const projectMatches =
      !needle || project.name.toLocaleLowerCase().includes(needle);
    const rows = projectMatches
      ? allRows
      : allRows.filter((thread) => matchesThread(thread, needle));
    if (!projectMatches && rows.length === 0) continue;
    groups.push({
      id: project.id,
      name: project.name,
      rootPath: project.roots[0]?.path ?? null,
      rows,
      isOther: false,
    });
  }

  const filteredOtherRows = otherRows
    .filter((thread) => matchesThread(thread, needle))
    .sort((left, right) => compareThreads(left, right, pinnedIds));
  if (filteredOtherRows.length > 0) {
    groups.push({
      id: OTHER_PROJECT_ID,
      name: "其他会话",
      rootPath: null,
      rows: filteredOtherRows,
      isOther: true,
    });
  }

  return groups;
}
