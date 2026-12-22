/** Frame rate caps the quick menu and game page offer. */
export const FPS_CAPS = [30, 40, 45, 60, 90, 120, 144];
/** Wide ranges step by this many watts, so the list stays short. */
const WIDE_POWER_STEP = 5;
const MAX_POWER_CHOICES = 30;

/** Power limits to offer between the hardware's minimum and maximum. */
export function powerChoices(minWatts: number, maxWatts: number): number[] {
  const step = maxWatts - minWatts > MAX_POWER_CHOICES ? WIDE_POWER_STEP : 1;
  const choices: number[] = [];
  for (let watts = Math.max(1, minWatts); watts <= maxWatts; watts += step) choices.push(watts);
  if (choices.at(-1) !== maxWatts) choices.push(maxWatts);
  return choices;
}
