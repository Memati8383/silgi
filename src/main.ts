import { createApp } from "vue";
import App from "./App.vue";
import "./styles.css";

window.addEventListener("contextmenu", (event) => {
  const target = event.target as HTMLElement | null;
  if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) {
    return;
  }
  event.preventDefault();
});

createApp(App).mount("#app");
