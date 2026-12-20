// App-wide state shared by the screens.
import type { Config } from "./api";

export const app = {
  today: "",
  dbPath: "",
  categories: [] as string[],
  config: { qcs: null, q5: null } as Config,
  tab: "tongquan",
  /** Re-reads data from Rust and redraws the visible screen. Set by main.ts. */
  refresh: async (): Promise<void> => {},
};
