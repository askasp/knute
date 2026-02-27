defmodule KnuteTest do
  use ExUnit.Case

  test "Knute module exists and has public API" do
    Code.ensure_loaded!(Knute)
    assert function_exported?(Knute, :start_agent, 1)
    assert function_exported?(Knute, :stop_agent, 1)
    assert function_exported?(Knute, :list_sessions, 0)
    assert function_exported?(Knute, :create_pr, 1)
    assert function_exported?(Knute, :toggle_watchers, 0)
  end
end
