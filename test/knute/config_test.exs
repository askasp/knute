defmodule Knute.ConfigTest do
  use ExUnit.Case

  test "default configuration values" do
    assert Knute.Config.max_parallel() == 3
    assert Knute.Config.agent_label() == "knute"
    assert Knute.Config.output_ring_size() == 1000
    assert Knute.Config.tui_refresh_interval() == 500
  end
end
