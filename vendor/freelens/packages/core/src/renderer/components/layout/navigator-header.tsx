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

export interface NavigatorHeaderProps {
  clusterId: string | undefined;
}

/**
 * The source selector and search button above Lens' navigator tree.
 *
 * OxideLens reads a single source, the local kubeconfig, so the selector shows
 * that source and the search button opens the cluster command palette, as the
 * magnifier does in Lens.
 */
export const NavigatorHeader = observer(({ clusterId }: NavigatorHeaderProps) => {
  const [opened, setOpened] = useState(false);
  const selectId = "navigator-source-select";

  return (
    <div className={styles.header} data-testid="navigator-header">
      <button
        id={selectId}
        className={styles.select}
        type="button"
        aria-haspopup="listbox"
        aria-expanded={opened}
        data-testid="navigator-source-select"
      >
        <span className={styles.selectValue}>Local Kubeconfigs</span>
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
        <MenuItem onClick={() => setOpened(false)}>Local Kubeconfigs</MenuItem>
      </Menu>
    </div>
  );
});

