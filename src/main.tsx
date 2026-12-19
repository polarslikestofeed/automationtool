import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import QuickMenu from "./QuickMenu";
import Dialog from "./Dialog";
import Recorder from "./Recorder";
import "./App.css";

const view = new URLSearchParams(window.location.search).get("view");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{view === "quick" ? <QuickMenu /> : view === "dialog" ? <Dialog /> : view === "recorder" ? <Recorder /> : <App />}</React.StrictMode>,
);
