// App-wide state shared by the screens.
import type { Config, Fund } from "./api";

export const app = {
  today: "",
  dbPath: "",
  categories: [] as string[],
  config: { qcs: null, q5: null } as Config,
  tab: "tongquan",
  /** The fund picked on the start screen; null while the start screen shows. */
  mode: null as Fund | null,
  /** Re-reads data from Rust and redraws the visible screen. Set by main.ts. */
  refresh: async (): Promise<void> => {},
};
