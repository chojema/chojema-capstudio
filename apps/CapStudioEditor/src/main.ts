import { invoke } from "@tauri-apps/api/core";

window.addEventListener("DOMContentLoaded", async () => {
  const el = document.querySelector("#version");
  if (el) el.textContent = `v${await invoke<string>("app_version")}`;
});
