// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@/shared/styles/app.css";
import { App } from "@/app/app";
import { FaultScreen } from "@/app/fault-screen";
import { restWhenBehind } from "@/shared/lib/rest";

// No browser context menu or reload shortcuts in the application windows.
window.addEventListener("contextmenu", (event) => event.preventDefault());

restWhenBehind();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <FaultScreen>
      <App />
    </FaultScreen>
  </StrictMode>,
);
