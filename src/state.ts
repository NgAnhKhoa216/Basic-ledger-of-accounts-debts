// App-wide state shared by the screens.
import type { Config, Fund, FundInfo } from "./api";

export const app = {
  today: "",
  dbPath: "",
  categories: [] as string[],
  config: {} as Config,
  funds: [] as FundInfo[],
  tab: "tongquan",
  /** The fund picked on the start screen; null while the start screen shows. */
  mode: null as Fund | null,
  /** Re-reads data from Rust and redraws the visible screen. Set by main.ts. */
  refresh: async (): Promise<void> => {},
};
