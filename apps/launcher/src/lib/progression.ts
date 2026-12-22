/** XP to reach `level` from level 1, as `level_start_xp` in `shared/crates/core/src/progression.rs`. */
const LEVEL_STEP_XP = 100;

export function levelStartXp(level: number): number {
  const reached = Math.max(level, 1);
  return (LEVEL_STEP_XP * reached * (reached - 1)) / 2;
}
