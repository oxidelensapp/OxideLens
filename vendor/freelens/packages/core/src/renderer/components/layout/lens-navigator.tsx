/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { isShownInSidebarTree } from "@freelensapp/cluster-sidebar";
import { Icon } from "@freelensapp/icon";
import { cssNames } from "@freelensapp/utilities";
import { withInjectables } from "@ogre-tools/injectable-react";
import { observable } from "mobx";
import { observer } from "mobx-react";
import React, { useRef, useState } from "react";
import { isKubernetesCluster, KubernetesCluster } from "../../../common/catalog-entities";
import { broadcastMessage } from "../../../common/ipc";
import { IpcRendererNavigationEvents } from "../../../common/ipc/navigation-events";
import visitEntityContextMenuInjectable from "../../../common/catalog/visit-entity-context-menu.injectable";
import getClusterByIdInjectable from "../../../features/cluster/storage/common/get-by-id.injectable";
import requestClusterActivationInjectable from "../../../features/cluster/activation/renderer/request-activation.injectable";
import normalizeCatalogEntityContextMenuInjectable from "../../catalog/normalize-menu-item.injectable";
import { ClusterIcon } from "../avatar/cluster-icon";
import { lensClusterColor } from "../avatar/lens-cluster-color";
import { HotbarToggleMenuItem } from "../catalog/hotbar-toggle-menu-item";
import favoritesSidebarItemInjectable from "../favorites/sidebar-item.injectable";
import { Menu, MenuItem } from "../menu";
import { IndentLines } from "./indent-lines";
import { SidebarItem } from "./sidebar-item";
import sidebarStorageInjectable from "./sidebar-storage/sidebar-storage.injectable";
import {
  clusterScopeStack,
  homeScopeStack,
  saveScopeStack,
  type NavigatorScope,
} from "./navigator-scope";
import styles from "./sidebar-items.module.scss";

import type { SidebarItemDeclaration } from "@freelensapp/cluster-sidebar";

import type { VisitEntityContextMenu } from "../../../common/catalog/visit-entity-context-menu.injectable";
import type { CatalogEntityContextMenu } from "../../api/catalog-entity";
import type { RequestClusterActivation } from "../../../features/cluster/activation/common/request-token";
import type { GetClusterById } from "../../../features/cluster/storage/common/get-by-id.injectable";
import type { NormalizeCatalogEntityContextMenu } from "../../catalog/normalize-menu-item.injectable";
import type { StorageLayer } from "../../utils/storage-helper";
import type { SidebarStorageState } from "./sidebar-storage/sidebar-storage.injectable";

export interface LensNavigatorProps {
  /** Top-level resource items of the active cluster. */
  items: SidebarItemDeclaration[];
  /** Every Kubernetes context in the catalog. */
  clusters: KubernetesCluster[];
  /** The context whose cluster frame renders this navigator. */
  activeClusterId: string | undefined;
  /** The drill-down stack from Home to the visible scope. */
  scopeStack: NavigatorScope[];
  /** Replaces the drill-down stack and persists it for the session. */
  onScopeStackChange: (stack: NavigatorScope[]) => void;
}

interface Dependencies {
  sidebarStorage: StorageLayer<SidebarStorageState>;
  visitEntityContextMenu: VisitEntityContextMenu;
  normalizeMenuItem: NormalizeCatalogEntityContextMenu;
  requestClusterActivation: RequestClusterActivation;
  getClusterById: GetClusterById;
}

/** Storage key of the "Local Kubeconfigs" root row. */
const rootNodeId = "lens-local-kubeconfigs";

const contextNodeId = (clusterId: string) => `lens-context:${clusterId}`;

const delay = (milliseconds: number) => new Promise<void>((resolve) => setTimeout(resolve, milliseconds));

const withTimeout = async <T,>(promise: Promise<T>, milliseconds: number): Promise<T> => {
  let timer: ReturnType<typeof setTimeout> | undefined;

  try {
    return await Promise.race([
      promise,
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new Error("cluster activation timed out")), milliseconds);
      }),
    ]);
  } finally {
    if (timer) {
      clearTimeout(timer);
    }
  }
};

