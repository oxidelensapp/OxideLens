/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { Icon } from "@freelensapp/icon";
import KubernetesWheel from "./kubernetes-wheel.svg?raw";

export interface ClusterIconProps {
  color: string | undefined;
  size?: number;
}

/**
 * The default icon Lens draws for a cluster: the Kubernetes wheel, filled with
 * the colour Lens derives from the catalog entity id. It has no background
 * circle, so the navigator and the page tab show the same silhouette.
 */
export const ClusterIcon = ({ color, size = 16 }: ClusterIconProps) => (
  <Icon svg={KubernetesWheel} size={size} style={{ color }} />
);
