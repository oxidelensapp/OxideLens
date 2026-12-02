/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { Icon } from "@freelensapp/icon";
import KubeClusterIcon from "../../../common/catalog-entities/icons/kubernetes.svg?raw";
import styles from "./cluster-icon.module.scss";

export interface ClusterIconProps {
  color: string | undefined;
  size?: number;
}

/**
 * The default icon Lens draws for a cluster: a coloured circle with the white
 * Kubernetes wheel inside. The catalog entity id gives the circle colour.
 */
export const ClusterIcon = ({ color, size = 16 }: ClusterIconProps) => (
  <span className={styles.ClusterIcon} style={{ width: size, height: size, backgroundColor: color }}>
    <Icon svg={KubeClusterIcon} size={Math.round(size * 0.8125)} />
  </span>
);
