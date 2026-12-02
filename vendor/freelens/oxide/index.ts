import "./fonts.scss";
import "./typography.scss";
import "./lens-parity.scss";
import "./polyfills";
import { installContextMenuGuard } from "./context-menu";
// Installed before the renderer starts so its first Kubernetes request already
// goes through Rust instead of the network.
import { installKubeProxy } from "./kube-proxy";
import { installWindowDrag } from "./drag-region";
import { installTerminalSockets } from "./terminal-socket";

installContextMenuGuard();
installKubeProxy();
installTerminalSockets();
installWindowDrag();

// The upstream renderer entry. All Electron and Node access flows through the
// aliases declared in vite.config.ts.
import "../freelens/src/renderer/index";
