import "./polyfills";

// The upstream renderer entry. All Electron and Node access flows through the
// aliases declared in vite.config.ts.
import "../freelens/src/renderer/index";
