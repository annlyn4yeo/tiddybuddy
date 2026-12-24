import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./index.css";

// In a plain browser there is no Tauri behind the page: use the pretend backend (development only).
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) await import("./dev/mock");

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
