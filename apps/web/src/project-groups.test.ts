import { describe, expect, it } from "vitest";
import { buildProjectGroups, OTHER_PROJECT_ID } from "./project-groups";
import type { Project, ThreadRecord } from "./types";

function project(
  id: string,
  name: string,
  root: string,
  recencyAt: number
): Project {
  return {
    id,
    name,
    roots: [{ path: root }],
    createdAt: recencyAt - 1000,
    updatedAt: recencyAt,
    recencyAt,
  };
}

function thread(
  id: string,
  projectId: string | null,
  cwd: string,
  updatedAt: number
): ThreadRecord {
  return {
    id,
    name: id,
    preview: id,
    projectId,
    cwd,
    model: null,
    reasoningEffort: null,
    status: "idle",
    createdAt: updatedAt,
    updatedAt,
    recencyAt: updatedAt,
  };
}

describe("buildProjectGroups", () => {
  it("uses the project id or cwd to place threads under their project", () => {
    const gptRemote = project(
      "project-gpt",
      "gpt-remote",
      "D:\\code\\gpt-remote",
      300
    );
    const inklog = project(
      "project-inklog",
      "inklog-astro",
      "D:\\code\\inklog-astro",
      200
    );
    const groups = buildProjectGroups(
      [gptRemote, inklog],
      [
        thread("explicit", "project-gpt", "D:\\code\\ignored", 30),
        thread("by-cwd", null, "d:/code/gpt-remote/apps/web", 20),
        thread("inklog-thread", "project-inklog", "D:\\code\\inklog-astro", 10),
      ]
    );

    expect(groups.map((group) => group.name)).toEqual([
      "gpt-remote",
      "inklog-astro",
    ]);
    expect(groups[0]?.rows.map((row) => row.id)).toEqual([
      "explicit",
      "by-cwd",
    ]);
    expect(groups[1]?.rows.map((row) => row.id)).toEqual(["inklog-thread"]);
  });

  it("orders projects by Codex project update recency", () => {
    const groups = buildProjectGroups(
      [
        project("inklog-old", "inklog-astro", "D:\\code\\inklog-astro", 100),
        project("trading", "tradingviewz", "D:\\code\\tradingviewz", 300),
        project("remote", "gpt-remote", "D:\\code\\gpt-remote", 200),
        project("inklog-new", "inklog-astro", "D:\\code\\inklog-astro", 150),
      ],
      []
    );

    expect(groups.map((group) => group.name)).toEqual([
      "tradingviewz",
      "gpt-remote",
      "inklog-astro",
    ]);
    expect(groups[2]?.id).toBe("inklog-new");
  });

  it("merges duplicate projects with the same root and keeps all known projects", () => {
    const groups = buildProjectGroups(
      [
        project("new-inklog", "inklog-astro", "D:\\code\\inklog-astro", 400),
        project("old-inklog", "inklog-astro", "D:\\code\\inklog-astro", 100),
        project("asmr", "asmr", "D:\\code\\asmr", 50),
      ],
      [thread("old-thread", "old-inklog", "D:\\code\\inklog-astro", 10)]
    );

    expect(groups.map((group) => group.name)).toEqual(["inklog-astro", "asmr"]);
    expect(groups[0]?.id).toBe("new-inklog");
    expect(groups[0]?.rows[0]?.id).toBe("old-thread");
  });

  it("finds projects by name and keeps unmatched threads under other conversations", () => {
    const groups = buildProjectGroups(
      [project("project-gpt", "gpt-remote", "D:\\code\\gpt-remote", 300)],
      [
        thread("remote-work", null, "D:\\code\\gpt-remote", 20),
        thread("outside", null, "D:\\code\\elsewhere", 10),
      ],
      "gpt-remote"
    );

    expect(groups).toHaveLength(1);
    expect(groups[0]?.rows.map((row) => row.id)).toEqual(["remote-work"]);

    const allGroups = buildProjectGroups(
      [project("project-gpt", "gpt-remote", "D:\\code\\gpt-remote", 300)],
      [
        thread("remote-work", null, "D:\\code\\gpt-remote", 20),
        thread("outside", null, "D:\\code\\elsewhere", 10),
      ]
    );
    expect(allGroups.at(-1)?.id).toBe(OTHER_PROJECT_ID);
    expect(allGroups.at(-1)?.rows.map((row) => row.id)).toEqual(["outside"]);
  });

  it("deduplicates threads with the same id and keeps the most recent entry", () => {
    const groups = buildProjectGroups(
      [project("project-gpt", "gpt-remote", "D:\\code\\gpt-remote", 300)],
      [
        {
          ...thread("dup-thread", "project-gpt", "D:\\code\\gpt-remote", 100),
          preview: "older",
        },
        {
          ...thread("dup-thread", "project-gpt", "D:\\code\\gpt-remote", 200),
          preview: "latest",
        },
        {
          ...thread("dup-thread", "project-gpt", "D:\\code\\gpt-remote", 150),
          preview: "middle",
        },
      ]
    );

    expect(groups[0]?.rows).toHaveLength(1);
    expect(groups[0]?.rows[0]?.preview).toBe("latest");
  });
});
