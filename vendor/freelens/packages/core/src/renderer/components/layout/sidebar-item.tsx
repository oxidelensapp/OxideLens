/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Copyright (c) OpenLens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { isShownInSidebarTree } from "@freelensapp/cluster-sidebar";
import { Icon } from "@freelensapp/icon";
import { NavLink } from "@freelensapp/routing";
import { withInjectables } from "@ogre-tools/injectable-react";
import { observer } from "mobx-react";
import { IndentLines } from "./indent-lines";
import styles from "./sidebar-items.module.scss";
import sidebarStorageInjectable from "./sidebar-storage/sidebar-storage.injectable";

import type { SidebarItemDeclaration } from "@freelensapp/cluster-sidebar";

import type { StorageLayer } from "../../utils/storage-helper";
import type { SidebarStorageState } from "./sidebar-storage/sidebar-storage.injectable";

interface Dependencies {
  sidebarStorage: StorageLayer<SidebarStorageState>;
}

export interface SidebarItemProps {
  item: SidebarItemDeclaration;
  /**
   * Depth in the navigator tree. Lens indents the arrow column by 8px per
   * level and keeps the same row height at every depth.
   */
  level?: number;
  /** Column of the cluster whose branch this page belongs to. */
  clusterLevel?: number;
  /** Colour of that cluster, used for its guide line. */
  clusterColor?: string;
}

const NonInjectedSidebarItem = observer((props: SidebarItemProps & Dependencies) => {
  const { item, level = 0, clusterLevel = -1, clusterColor, sidebarStorage } = props;
  const id = item.id;
  const expanded = sidebarStorage.get().expanded[id] ?? false;
  const isExpandable = item.children.length > 0 && item.children.some(isShownInSidebarTree);
  const isActive = item.isActive.get();
  // Lens highlights the open page, not the group that contains it.
  const isRowActive = isActive && !isExpandable;

  const toggleExpand = () => {
    sidebarStorage.merge((draft) => {
      draft.expanded[id] = !draft.expanded[id];
    });
  };


  const renderSubMenu = () => {
    if (!isExpandable || !expanded) {
      return null;
    }

    return (
      <div className={styles.subMenu}>
        {item.children.map((child) => (
          <SidebarItem
            key={child.id}
            item={child}
            level={level + 1}
            clusterLevel={clusterLevel}
            clusterColor={clusterColor}
          />
        ))}
      </div>
    );
  };

  if (!isShownInSidebarTree(item)) {
    return null;
  }

  return (
    <div
      className={styles.SidebarItem}
      role="treeitem"
      aria-level={level}
      aria-selected={isRowActive}
      aria-expanded={isExpandable ? expanded : undefined}
      data-testid={id}
      data-is-active-test={isActive}
      data-parent-id-test={item.parentId}
      data-level={level}
    >
      <NavLink
        to={""}
        isActive={() => isRowActive}
        className={styles.navItem}
        style={{ paddingLeft: `${level * 8}px` }}
        onClick={(event) => {
          event.preventDefault();
          event.stopPropagation();

          if (isExpandable) {
            toggleExpand();
          } else {
            item.onClick();
          }
        }}
        data-testid={`link-for-${id}`}
      >
        <IndentLines level={level} clusterLevel={clusterLevel} clusterColor={clusterColor} />
        <span className={styles.expandSlot}>
          {isExpandable && (
            <Icon
              className={styles.expandIcon}
              material={expanded ? "keyboard_arrow_down" : "keyboard_arrow_right"}
              data-testid={`expand-icon-for-${id}`}
            />
          )}
        </span>
        {item.getIcon?.()}
        <span className={styles.title}>{item.title}</span>
      </NavLink>
      {renderSubMenu()}
    </div>
  );
});

export const SidebarItem = withInjectables<Dependencies, SidebarItemProps>(NonInjectedSidebarItem, {
  getProps: (di, props) => ({
    ...props,
    sidebarStorage: di.inject(sidebarStorageInjectable),
  }),
});

SidebarItem.displayName = "SidebarItem";
