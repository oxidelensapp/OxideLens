/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Copyright (c) OpenLens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { sidebarItemsInjectable } from "@freelensapp/cluster-sidebar";
import { withInjectables } from "@ogre-tools/injectable-react";
import { observer } from "mobx-react";
import catalogEntityRegistryInjectable from "../../api/catalog/entity/registry.injectable";
import { LensNavigator, selectableClusters } from "./lens-navigator";
import { NavigatorHeader } from "./navigator-header";

import type { IComputedValue } from "mobx";

import type { SidebarItemDeclaration } from "@freelensapp/cluster-sidebar";

import type { CatalogEntityRegistry } from "../../api/catalog/entity/registry";

interface Dependencies {
  sidebarItems: IComputedValue<SidebarItemDeclaration[]>;
  entityRegistry: CatalogEntityRegistry;
}

const NonInjectedSidebar = observer(({ sidebarItems, entityRegistry }: Dependencies) => {
  const activeEntity = entityRegistry.activeEntity;

  return (
    <div className="flex flex-col" data-testid="cluster-sidebar">
      <NavigatorHeader clusterId={activeEntity?.getId()} />
      <LensNavigator
        items={sidebarItems.get()}
        clusters={selectableClusters(entityRegistry.items.get())}
        activeClusterId={activeEntity?.getId()}
      />
    </div>
  );
});

export const Sidebar = withInjectables<Dependencies>(NonInjectedSidebar, {
  getProps: (di, props) => ({
    ...props,
    sidebarItems: di.inject(sidebarItemsInjectable),
    entityRegistry: di.inject(catalogEntityRegistryInjectable),
  }),
});

Sidebar.displayName = "Sidebar";
