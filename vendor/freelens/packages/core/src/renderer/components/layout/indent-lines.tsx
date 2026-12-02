/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { cssNames } from "@freelensapp/utilities";
import styles from "./sidebar-items.module.scss";

export interface IndentLinesProps {
  /** Number of ancestor columns this row sits under. */
  level: number;
  /** Column of the cluster whose line takes the cluster colour. */
  clusterLevel: number;
  clusterColor?: string;
}

/**
 * The vertical guide lines between navigator levels.
 *
 * Lens draws one 8px column per ancestor level and colours the column of the
 * cluster the row belongs to, so the open cluster's branch is visible in its
 * own colour.
 */
export const IndentLines = ({ level, clusterLevel, clusterColor }: IndentLinesProps) => (
  <span className={styles.indentLines} aria-hidden="true">
    {Array.from({ length: level }, (_, index) => (
      <span
        key={index}
        className={cssNames(styles.indentLine, { [styles.coloredIndentLine]: index === clusterLevel })}
        style={index === clusterLevel && clusterColor ? { borderRightColor: clusterColor } : undefined}
      />
    ))}
  </span>
);
