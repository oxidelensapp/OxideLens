/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Copyright (c) OpenLens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { TabLayout } from "./tab-layout-2";

import type { StrictReactNode } from "@freelensapp/utilities";

export interface SiblingTabLayoutProps {
  children: StrictReactNode;
  scrollable?: boolean;
  /** Clears a crash of the children when it changes, see `ErrorBoundaryProps.resetKey`. */
  resetKey?: string;
}

/**
 * The layout wrapper of a cluster page. Lens has no sibling tab strip: the
 * page tabs above the page carry the title, so this only keeps the scroll
 * container the pages expect.
 */
export const SiblingsInTabLayout = ({ children, ...other }: SiblingTabLayoutProps) => (
  <TabLayout {...other}>{children}</TabLayout>
);
