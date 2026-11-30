// Same-origin cluster frame URLs for the Tauri webview.
//
// Upstream Freelens addresses cluster frames through a subdomain of the main
// window (`//<clusterId>.localhost:port`) and reads the cluster id back from
// `location.host`. Subdomains do not work behind Tauri's custom protocol, and a
// distinct subdomain also isolates storage from the root frame. This shim keeps
// the frame on the same origin and carries the id in the query string instead.

import type { ClusterId } from "../freelens/packages/core/src/common/cluster-types";

const CLUSTER_ID_PARAMETER = "clusterId";

/**
 * Reads the hosted cluster id from the current frame URL.
 *
 * The upstream host-based format is still accepted so links and tests written
 * against Freelens keep working.
 */
export function getClusterIdFromHost(host: string): ClusterId | undefined {
  const fromQuery = new URL(location.href).searchParams.get(CLUSTER_ID_PARAMETER);

  if (fromQuery) {
    return fromQuery;
  }

  const subDomains = host.split(":")[0].split(".");

  if (subDomains.length === 0) return undefined;

  if (subDomains[subDomains.length - 1] === "localhost") {
    subDomains.pop();
  } else if (subDomains.length >= 3 && subDomains.slice(-3).join(".") === "renderer.freelens.app") {
    subDomains.splice(-3);
  }

  const candidate = subDomains[subDomains.length - 1];

  if (!candidate || candidate === "localhost" || candidate === "tauri") {
    return undefined;
  }

  return candidate;
}

/**
 * Returns a same-origin URL for the cluster frame hosting `clusterId`.
 */
export function getClusterFrameUrl(clusterId: ClusterId): string {
  return `/?${CLUSTER_ID_PARAMETER}=${encodeURIComponent(clusterId)}`;
}
