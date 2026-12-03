// Selección del panel de captura. Vive fuera del componente para que sobreviva al cambio de
// pestaña: mientras se captura, el panel debe mostrar lo que realmente se está capturando.

import { create } from "zustand";

interface CaptureFormStore {
  mic: string;
  remote: string;
  consent: boolean;
  transcribeMic: boolean;
  transcribeRemote: boolean;
  setMic: (mic: string) => void;
  setRemote: (remote: string) => void;
  setConsent: (consent: boolean) => void;
  setTranscribe: (patch: { transcribeMic?: boolean; transcribeRemote?: boolean }) => void;
}

export const initialCaptureForm = {
  mic: "default",
  remote: "system:default",
  consent: false,
  transcribeMic: true,
  transcribeRemote: true,
};

export const useCaptureForm = create<CaptureFormStore>((set) => ({
  ...initialCaptureForm,
  setMic: (mic) => set({ mic }),
  setRemote: (remote) => set({ remote }),
  setConsent: (consent) => set({ consent }),
  setTranscribe: (patch) => set(patch),
}));