interface RowActionsProps {
  pending: boolean;
  failed: boolean;
  connected: boolean;
  onRetry: () => void;
  onDrill: () => void;
}

const RowActions = ({ pending, failed, connected, onRetry, onDrill }: RowActionsProps) => (
  <span className={styles.contextTrailing}>
    {pending && <Icon className={styles.spinning} material="autorenew" size={12} title="Connecting" />}
    {failed && !pending && !connected && (
      <>
        <button
          type="button"
          className={styles.trailingButton}
          title="Could not connect. Click to retry."
          onClick={(event) => {
            event.preventDefault();
            event.stopPropagation();
            onRetry();
          }}
        >
          <Icon material="refresh" size={12} />
        </button>
        <Icon className={styles.warning} material="warning" size={12} title="Could not connect" />
      </>
    )}
    {connected && <span className={styles.connectedDot} data-testid="navigator-cluster-connected" />}
    <button
      type="button"
      className={styles.trailingButton}
      aria-label="Open cluster"
      title="Open cluster"
      data-testid="navigator-cluster-drill"
      onClick={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onDrill();
      }}
    >
      <Icon material="keyboard_arrow_right" size={12} />
    </button>
  </span>
);

interface ClusterNodeProps {
  cluster: KubernetesCluster;
  active: boolean;
  pending: boolean;
  failed: boolean;
  expanded: boolean;
  level: number;
  scoped: boolean;
  items: SidebarItemDeclaration[];
  onToggle: () => void;
  onDrill: () => void;
  onBack: () => void;
  visitEntityContextMenu: VisitEntityContextMenu;
  normalizeMenuItem: NormalizeCatalogEntityContextMenu;
}

const ClusterNode = observer(
  ({
    cluster,
    active,
    pending,
    failed,
    expanded,
    level,
    scoped,
    items,
    onToggle,
    onDrill,
    onBack,
    visitEntityContextMenu,
    normalizeMenuItem,
  }: ClusterNodeProps) => {
    const [menuItems] = useState(observable.array<CatalogEntityContextMenu>([]));
    const [cursor, setCursor] = useState<{ x: number; y: number } | null>(null);
    const connected = cluster.status.phase === "connected";
    const hasChildren = active && items.length > 0;
    const clusterColor = lensClusterColor(cluster.getId());

    const openContextMenu = (event: React.MouseEvent) => {
      event.preventDefault();
      event.stopPropagation();
      menuItems.replace([]);
      visitEntityContextMenu(cluster, {
        menuItems,
        navigate: (url) => {
          void broadcastMessage(IpcRendererNavigationEvents.NAVIGATE_IN_APP, url);
        },
      });
      setCursor({ x: event.clientX, y: event.clientY });
    };

    return (
      <div
        className={styles.SidebarItem}
        role="treeitem"
        aria-level={level}
        aria-selected={scoped}
        aria-expanded={hasChildren ? expanded : false}
        data-level={level}
      >
        <div
          className={cssNames(styles.navItem, { active: scoped })}
          role="button"
          tabIndex={0}
          style={{ paddingLeft: `${level * 8}px` }}
          onClick={() => {
            if (!scoped) {
              onToggle();
            }
          }}
          onContextMenu={openContextMenu}
          onKeyDown={(event) => {
            if (event.code === "Enter" || event.code === "Space") {
              event.preventDefault();

              if (scoped) {
                onBack();
              } else {
                onToggle();
              }
            }
          }}
          data-testid={`navigator-cluster-${cluster.getId()}`}
        >
          <IndentLines level={level} clusterLevel={level} />
          <span className={styles.expandSlot}>
            {scoped ? (
              <button
                type="button"
                className={styles.trailingButton}
                aria-label="Go back"
                title="Go back"
                data-testid="navigator-cluster-back"
                onClick={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  onBack();
                }}
              >
                <Icon material="keyboard_arrow_left" />
              </button>
            ) : (
              <button
                type="button"
                className={styles.trailingButton}
                aria-label={hasChildren && expanded ? "Collapse cluster" : "Expand cluster"}
                onClick={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  onToggle();
                }}
              >
                <Icon material={hasChildren && expanded ? "keyboard_arrow_down" : "keyboard_arrow_right"} />
              </button>
            )}
          </span>
          <ClusterIcon color={clusterColor} />
          <span className={styles.title}>{cluster.getName()}</span>
          <RowActions
            pending={pending}
            failed={scoped ? false : failed}
            connected={connected}
            onRetry={onDrill}
            onDrill={onDrill}
          />
        </div>
        {hasChildren && expanded && (
          <div className={styles.subMenu}>
            {items.map((item) => (
              <SidebarItem
                key={item.id}
                item={item}
                level={level + 1}
                clusterLevel={level}
                clusterColor={clusterColor}
              />
            ))}
          </div>
        )}
        {cursor && (
          <Menu
            usePortal
            isOpen
            open={() => {}}
            close={() => setCursor(null)}
            closeOnClickItem
            closeOnClickOutside
            closeOnScroll
            cursorPosition={cursor}
          >
            {menuItems.map(normalizeMenuItem).map((menuItem) => (
              <MenuItem key={menuItem.title} onClick={menuItem.onClick}>
                {menuItem.title}
              </MenuItem>
            ))}
            <HotbarToggleMenuItem
              entity={cluster}
              addContent="Add to Hotbar"
              removeContent="Remove from Hotbar"
            />
          </Menu>
        )}
      </div>
    );
  },
);

