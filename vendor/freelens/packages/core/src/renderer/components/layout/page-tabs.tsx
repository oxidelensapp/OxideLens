/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { sidebarItemsInjectable } from "@freelensapp/cluster-sidebar";
import { withInjectables } from "@ogre-tools/injectable-react";
import { observer } from "mobx-react";
import { useEffect, useState } from "react";
import { broadcastMessage } from "../../../common/ipc";
import { IpcRendererNavigationEvents } from "../../../common/ipc/navigation-events";
import catalogEntityRegistryInjectable from "../../api/catalog/entity/registry.injectable";
import hostedClusterIdInjectable from "../../cluster-frame-context/hosted-cluster-id.injectable";
import { ClusterIcon } from "../avatar/cluster-icon";
import { lensClusterColor } from "../avatar/lens-cluster-color";
import { Tab, Tabs } from "../tabs";

import type { IComputedValue } from "mobx";

import type { SidebarItemDeclaration } from "@freelensapp/cluster-sidebar";

import type { CatalogEntityRegistry } from "../../api/catalog/entity/registry";

export interface PageTabState {
  id: string;
  pinned: boolean;
}

interface Dependencies {
  sidebarItems: IComputedValue<SidebarItemDeclaration[]>;
  entityRegistry: CatalogEntityRegistry;
  hostedClusterId: string | undefined;
}

const findItem = (
  items: SidebarItemDeclaration[],
  id: string,
): SidebarItemDeclaration | undefined => {
  for (const item of items) {
    if (item.id === id) {
      return item;
    }

    const child = findItem(item.children, id);

    if (child) {
      return child;
    }
  }

  return undefined;
};

const findActiveItem = (items: SidebarItemDeclaration[]): SidebarItemDeclaration | undefined => {
  // A group is active when one of its children is, so the deepest active item
  // is the page that is actually open.
  for (const item of items) {
    const child = findActiveItem(item.children);

    if (child) {
      return child;
    }
  }

  return items.find((item) => item.isActive.get());
};

/**
 * The page tabs of one cluster, drawn above the page like Lens' main view.
 *
 * A single preview tab (italic) follows the current page and is replaced when
 * another page opens; double-clicking a tab pins it, and pinned tabs stay
 * until they are closed. Closing the last tab returns to the catalog, as Lens
 * does when its last tab closes.
 */
const NonInjectedPageTabs = observer(
  ({ sidebarItems, entityRegistry, hostedClusterId }: Dependencies) => {
    const items = sidebarItems.get();
    const activeItem = findActiveItem(items);
    const activeId = activeItem?.id;
    const [tabs, setTabs] = useState<PageTabState[]>([]);

    useEffect(() => {
      if (!activeId) {
        return;
      }

      setTabs((previous) => {
        if (previous.some((tab) => tab.id === activeId)) {
          return previous;
        }

        const previewIndex = previous.findIndex((tab) => !tab.pinned);

        if (previewIndex >= 0) {
          const next = [...previous];

          next[previewIndex] = { id: activeId, pinned: false };

          return next;
        }

        return [...previous, { id: activeId, pinned: false }];
      });
    }, [activeId]);

    const entity = entityRegistry.activeEntity;
    const clusterId = entity?.getId() ?? hostedClusterId;
    const clusterName = entity?.getName() ?? "";
    const clusterColor = clusterId ? lensClusterColor(clusterId) : undefined;

    const closeTab = (id: string) => {
      const index = tabs.findIndex((tab) => tab.id === id);

      if (index < 0) {
        return;
      }

      const remaining = tabs.filter((tab) => tab.id !== id);

      setTabs(remaining);

      if (activeId !== id) {
        return;
      }

      if (remaining.length === 0) {
        void broadcastMessage(IpcRendererNavigationEvents.NAVIGATE_IN_APP, "/catalog");

        return;
      }

      const next = remaining[Math.min(index, remaining.length - 1)];

      findItem(items, next.id)?.onClick();
    };

    const pinTab = (id: string) => {
      setTabs((previous) =>
        previous.map((tab) => (tab.id === id ? { ...tab, pinned: true } : tab)),
      );
    };

    return (
      <Tabs className="PageTabs" scrollable>
        {tabs.map((tab) => {
          const item = findItem(items, tab.id);

          if (!item) {
            return null;
          }

          const title = typeof item.title === "string" ? item.title : tab.id;
          const label = clusterName ? `${title} - ${clusterName}` : title;

          return (
            <Tab
              key={tab.id}
              value={tab.id}
              active={activeId === tab.id}
              ephemeral={!tab.pinned}
              icon={<ClusterIcon color={clusterColor} />}
              label={label}
              data-testid={`page-tab-for-${tab.id}`}
              onClick={() => item.onClick()}
              onDoubleClick={() => pinTab(tab.id)}
              onClose={() => closeTab(tab.id)}
            />
          );
        })}
      </Tabs>
    );
  },
);

export const PageTabs = withInjectables<Dependencies>(NonInjectedPageTabs, {
  getProps: (di, props) => ({
    ...props,
    sidebarItems: di.inject(sidebarItemsInjectable),
    entityRegistry: di.inject(catalogEntityRegistryInjectable),
    hostedClusterId: di.inject(hostedClusterIdInjectable),
  }),
});

PageTabs.displayName = "PageTabs";
