import { useEffect, useState } from "react";
import { api } from "./api";

/** Always-on-top bar shown while Keyflow records your clicks and keys. */
export default function Recorder() {
  const [stopKey, setStopKey] = useState("");
  useEffect(() => {
    api.getSettings().then((s) => setStopKey(s.stopHotkey)).catch(() => {});
  }, []);
  return (
    <div className="recorder-bar" data-tauri-drag-region>
      <span className="rec-dot" />
      <span className="rec-text" data-tauri-drag-region>
        Recording{stopKey && <> · press <b>{stopKey}</b> to stop</>}
      </span>
      <button className="danger" onClick={() => api.stopRecording()}>■ Stop</button>
    </div>
  );
}