interface LocalNodeProps {
  expanded: boolean;
  level: number;
  scoped: boolean;
  onToggle: () => void;
  onDrill: () => void;
  onBack: () => void;
}

const LocalNode = ({ expanded, level, scoped, onToggle, onDrill, onBack }: LocalNodeProps) => (
  <div
    className={styles.SidebarItem}
    role="treeitem"
    aria-level={level}
    aria-expanded={scoped || expanded}
    data-level={level}
  >
    <div
      className={styles.navItem}
      role="button"
      tabIndex={0}
      style={{ paddingLeft: `${level * 8}px` }}
      onClick={() => {
        if (scoped) {
          onBack();
        } else {
          onToggle();
        }
      }}
      onKeyDown={(event) => {
        if (event.code === "Enter" || event.code === "Space") {
          event.preventDefault();

          if (scoped) {
            onBack();
          } else {
            onToggle();
          }
        }
      }}
      data-testid="navigator-local-kubeconfigs"
    >
      <IndentLines level={level} clusterLevel={-1} />
      <span className={styles.expandSlot}>
        {scoped ? (
          <button
            type="button"
            className={styles.trailingButton}
            aria-label="Go back"
            title="Go back"
            onClick={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onBack();
            }}
          >
            <Icon material="keyboard_arrow_left" />
          </button>
        ) : (
          <button
            type="button"
            className={styles.trailingButton}
            aria-label={expanded ? "Collapse Local Kubeconfigs" : "Expand Local Kubeconfigs"}
            onClick={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onToggle();
            }}
          >
            <Icon material={expanded ? "keyboard_arrow_down" : "keyboard_arrow_right"} />
          </button>
        )}
      </span>
      <Icon material="computer" />
      <span className={styles.title}>Local Kubeconfigs</span>
      {!scoped && (
        <span className={styles.contextTrailing}>
          <button
            type="button"
            className={`${styles.trailingButton} ${styles.localDrill}`}
            aria-label="Open Local Kubeconfigs"
            title="Open Local Kubeconfigs"
            onClick={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onDrill();
            }}
          >
            <Icon material="keyboard_arrow_right" size={12} />
          </button>
        </span>
      )}
    </div>
  </div>
);

interface SectionNodeProps {
  scoped: boolean;
  onOpen: () => void;
  onBack: () => void;
}

