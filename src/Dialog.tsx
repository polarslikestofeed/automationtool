import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { DialogInfo } from "./types";

/** The small window a running workflow shows for "Ask me" and "Pause" steps. */
export default function Dialog() {
  const [info, setInfo] = useState<DialogInfo | null>(null);
  const [value, setValue] = useState("");
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const load = () =>
      api.getDialog().then((d) => {
        setInfo(d);
        setValue("");
        setTimeout(() => input.current?.focus(), 30);
      });
    load();
    const off = listen("dialog-changed", load);
    return () => {
      off.then((f) => f());
    };
  }, []);

  if (!info) return <div className="dialog" />;
  const answer = (v: string | null) => {
    setInfo(null);
    api.answerDialog(v);
  };

  return (
    <div
      className="dialog"
      onKeyDown={(e) => {
        if (e.key === "Escape") answer(null);
        if (e.key === "Enter" && !e.shiftKey) answer(info.kind === "ask" ? value : "");
      }}
    >
      <div className="dialog-head" data-tauri-drag-region>
        {info.kind === "ask" ? "Question" : "Paused"} · {info.workflow}
      </div>
      <div className="dialog-text">{info.text || (info.kind === "pause" ? "Continue when you're ready." : "")}</div>
      {info.kind === "ask" && (
        <input ref={input} value={value} onChange={(e) => setValue(e.target.value)} placeholder="Type your answer" />
      )}
      <div className="dialog-actions">
        <button className="danger" onClick={() => answer(null)}>Stop workflow</button>
        <button className="primary" onClick={() => answer(info.kind === "ask" ? value : "")}>
          {info.kind === "ask" ? "OK" : "Continue"}
        </button>
      </div>
    </div>
  );
}
