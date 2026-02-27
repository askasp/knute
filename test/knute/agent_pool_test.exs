defmodule Knute.AgentPoolTest do
  use ExUnit.Case

  setup do
    case GenServer.whereis(Knute.AgentPool) do
      nil -> start_supervised!(Knute.AgentPool)
      _pid -> :ok
    end

    :ok
  end

  test "request_slot grants when under limit" do
    issue = %{number: 901, title: "test"}
    assert :granted = Knute.AgentPool.request_slot(issue)

    # Release for cleanup
    Knute.AgentPool.release_slot(901)
  end

  test "active_count tracks slots" do
    initial = Knute.AgentPool.active_count()
    issue = %{number: 902, title: "test"}
    Knute.AgentPool.request_slot(issue)

    assert Knute.AgentPool.active_count() == initial + 1

    Knute.AgentPool.release_slot(902)
    Process.sleep(10)
    assert Knute.AgentPool.active_count() == initial
  end
end
