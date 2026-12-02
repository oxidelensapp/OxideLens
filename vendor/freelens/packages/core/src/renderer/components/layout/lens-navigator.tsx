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
import React, { useState } from "react";
import { isKubernetesCluster, KubernetesCluster } from "../../../common/catalog-entities";
import { broadcastMessage } from "../../../common/ipc";
import { IpcRendererNavigationEvents } from "../../../common/ipc/navigation-events";
import visitEntityContextMenuInjectable from "../../../common/catalog/visit-entity-context-menu.injectable";
import normalizeCatalogEntityContextMenuInjectable from "../../catalog/normalize-menu-item.injectable";
import { ClusterIcon } from "../avatar/cluster-icon";
import { lensClusterColor } from "../avatar/lens-cluster-color";
import { HotbarToggleMenuItem } from "../catalog/hotbar-toggle-menu-item";
import favoritesSidebarItemInjectable from "../favorites/sidebar-item.injectable";
import { Menu, MenuItem } from "../menu";
import { SidebarItem } from "./sidebar-item";
import sidebarStorageInjectable from "./sidebar-storage/sidebar-storage.injectable";
import styles from "./sidebar-items.module.scss";

import type { SidebarItemDeclaration } from "@freelensapp/cluster-sidebar";

import type { VisitEntityContextMenu } from "../../../common/catalog/visit-entity-context-menu.injectable";
import type { CatalogEntityContextMenu } from "../../api/catalog-entity";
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
}

interface Dependencies {
  sidebarStorage: StorageLayer<SidebarStorageState>;
  visitEntityContextMenu: VisitEntityContextMenu;
  normalizeMenuItem: NormalizeCatalogEntityContextMenu;
}

/** Storage key of the "Local Kubeconfigs" root row. */
const rootNodeId = "lens-local-kubeconfigs";

const contextNodeId = (clusterId: string) => `lens-context:${clusterId}`;

interface ClusterNodeProps {
  cluster: KubernetesCluster;
  active: boolean;
  expanded: boolean;
  items: SidebarItemDeclaration[];
  onToggle: () => void;
  onSelect: () => void;
  visitEntityContextMenu: VisitEntityContextMenu;
  normalizeMenuItem: NormalizeCatalogEntityContextMenu;
}

const ClusterNode = observer(
  ({
    cluster,
    active,
    expanded,
    items,
    onToggle,
    onSelect,
    visitEntityContextMenu,
    normalizeMenuItem,
  }: ClusterNodeProps) => {
    const [menuItems] = useState(observable.array<CatalogEntityContextMenu>([]));
    const [cursor, setCursor] = useState<{ x: number; y: number } | null>(null);
    const connected = cluster.status.phase === "connected" || cluster.status.phase === "connecting";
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

    const toggle = (event: React.MouseEvent) => {
      event.preventDefault();
      event.stopPropagation();

      if (active) {
        onToggle();
      } else {
        onSelect();
      }
    };

    return (
      <div
        className={styles.SidebarItem}
        role="treeitem"
        aria-level={1}
        aria-expanded={active ? expanded : false}
        data-level={1}
      >
        <div
          className={cssNames(styles.navItem, { active })}
          role="button"
          tabIndex={0}
          style={{ paddingLeft: "10px" }}
          onClick={toggle}
          onContextMenu={openContextMenu}
          onKeyDown={(event) => {
            if (event.code === "Enter" || event.code === "Space") {
              event.preventDefault();

              if (active) {
                onToggle();
              } else {
                onSelect();
              }
            }
          }}
          data-testid={`navigator-cluster-${cluster.getId()}`}
        >
          <span className={styles.expandSlot}>
            <Icon
              className={styles.expandIcon}
              material={active && expanded ? "keyboard_arrow_down" : "keyboard_arrow_right"}
            />
          </span>
          <ClusterIcon color={clusterColor} />
          <span className={styles.title}>{cluster.getName()}</span>
          <span className={styles.contextTrailing}>
            {connected && <span className={styles.connectedDot} data-testid="navigator-cluster-connected" />}
            <Icon
              className={styles.contextDrill}
              material="keyboard_arrow_right"
              data-testid="navigator-cluster-drill"
              onClick={(event) => {
                event.preventDefault();
                event.stopPropagation();

                if (active) {
                  onToggle();
                } else {
                  onSelect();
                }
              }}
            />
          </span>
        </div>
        {hasChildren && expanded && (
          <div
            className={styles.subMenu}
            style={{ "--lens-cluster-color": clusterColor } as React.CSSProperties}
          >
            {items.map((item) => (
              <SidebarItem key={item.id} item={item} level={2} />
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

const NonInjectedLensNavigator = observer(
  ({ items, clusters, activeClusterId, sidebarStorage, visitEntityContextMenu, normalizeMenuItem }: LensNavigatorProps &
    Dependencies) => {
    const expanded = sidebarStorage.get().expanded;
    const rootExpanded = expanded[rootNodeId] ?? true;

    const visibleItems = items.filter(
      (item) => item.id !== favoritesSidebarItemInjectable.id && isShownInSidebarTree(item),
    );

    return (
      <div className="LensNavigator" role="tree" aria-label="Navigator" data-testid="navigator-tree">
        <div
          className={styles.SidebarItem}
          role="treeitem"
          aria-level={0}
          aria-expanded={rootExpanded}
          data-level={0}
        >
          <div
            className={styles.navItem}
            role="button"
            tabIndex={0}
            style={{ paddingLeft: "2px" }}
            onClick={() => {
              sidebarStorage.merge((draft) => {
                draft.expanded[rootNodeId] = !rootExpanded;
              });
            }}
            onKeyDown={(event) => {
              if (event.code === "Enter" || event.code === "Space") {
                event.preventDefault();
                sidebarStorage.merge((draft) => {
                  draft.expanded[rootNodeId] = !rootExpanded;
                });
              }
            }}
            data-testid="navigator-local-kubeconfigs"
          >
            <span className={styles.expandSlot}>
              <Icon
                className={styles.expandIcon}
                material={rootExpanded ? "keyboard_arrow_down" : "keyboard_arrow_right"}
              />
            </span>
            <Icon material="computer" />
            <span className={styles.title}>Local Kubeconfigs</span>
          </div>
          {rootExpanded && (
            <div className={styles.subMenu}>
              {clusters.map((cluster) => {
                const active = cluster.getId() === activeClusterId;
                const nodeId = contextNodeId(cluster.getId());
                const contextExpanded = expanded[nodeId] ?? true;

                return (
                  <ClusterNode
                    key={cluster.getId()}
                    cluster={cluster}
                    active={active}
                    expanded={contextExpanded}
                    items={visibleItems}
                    onToggle={() => {
                      sidebarStorage.merge((draft) => {
                        draft.expanded[nodeId] = !contextExpanded;
                      });
                    }}
                    onSelect={() => {
                      void broadcastMessage(
                        IpcRendererNavigationEvents.NAVIGATE_IN_APP,
                        `/cluster/${cluster.getId()}`,
                      );
                    }}
                    visitEntityContextMenu={visitEntityContextMenu}
                    normalizeMenuItem={normalizeMenuItem}
                  />
                );
              })}
            </div>
          )}
        </div>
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
  }),
});

LensNavigator.displayName = "LensNavigator";

export const selectableClusters = (entities: ReadonlyArray<unknown>): KubernetesCluster[] =>
  entities.filter(isKubernetesCluster);