const SectionNode = ({ scoped, onOpen, onBack }: SectionNodeProps) => (
  <div className={styles.SidebarItem} role="treeitem" aria-level={0} data-level={0}>
    <div
      className={styles.navItem}
      role="button"
      tabIndex={0}
      onClick={() => {
        if (scoped) {
          onBack();
        } else {
          onOpen();
        }
      }}
      onKeyDown={(event) => {
        if (event.code === "Enter" || event.code === "Space") {
          event.preventDefault();

          if (scoped) {
            onBack();
          } else {
            onOpen();
          }
        }
      }}
      data-testid="navigator-cluster-section"
    >
      <IndentLines level={0} clusterLevel={-1} />
      <span className={styles.expandSlot}>
        {scoped && (
          <button
            type="button"
            className={styles.trailingButton}
            aria-label="Go back"
            title="Go back"
            onClick={(event) => {
              event.preventDefault();
              event.stopPropagation();
              onBack();
            }}
          >
            <Icon material="keyboard_arrow_left" />
          </button>
        )}
      </span>
      <span className={styles.sectionTitle}>Kubernetes Clusters</span>
    </div>
  </div>
);

const NonInjectedLensNavigator = observer(
  ({
    items,
    clusters,
    activeClusterId,
    scopeStack,
    onScopeStackChange,
    sidebarStorage,
    visitEntityContextMenu,
    normalizeMenuItem,
    requestClusterActivation,
    getClusterById,
  }: LensNavigatorProps & Dependencies) => {
    const [pendingClusterId, setPendingClusterId] = useState<string | null>(null);
    const [failedClusterIds, setFailedClusterIds] = useState<ReadonlySet<string>>(new Set());
    const activationToken = useRef(0);
    const stack = scopeStack.length > 0 ? scopeStack : homeScopeStack();
    const scope = stack[stack.length - 1]!;
    const expanded = sidebarStorage.get().expanded;
    const rootExpanded = expanded[rootNodeId] ?? true;

    const visibleItems = items.filter(
      (item) => item.id !== favoritesSidebarItemInjectable.id && isShownInSidebarTree(item),
    );

    const popScope = () => {
      if (stack.length > 1) {
        onScopeStackChange(stack.slice(0, -1));
      }
    };

    const pushScope = (next: NavigatorScope) => {
      onScopeStackChange([...stack, next]);
    };

    const openLocalScope = () => {
      const parent = stack[stack.length - 1];

      if (parent?.kind === "home") {
        onScopeStackChange([...stack, { kind: "kubernetes" }, { kind: "local" }]);
        return;
      }

      pushScope({ kind: "local" });
    };

    const toggleContext = (clusterId: string, contextExpanded: boolean) => {
      sidebarStorage.merge((draft) => {
        draft.expanded[contextNodeId(clusterId)] = !contextExpanded;
      });
    };

    const waitForClusterReady = async (clusterId: string) => {
      const started = Date.now();

      while (Date.now() - started < 3000) {
        if (getClusterById(clusterId)?.ready.get()) {
          return true;
        }

        await delay(100);
      }

      return false;
    };

    const openCluster = async (cluster: KubernetesCluster, active: boolean) => {
      const clusterId = cluster.getId();

      if (active) {
        pushScope({ kind: "cluster", clusterId });
        return;
      }

      const token = activationToken.current + 1;
      activationToken.current = token;
      setPendingClusterId(clusterId);
      setFailedClusterIds((current) => {
        if (!current.has(clusterId)) {
          return current;
        }

        const next = new Set(current);
        next.delete(clusterId);
        return next;
      });

      try {
        if (!getClusterById(clusterId)?.ready.get()) {
          await withTimeout(requestClusterActivation({ clusterId }), 20000);

          if (token !== activationToken.current) {
            return;
          }

          if (!(await waitForClusterReady(clusterId))) {
            throw new Error("cluster is not ready");
          }
        }

        saveScopeStack(clusterScopeStack(clusterId));
        void broadcastMessage(IpcRendererNavigationEvents.NAVIGATE_IN_APP, `/cluster/${clusterId}`);
      } catch {
        if (token === activationToken.current) {
          setFailedClusterIds((current) => new Set(current).add(clusterId));
        }
      } finally {
        if (token === activationToken.current) {
          setPendingClusterId(null);
        }
      }
    };

    const renderClusters = (level: number) =>
      clusters.map((cluster) => {
        const clusterId = cluster.getId();
        const active = clusterId === activeClusterId;
        const contextExpanded = expanded[contextNodeId(clusterId)] ?? true;

        return (
          <ClusterNode
            key={clusterId}
            cluster={cluster}
            active={active}
            pending={pendingClusterId === clusterId}
            failed={failedClusterIds.has(clusterId)}
            expanded={contextExpanded}
            level={level}
            scoped={false}
            items={active ? visibleItems : []}
            onToggle={() => toggleContext(clusterId, contextExpanded)}
            onDrill={() => {
              void openCluster(cluster, active);
            }}
            onBack={popScope}
            visitEntityContextMenu={visitEntityContextMenu}
            normalizeMenuItem={normalizeMenuItem}
          />
        );
      });

    const scopedCluster =
      scope.kind === "cluster" ? clusters.find((cluster) => cluster.getId() === scope.clusterId) : undefined;

    return (
      <div className="LensNavigator" role="tree" aria-label="Navigator" data-testid="navigator-tree">
        {scope.kind === "home" && (
          <>
            <SectionNode scoped={false} onOpen={() => pushScope({ kind: "kubernetes" })} onBack={popScope} />
            <LocalNode
              expanded={rootExpanded}
              level={1}
              scoped={false}
              onToggle={() => {
                sidebarStorage.merge((draft) => {
                  draft.expanded[rootNodeId] = !rootExpanded;
                });
              }}
              onDrill={openLocalScope}
              onBack={popScope}
            />
            {rootExpanded && renderClusters(2)}
          </>
        )}
        {scope.kind === "kubernetes" && (
          <>
            <SectionNode scoped onOpen={() => {}} onBack={popScope} />
            <LocalNode
              expanded={rootExpanded}
              level={1}
              scoped={false}
              onToggle={() => {
                sidebarStorage.merge((draft) => {
                  draft.expanded[rootNodeId] = !rootExpanded;
                });
              }}
              onDrill={openLocalScope}
              onBack={popScope}
            />
            {rootExpanded && renderClusters(2)}
          </>
        )}
        {scope.kind === "local" && (
          <>
            <LocalNode
              expanded
              level={0}
              scoped
              onToggle={() => {}}
              onDrill={() => {}}
              onBack={popScope}
            />
            {renderClusters(1)}
          </>
        )}
        {scope.kind === "cluster" && scopedCluster && (
          <ClusterNode
            cluster={scopedCluster}
            active={scopedCluster.getId() === activeClusterId}
            pending={pendingClusterId === scopedCluster.getId()}
            failed={failedClusterIds.has(scopedCluster.getId())}
            expanded
            level={0}
            scoped
            items={scopedCluster.getId() === activeClusterId ? visibleItems : []}
            onToggle={() => {}}
            onDrill={() => {}}
            onBack={popScope}
            visitEntityContextMenu={visitEntityContextMenu}
            normalizeMenuItem={normalizeMenuItem}
          />
        )}
      </div>
    );
  },
);

export const LensNavigator = withInjectables<Dependencies, LensNavigatorProps>(NonInjectedLensNavigator, {
  getProps: (di, props) => ({
    ...props,
    sidebarStorage: di.inject(sidebarStorageInjectable),
    visitEntityContextMenu: di.inject(visitEntityContextMenuInjectable),
    normalizeMenuItem: di.inject(normalizeCatalogEntityContextMenuInjectable),
    requestClusterActivation: di.inject(requestClusterActivationInjectable),
    getClusterById: di.inject(getClusterByIdInjectable),
  }),
});

LensNavigator.displayName = "LensNavigator";

export const selectableClusters = (entities: ReadonlyArray<unknown>): KubernetesCluster[] =>
  entities.filter(isKubernetesCluster);
