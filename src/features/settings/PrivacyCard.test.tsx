import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { PrivacyInfo } from "@/ipc/types";

const api = vi.hoisted(() => ({ getPrivacyInfo: vi.fn(), deleteAllData: vi.fn() }));
vi.mock("@/ipc/commands", () => ({ commands: api }));

import { PrivacyCard } from "./PrivacyCard";

const info: PrivacyInfo = {
  provider: "OpenAI",
  transcription_model: "gpt-live-transcribe",
  classify_model: "gpt-6-luna",
  answer_model: "gpt-6.1-terra",
  demo_mode: false,
  has_key: true,
  paths: { database: "C:\\datos\\meeting-copilot.db", log_file: "C:\\logs\\meeting-copilot.log" },
};

beforeEach(() => {
  api.getPrivacyInfo.mockReset().mockResolvedValue(info);
  api.deleteAllData.mockReset().mockResolvedValue(undefined);
});

describe("PrivacyCard", () => {
  it("shows the provider, the models and where local data lives", async () => {
    render(<PrivacyCard />);
    expect(await screen.findByText("gpt-live-transcribe")).toBeInTheDocument();
    expect(screen.getByText("gpt-6.1-terra")).toBeInTheDocument();
    expect(screen.getByText("C:\\datos\\meeting-copilot.db")).toBeInTheDocument();
    expect(screen.getByText(/No se guarda nunca/)).toBeInTheDocument();
  });

  it("deletes everything only after typing the confirmation", async () => {
    const onDeleted = vi.fn();
    render(<PrivacyCard onDeleted={onDeleted} />);
    await screen.findByText("gpt-live-transcribe");
    await userEvent.click(screen.getByRole("button", { name: "Borrar todos mis datos" }));
    const confirm = screen.getByRole("button", { name: "Borrar definitivamente" });
    expect(confirm).toBeDisabled();
    await userEvent.type(screen.getByLabelText(/Escribe BORRAR/), "borrar");
    expect(confirm).toBeDisabled();
    await userEvent.clear(screen.getByLabelText(/Escribe BORRAR/));
    await userEvent.type(screen.getByLabelText(/Escribe BORRAR/), "BORRAR");
    await userEvent.click(confirm);
    expect(api.deleteAllData).toHaveBeenCalledWith("BORRAR");
    expect(await screen.findByRole("status")).toHaveTextContent(/Se borraron/);
    expect(onDeleted).toHaveBeenCalled();
  });
});
