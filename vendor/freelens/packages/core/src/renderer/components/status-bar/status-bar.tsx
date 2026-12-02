/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Copyright (c) OpenLens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */
/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Copyright (c) OpenLens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { cssNames } from "@freelensapp/utilities";
import { withInjectables } from "@ogre-tools/injectable-react";
import { observer } from "mobx-react";
import activeKubernetesClusterInjectable from "../../cluster-frame-context/active-kubernetes-cluster.injectable";
import statusBarCurrentStatusInjectable from "./current-status.injectable";
import styles from "./status-bar.module.scss";
import statusBarItemsInjectable from "./status-bar-items.injectable";

import type { KubernetesCluster } from "../../../common/catalog-entities";
import type { IComputedValue, IObservableValue } from "mobx";

import type { StatusBarStatus } from "./current-status.injectable";
import type { StatusBarItems } from "./status-bar-items.injectable";

export interface StatusBarProps {}

interface Dependencies {
  items: IComputedValue<StatusBarItems>;
  status: IObservableValue<StatusBarStatus>;
  activeCluster: IComputedValue<KubernetesCluster | null>;
}

const NonInjectedStatusBar = observer(({ items, status, activeCluster }: Dependencies & StatusBarProps) => {
  const { left, right } = items.get();
  const barStatus = status.get();
  const cluster = activeCluster.get();
  const barStyle = barStatus === "default" ? undefined : styles[`status-${barStatus}`];

  return (
    <div className={cssNames(styles.StatusBar, barStyle)} data-testid="status-bar">
      <div className={styles.leftSide} data-testid="status-bar-left">
        {left.map((Item, index) => (
          <div className={styles.item} key={index} data-origin={Item.origin}>
            {<Item.component />}
          </div>
        ))}
        {cluster && (
          <div className={styles.item} data-testid="status-bar-active-cluster">
            <span className={styles.activeCluster}>
              {cluster.getName()}
              {cluster.metadata.kubeVersion && ` (${cluster.metadata.kubeVersion})`}
            </span>
          </div>
        )}
      </div>
      <div className={styles.rightSide} data-testid="status-bar-right">
        {right.map((Item, index) => (
          <div className={styles.item} key={index} data-origin={Item.origin}>
            {<Item.component />}
          </div>
        ))}
      </div>
    </div>
  );
});

export const StatusBar = withInjectables<Dependencies, StatusBarProps>(NonInjectedStatusBar, {
  getProps: (di, props) => ({
    ...props,
    items: di.inject(statusBarItemsInjectable),
    status: di.inject(statusBarCurrentStatusInjectable),
    activeCluster: di.inject(activeKubernetesClusterInjectable),
  }),
});
