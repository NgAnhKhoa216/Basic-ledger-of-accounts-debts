// App-wide state shared by the screens.
import type { Config, Fund, FundInfo } from "./api";

export const app = {
  today: "",
  dbPath: "",
  categories: [] as string[],
  config: {} as Config,
  funds: [] as FundInfo[],
  /** Mục giải chi of the weekly funds, and the one open on the "Quản lý mục" screen. */
  muc: [] as string[],
  mucName: "",
  /** Number of pictures per transaction id, for the 📷 mark. */
  pics: {} as Record<string, number>,
  tab: "tongquan",
  /** The fund picked on the start screen; null while the start screen shows. */
  mode: null as Fund | null,
  /** Re-reads data from Rust and redraws the visible screen. Set by main.ts. */
  refresh: async (): Promise<void> => {},
};
