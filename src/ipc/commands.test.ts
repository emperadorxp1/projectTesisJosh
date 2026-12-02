import { beforeEach, describe, expect, it, vi } from "vitest";

// Doble manual: con `vi.fn().mockRejectedValue` este caso fallaba en Vitest 5.1 con un rechazo
// reportado como no manejado aunque el código lo captura (causa no aislada).
let calls: unknown[][] = [];
let impl: (...a: unknown[]) => Promise<unknown> = async () => undefined;
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...a: unknown[]) => {
    calls.push(a);
    return impl(...a);
  },
}));

import { commands, toAppError } from "./commands";

describe("toAppError", () => {
  it("normalizes structured, string and Error rejections", () => {
    expect(toAppError({ code: "validation", message: "mal" })).toEqual({ code: "validation", message: "mal" });
    expect(toAppError("texto")).toEqual({ code: "internal", message: "texto" });
    expect(toAppError(new Error("boom"))).toEqual({ code: "internal", message: "boom" });
    expect(toAppError(42).code).toBe("internal");
  });
});

describe("commands", () => {
  beforeEach(() => {
    calls = [];
    impl = async () => undefined;
  });

  it("passes camelCase args to the backend", async () => {
    await commands.setProviderSecret("openai", "sk-x");
    expect(calls).toEqual([["set_provider_secret", { providerId: "openai", secret: "sk-x" }]]);
  });

  it("rethrows backend errors as AppError", async () => {
    impl = () => Promise.reject({ code: "conflict", message: "ya hay una sesión" });
    const err = await commands.startDemo().catch((e: unknown) => e);
    expect(err).toStrictEqual({ code: "conflict", message: "ya hay una sesión" });
  });
});
