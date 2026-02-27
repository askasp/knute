import Config

config :knute,
  max_parallel: 3,
  issue_poll_interval: 30_000,
  comment_poll_interval: 60_000,
  merge_poll_interval: 30_000,
  agent_check_interval: 5_000,
  tui_refresh_interval: 500,
  agent_label: "knute",
  output_ring_size: 1000,
  start_tui: false

import_config "#{config_env()}.exs"
