/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Copyright (c) OpenLens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { sidebarItemsInjectable } from "@freelensapp/cluster-sidebar";
import { withInjectables } from "@ogre-tools/injectable-react";
import { observer } from "mobx-react";
import { useEffect, useRef, useState } from "react";
import catalogEntityRegistryInjectable from "../../api/catalog/entity/registry.injectable";
import { LensNavigator, selectableClusters } from "./lens-navigator";
import { NavigatorHeader } from "./navigator-header";
import {
  loadScopeStack,
  saveScopeStack,
  scopeKey,
  scopeLabel,
  type NavigatorScope,
} from "./navigator-scope";

import type { IComputedValue } from "mobx";

import type { SidebarItemDeclaration } from "@freelensapp/cluster-sidebar";

import type { CatalogEntityRegistry } from "../../api/catalog/entity/registry";

interface Dependencies {
  sidebarItems: IComputedValue<SidebarItemDeclaration[]>;
  entityRegistry: CatalogEntityRegistry;
}

const NonInjectedSidebar = observer(({ sidebarItems, entityRegistry }: Dependencies) => {
  const activeEntity = entityRegistry.activeEntity;
  const activeClusterId = activeEntity?.getId();
  const clusters = selectableClusters(entityRegistry.items.get());
  const [scopeStack, setScopeStack] = useState<NavigatorScope[]>(() => loadScopeStack(activeClusterId));
  const loadedFor = useRef<string | undefined>(activeClusterId);

  useEffect(() => {
    if (activeClusterId && loadedFor.current !== activeClusterId) {
      loadedFor.current = activeClusterId;
      setScopeStack(loadScopeStack(activeClusterId));
    }
  }, [activeClusterId]);

  const applyScopeStack = (next: NavigatorScope[]) => {
    if (next.length === 0) {
      return;
    }

    saveScopeStack(next);
    setScopeStack(next);
  };

  const selectScope = (target: NavigatorScope) => {
    const index = scopeStack.findIndex((scope) => scopeKey(scope) === scopeKey(target));

    if (index >= 0) {
      applyScopeStack(scopeStack.slice(0, index + 1));
    }
  };

  const scope = scopeStack[scopeStack.length - 1] ?? { kind: "home" as const };
  const options = [...scopeStack].reverse().map((entry) => ({
    key: scopeKey(entry),
    label: scopeLabel(entry, clusters),
    scope: entry,
  }));

  return (
    <div className="flex flex-col" data-testid="cluster-sidebar">
      <NavigatorHeader
        clusterId={activeClusterId}
        label={scopeLabel(scope, clusters)}
        options={options}
        onSelectScope={selectScope}
      />
      <LensNavigator
        items={sidebarItems.get()}
        clusters={clusters}
        activeClusterId={activeClusterId}
        scopeStack={scopeStack}
        onScopeStackChange={applyScopeStack}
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
