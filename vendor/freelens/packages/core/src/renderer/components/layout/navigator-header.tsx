/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { Icon } from "@freelensapp/icon";
import { observer } from "mobx-react";
import { useState } from "react";
import { broadcastMessage } from "../../../common/ipc";
import { Menu, MenuItem } from "../menu";
import styles from "./navigator-header.module.scss";

import type { NavigatorScope } from "./navigator-scope";

export interface NavigatorHeaderProps {
  clusterId: string | undefined;
  label: string;
  options: { key: string; label: string; scope: NavigatorScope }[];
  onSelectScope: (scope: NavigatorScope) => void;
}

/**
 * The scope selector and search button above Lens' navigator tree.
 *
 * The selector names the current drill-down scope and lists the scopes back to
 * Home, as Lens' navigator drilldown menu does. The magnifier opens the cluster
 * command palette.
 */
export const NavigatorHeader = observer(
  ({ clusterId, label, options, onSelectScope }: NavigatorHeaderProps) => {
    const [opened, setOpened] = useState(false);
    const selectId = "navigator-scope-select";

    return (
      <div className={styles.header} data-testid="navigator-header">
        <button
          id={selectId}
          className={styles.select}
          type="button"
          aria-haspopup="listbox"
          aria-expanded={opened}
          data-testid="navigator-scope-select"
        >
          <span className={styles.selectValue}>{label}</span>
          <Icon className={styles.selectCaret} material={opened ? "keyboard_arrow_up" : "keyboard_arrow_down"} />
        </button>
        <button
          className={styles.search}
          type="button"
          aria-label="Search Clusters (Cmd+P)"
          title="Search Clusters (Cmd+P)"
          data-testid="navigator-search"
          onClick={() => {
            if (clusterId) {
              void broadcastMessage(`command-palette:${clusterId}:open`);
            }
          }}
        >
          <Icon material="search" />
        </button>
        <Menu
          usePortal
          htmlFor={selectId}
          isOpen={opened}
          open={() => setOpened(true)}
          close={() => setOpened(false)}
          closeOnClickItem
          closeOnClickOutside
          className={styles.menu}
        >
          {options.map((option) => (
            <MenuItem
              key={option.key}
              onClick={() => {
                setOpened(false);
                onSelectScope(option.scope);
              }}
            >
              {option.label}
            </MenuItem>
          ))}
        </Menu>
      </div>
    );
  },
);
